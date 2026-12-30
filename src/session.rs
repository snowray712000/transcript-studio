//! 目前開啟中的逐字稿（整個伺服器一份，所有連線共用；靠 hash 比對防止互相覆蓋）。
//! 自 sermon-proof 的 `internal/server/session.go` 移植。
//!
//! 方法會讀寫磁碟並持有鎖，在 async handler 裡要放到 blocking 執行緒呼叫。
//! 錯誤直接用 [`ApiError`]，狀態碼在這裡決定。

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::browse::{self, Entry};
use crate::error::{ApiError, err};
use crate::locate::{self, Locator, Query};
use crate::transcript::{self, Document, Kv, Review};
use crate::vttexport;

/// 前端看到的一個段落。`body` 的換行一律是 `\n`。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seg {
    pub id: usize,
    pub start_ms: i64,
    pub time: String,
    pub body: String,
    /// 只有 vtt：cue 的結束時間。
    #[serde(skip_serializing_if = "is_zero")]
    pub end_ms: i64,
    /// 只有 vtt：含 WebVTT 標籤、本工具不編輯的 cue。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// 多數端點回的 JSON。沒開檔案時各欄位是空的。
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub open: bool,
    pub md_path: String,
    pub md_name: String,
    pub audio_path: String,
    pub audio_name: String,
    pub has_audio: bool,
    pub has_orig: bool,
    pub hash: String,
    /// "lf" 或 "crlf"。
    pub eol: &'static str,
    /// "md" 或 "vtt"。
    pub format: &'static str,
    /// vtt NOTE 區塊的內容，唯讀。
    pub meta: Vec<Kv>,
    pub segments: Vec<Seg>,
    pub review: Option<Review>,
}

/// 取代一個段落的內文。
#[derive(Debug, Deserialize)]
pub struct Edit {
    pub id: usize,
    pub text: String,
}

/// 同資料夾的另一份逐字稿。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sibling {
    pub name: String,
    pub has_audio: bool,
    /// 改過（內容和 `.orig` 不同）。
    pub has_orig: bool,
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct ExportResult {
    pub name: String,
    pub path: String,
    pub cues: usize,
    /// 蓋掉了舊的 .vtt。
    pub replaced: bool,
    /// 既有的 .vtt 內容相同，沒有寫。
    pub unchanged: bool,
}

/// `--dir` 資料夾的一層。沒指定 `--dir` 時 `root` 是空字串。
#[derive(Debug, Default, Serialize)]
pub struct Listing {
    pub root: String,
    /// 相對於 `root`，`/` 分隔；空字串是根資料夾。
    pub dir: String,
    pub entries: Vec<Entry>,
}

struct Open {
    path: PathBuf,
    audio: Option<PathBuf>,
    doc: Document,
    /// 最後一次讀或寫時的 sha256。
    hash: String,
    review: Review,
}

/// 拖進頁面的一個檔案（瀏覽器只給得出這些）。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dropped {
    pub name: String,
    pub size: u64,
    pub mtime_ms: i64,
}

#[derive(Default)]
pub struct Session {
    current: Mutex<Option<Open>>,
    locator: Locator,
    /// `--dir`：頁面可以瀏覽的資料夾。
    root: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum DropKind {
    Transcript,
    Audio,
}

fn drop_kind(name: &str) -> Option<DropKind> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "md" | "vtt" => Some(DropKind::Transcript),
        "mp3" | "m4a" | "wav" => Some(DropKind::Audio),
        _ => None,
    }
}

fn bad(message: impl Into<String>) -> ApiError {
    err(StatusCode::BAD_REQUEST, message)
}

fn not_open() -> ApiError {
    bad("還沒有開啟逐字稿")
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn conflict(message: &str) -> ApiError {
    err(StatusCode::CONFLICT, message).with_code("conflict")
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// 清單要列出的檔案：.md / .vtt，不含隱藏檔（macOS 的 `._X.md`）。
/// 初稿 `.orig` 只在還沒有定稿時列出。
fn is_sibling(dir: &Path, name: &str) -> bool {
    let p = Path::new(name);
    !name.starts_with('.')
        && transcript::is_transcript_name(p)
        && transcript::final_path(&dir.join(name)).is_none_or(|f| !f.exists())
}

/// 選到初稿 `X.orig.md` 時要開的是定稿 `X.md`：沒有就複製一份初稿。初稿本身永遠不改。
fn start_from_draft(path: &Path) -> Result<PathBuf, ApiError> {
    let Some(target) = transcript::final_path(path) else { return Ok(path.to_path_buf()) };
    if target.exists() {
        return Ok(target);
    }
    let fail = |e: std::io::Error| bad(format!("無法由 {} 建立 {}: {e}", name_of(path), name_of(&target)));
    let bytes = fs::read(path).map_err(fail)?;
    // 讀不懂的檔案不要複製出定稿
    let text = transcript::decode(&bytes).map_err(|e| bad(e.to_string()))?;
    transcript::parse_by_name(path, text).map_err(|e| bad(e.to_string()))?;
    let mut file = match fs::File::create_new(&target) {
        Ok(f) => f,
        Err(e) => return Err(fail(e)),
    };
    if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&target);
        return Err(fail(e));
    }
    Ok(target)
}

impl Open {
    /// 讀入一份逐字稿並配對音檔。
    fn load(path: &Path) -> Result<Self, ApiError> {
        if !transcript::is_transcript_name(path) {
            return Err(bad("不是 .md 或 .vtt 檔"));
        }
        let path = transcript::absolute_clean(path);
        let bytes = fs::read(&path).map_err(|e| bad(format!("無法讀取 {}: {e}", path.display())))?;
        let text = transcript::decode(&bytes).map_err(|e| bad(e.to_string()))?;
        let doc = transcript::parse_by_name(&path, text).map_err(|e| bad(e.to_string()))?;
        Ok(Self {
            audio: transcript::pair_audio(&path),
            hash: transcript::hash(&bytes),
            review: transcript::load_review(&path),
            doc,
            path,
        })
    }

    fn snapshot(&self) -> Snapshot {
        let audio = self.audio.as_deref();
        Snapshot {
            open: true,
            md_path: self.path.to_string_lossy().into_owned(),
            md_name: name_of(&self.path),
            audio_path: audio.map(|a| a.to_string_lossy().into_owned()).unwrap_or_default(),
            audio_name: audio.map(name_of).unwrap_or_default(),
            has_audio: audio.is_some(),
            has_orig: transcript::orig_path(&self.path).exists(),
            hash: self.hash.clone(),
            eol: if self.doc.eol == "\r\n" { "crlf" } else { "lf" },
            format: self.doc.format.as_str(),
            meta: self.doc.meta.clone(),
            segments: self
                .doc
                .segments()
                .map(|s| Seg {
                    id: s.id,
                    start_ms: s.start_ms,
                    time: s.time.clone(),
                    body: s.body.replace("\r\n", "\n"),
                    end_ms: s.end_ms,
                    read_only: s.read_only,
                })
                .collect(),
            review: Some(self.review.clone()),
        }
    }
}

impl Session {
    pub fn new(locator: Locator) -> Self {
        Self { current: Mutex::default(), locator, root: None }
    }

    pub fn set_root(&mut self, dir: &Path) {
        self.root = Some(transcript::absolute_clean(dir));
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// 列出 `--dir` 底下的一層。
    pub fn browse(&self, dir: &str) -> Result<Listing, ApiError> {
        let Some(root) = self.root() else { return Ok(Listing::default()) };
        let path = browse::resolve(root, dir).ok_or_else(|| err(StatusCode::NOT_FOUND, format!("沒有這個資料夾：{dir}")))?;
        Ok(Listing {
            root: root.to_string_lossy().into_owned(),
            dir: dir.to_string(),
            entries: browse::list(root, &path).map_err(internal)?,
        })
    }

    /// 開啟 `--dir` 底下的檔案：逐字稿就開啟，音檔就套用到目前的逐字稿。
    pub fn open_file(&self, relative: &str) -> Result<(), ApiError> {
        let root = self.root().ok_or_else(|| bad("啟動時沒有指定 --dir"))?;
        let path = browse::resolve(root, relative)
            .filter(|p| p.is_file())
            .ok_or_else(|| err(StatusCode::NOT_FOUND, format!("沒有這個檔案：{relative}")))?;
        // 初稿對應的定稿若已存在，也要在 --dir 裡面（可能是指到外面的 symlink）
        if let Some(target) = transcript::final_path(Path::new(relative))
            && root.join(&target).symlink_metadata().is_ok()
            && target.to_str().and_then(|t| browse::resolve(root, t)).is_none()
        {
            return Err(err(StatusCode::NOT_FOUND, format!("沒有這個檔案：{}", target.display())));
        }
        match drop_kind(&name_of(&path)) {
            Some(DropKind::Transcript) => self.open(&path),
            Some(DropKind::Audio) => self.set_audio(&path),
            None => Err(bad("只能開啟 .md／.vtt 與 mp3／m4a／wav")),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Open>> {
        // 寫檔走暫存檔 + rename，panic 不會留下改一半的狀態
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn current_path(&self) -> Option<PathBuf> {
        self.lock().as_ref().map(|o| o.path.clone())
    }

    /// 開啟 `.md` / `.vtt`。失敗時原本開著的檔案不變。
    /// 給初稿 `.orig.*` 時開的是定稿，見 [`start_from_draft`]。
    pub fn open(&self, path: &Path) -> Result<(), ApiError> {
        let next = Open::load(&start_from_draft(&transcript::absolute_clean(path))?)?;
        for file in [Some(&next.path), next.audio.as_ref()].into_iter().flatten() {
            self.locator.remember(file);
        }
        *self.lock() = Some(next);
        Ok(())
    }

    /// 手動指定音檔。
    pub fn set_audio(&self, path: &Path) -> Result<(), ApiError> {
        let path = transcript::absolute_clean(path);
        if !path.metadata().is_ok_and(|m| !m.is_dir()) {
            return Err(bad(format!("找不到音檔 {}", path.display())));
        }
        self.lock().as_mut().ok_or_else(not_open)?.audio = Some(path.clone());
        self.locator.remember(&path);
        Ok(())
    }

    /// 目前開著的逐字稿與音檔所在的資料夾。
    fn search_dirs(&self) -> Vec<PathBuf> {
        self.lock()
            .iter()
            .flat_map(|o| [Some(&o.path), o.audio.as_ref()])
            .flatten()
            .filter_map(|p| p.parent().map(Path::to_path_buf))
            .collect()
    }

    /// 開啟拖進頁面的檔案。先找出每個檔案的路徑；逐字稿先開（它會配自己的音檔），
    /// 拖進來的音檔再蓋過配對，或套用到已經開著的逐字稿。
    pub fn open_dropped(&self, files: &[Dropped], uris: &[String]) -> Result<(), ApiError> {
        let (mut transcript, mut audio) = (None, None);
        for f in files {
            let kind = drop_kind(&f.name)
                .ok_or_else(|| bad(format!("不支援的檔案：{}（只收 .md／.vtt 與 mp3／m4a／wav）", f.name)))?;
            let slot = if kind == DropKind::Transcript { &mut transcript } else { &mut audio };
            if slot.is_some() {
                return Err(bad("一次只能拖入一個逐字稿和一個音檔"));
            }
            let query = Query { name: &f.name, size: f.size, mtime_ms: f.mtime_ms, uris };
            let path = self.locator.find(&query, &self.search_dirs()).map_err(|e: locate::Error| {
                err(StatusCode::NOT_FOUND, format!("{}：\n{e}", f.name))
            })?;
            *slot = Some(path);
        }
        if transcript.is_none() && audio.is_none() {
            return Err(bad("沒有收到檔案"));
        }
        if transcript.is_none() && self.current_path().is_none() {
            return Err(bad("請先拖入逐字稿 (.md／.vtt)"));
        }
        if let Some(p) = &transcript {
            self.open(p)?;
        }
        if let Some(p) = &audio {
            self.set_audio(p)?;
        }
        Ok(())
    }

    /// 從磁碟重讀，丟掉記憶體裡的版本。
    pub fn reload(&self) -> Result<(), ApiError> {
        self.open(&self.current_path().ok_or_else(not_open)?)
    }

    pub fn audio_path(&self) -> Option<PathBuf> {
        self.lock().as_ref()?.audio.clone()
    }

    /// 目前開著的逐字稿與音檔（線上更新重啟後要開回來）。
    pub fn opened(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        self.lock().as_ref().map(|o| (o.path.clone(), o.audio.clone()))
    }

    pub fn snapshot(&self) -> Snapshot {
        self.lock().as_ref().map(Open::snapshot).unwrap_or_default()
    }

    /// 同資料夾的逐字稿（依檔名）。沒開檔案時是空的。
    pub fn siblings(&self) -> Result<Vec<Sibling>, ApiError> {
        let Some(current) = self.current_path() else { return Ok(Vec::new()) };
        let dir = current.parent().unwrap_or(Path::new("."));
        let mut out = Vec::new();
        for entry in fs::read_dir(dir).map_err(internal)? {
            let entry = entry.map_err(internal)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().map_err(internal)?.is_dir() || !is_sibling(dir, &name) {
                continue;
            }
            let path = dir.join(&name);
            out.push(Sibling {
                has_audio: transcript::pair_audio(&path).is_some(),
                has_orig: transcript::was_edited(&path),
                current: path == current,
                name,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// 切換到同資料夾的另一份。只收純檔名，不能跳出這個資料夾。
    pub fn open_sibling(&self, name: &str) -> Result<(), ApiError> {
        let current = self.current_path().ok_or_else(not_open)?;
        let dir = current.parent().unwrap_or(Path::new("."));
        if Path::new(name).file_name().is_none_or(|n| n != name) || !is_sibling(dir, name) {
            return Err(bad(format!("不是同資料夾的逐字稿：{name}")));
        }
        self.open(&current.with_file_name(name))
    }

    /// 套用修改並寫回，回傳新的狀態。
    pub fn save(&self, base_hash: &str, edits: Vec<Edit>) -> Result<Snapshot, ApiError> {
        let changed = || conflict("磁碟上的檔案已被外部改動");
        let mut guard = self.lock();
        let open = guard.as_mut().ok_or_else(not_open)?;
        if base_hash != open.hash {
            return Err(changed());
        }
        let edits: BTreeMap<_, _> = edits.into_iter().map(|e| (e.id, e.text)).collect();
        let mut next = open.doc.clone();
        if next.apply(&edits).map_err(|e| bad(e.to_string()))? == 0 {
            return Ok(open.snapshot());
        }
        let out = next.render();
        // 寫進磁碟前先確認讀得回來
        let doc = transcript::parse_by_name(&open.path, &out).map_err(internal)?;
        open.hash = transcript::save(&open.path, out.as_bytes(), &open.hash).map_err(|e| match e {
            transcript::Error::Conflict => changed(),
            e => internal(e),
        })?;
        open.doc = doc;
        Ok(open.snapshot())
    }

    /// 存勾選狀態的 sidecar。
    pub fn save_review(&self, review: Review) -> Result<(), ApiError> {
        let mut guard = self.lock();
        let open = guard.as_mut().ok_or_else(not_open)?;
        transcript::save_review(&open.path, &review).map_err(internal)?;
        open.review = review;
        Ok(())
    }

    /// 在旁邊寫出目前 `.md` 的 `.vtt` 副本。匯出的是已存檔的版本，所以磁碟 hash 要相符。
    /// 既有的 `.vtt` 只有 `overwrite` 時才取代。
    pub fn export_vtt(&self, status: &str, overwrite: bool) -> Result<ExportResult, ApiError> {
        let guard = self.lock();
        let open = guard.as_ref().ok_or_else(not_open)?;
        if open.doc.format != transcript::Format::Md {
            return Err(bad("只有 .md 逐字稿能匯出成 .vtt"));
        }
        let status = status.split_whitespace().collect::<Vec<_>>().join(" ");
        if status.is_empty() {
            return Err(bad("請填 status（例如 proofread）"));
        }
        let bytes = fs::read(&open.path).map_err(|e| bad(e.to_string()))?;
        if transcript::hash(&bytes) != open.hash {
            return Err(conflict("磁碟上的檔案已被外部改動，請先重新載入"));
        }
        let export = vttexport::from_md(&open.path, &bytes, &status).map_err(|e| bad(e.to_string()))?;
        let dst = open.path.with_file_name(&export.name);
        let mut result = ExportResult {
            name: export.name,
            path: dst.to_string_lossy().into_owned(),
            cues: export.cues,
            replaced: false,
            unchanged: false,
        };
        if let Ok(old) = fs::read(&dst) {
            if old == export.text.as_bytes() {
                result.unchanged = true;
                return Ok(result);
            }
            if !overwrite {
                return Err(err(StatusCode::CONFLICT, format!("{} 已存在", result.name)).with_code("exists"));
            }
            result.replaced = true;
        }
        let perms = fs::metadata(&open.path).ok().map(|m| m.permissions());
        transcript::write_atomic(&dst, export.text.as_bytes(), perms).map_err(|e| bad(e.to_string()))?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 把 `testdata/` 的樣本複製到暫存資料夾，旁邊放一個假 mp3。
    fn sample(name: &str) -> (tempfile::TempDir, PathBuf, Vec<u8>) {
        let src = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata").join(name)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        fs::write(&path, &src).unwrap();
        fs::write(dir.path().join("sample.mp3"), b"x").unwrap();
        (dir, path, src)
    }

    fn edit(id: usize, text: &str) -> Vec<Edit> {
        vec![Edit { id, text: text.into() }]
    }

    fn code(e: ApiError) -> Option<&'static str> {
        e.code
    }

    #[test]
    fn md_save_flow() {
        let (_dir, md, src) = sample("sample-ver1.md");
        let s = Session::default();
        s.open(&md).unwrap();
        let st = s.snapshot();
        assert!(st.open && st.has_audio && !st.has_orig && st.meta.is_empty());
        assert_eq!((st.segments.len(), st.eol, st.format, st.segments[0].end_ms), (3, "crlf", "md", 0));

        // 沒有變更就不寫、不備份
        s.save(&st.hash, edit(0, &st.segments[0].body)).unwrap();
        assert!(!transcript::orig_path(&md).exists());

        let st2 = s.save(&st.hash, edit(2, "改過的一段")).unwrap();
        assert!(st2.has_orig && st2.hash != st.hash);
        assert_eq!(st2.segments[2].body, "改過的一段");
        assert_eq!(fs::read(transcript::orig_path(&md)).unwrap(), src);
        assert!(fs::read_to_string(&md).unwrap().contains("改過的一段"));

        assert_eq!(code(s.save(&st.hash, edit(1, "x")).unwrap_err()), Some("conflict"));
        // 選初稿開的是定稿，已經改過的定稿不會被蓋掉
        s.open(&transcript::orig_path(&md)).unwrap();
        assert_eq!(s.snapshot().segments[2].body, "改過的一段");
    }

    #[test]
    fn vtt_save_flow() {
        let (_dir, vtt, src) = sample("sample-ver1.vtt");
        let s = Session::default();
        s.open(&vtt).unwrap();
        let st = s.snapshot();
        assert!(st.format == "vtt" && st.has_audio);
        assert_eq!(st.meta[0], Kv::new("book", "合成樣本 (N00)"));
        assert_eq!(st.segments[0].end_ms, st.segments[1].start_ms);

        let st2 = s.save(&st.hash, edit(2, "改過 & <一段>")).unwrap();
        let got = fs::read_to_string(&vtt).unwrap();
        assert!(got.contains("\n改過 &amp; &lt;一段&gt;\n"));
        assert_eq!(transcript::hash(got.as_bytes()), st2.hash);
        assert_eq!(fs::read(transcript::orig_path(&vtt)).unwrap(), src);

        // 第二次存檔不動備份
        let st3 = s.save(&st2.hash, edit(0, "又改")).unwrap();
        assert_eq!(fs::read(transcript::orig_path(&vtt)).unwrap(), src);

        // 背後被改過
        fs::write(&vtt, [fs::read(&vtt).unwrap(), b"\n".to_vec()].concat()).unwrap();
        assert_eq!(code(s.save(&st3.hash, edit(1, "x")).unwrap_err()), Some("conflict"));

        // 不合法的修改被拒，檔案不動
        fs::write(&vtt, &src).unwrap();
        s.reload().unwrap();
        assert_eq!(s.save(&s.snapshot().hash, edit(1, "a\n\nb")).unwrap_err().status, StatusCode::BAD_REQUEST);
        assert_eq!(fs::read(&vtt).unwrap(), src);

        // .vtt 與同名 .md 的 sidecar 不共用
        s.save_review(Review { segments: BTreeMap::from([("0".into(), true)]), ..Default::default() }).unwrap();
        assert!(vtt.with_file_name("sample-ver1.vtt.review.json").exists());
        assert!(!vtt.with_file_name("sample-ver1.review.json").exists());
    }

    #[test]
    fn failed_open_keeps_current() {
        let (dir, md, _) = sample("sample-ver1.md");
        let s = Session::default();
        s.open(&md).unwrap();
        for (name, body) in [("a.txt", &b"WEBVTT\n"[..]), ("bad.vtt", b"not vtt"), ("big5.md", b"\xa4\xa4\n")] {
            fs::write(dir.path().join(name), body).unwrap();
            assert!(s.open(&dir.path().join(name)).is_err(), "{name}");
        }
        assert!(s.open(&dir.path().join("missing.md")).is_err());
        assert_eq!(s.snapshot().md_name, "sample-ver1.md");
    }

    #[test]
    fn siblings() {
        let (dir, md, src) = sample("sample-ver1.md");
        for name in ["A_10-ver1.md", "A_2-ver1.vtt", "A_2-ver1.orig.vtt", "._A.md", "notes.txt"] {
            fs::write(dir.path().join(name), &src).unwrap();
        }
        fs::write(dir.path().join("A_2-ver1.orig.vtt"), b"draft").unwrap(); // 和定稿不同 = 改過
        fs::create_dir(dir.path().join("sub.md")).unwrap();
        let s = Session::default();
        assert!(s.siblings().unwrap().is_empty());
        assert!(s.open_sibling("A_10-ver1.md").is_err());
        s.open(&md).unwrap();
        let list = s.siblings().unwrap();
        let names: Vec<_> = list.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["A_10-ver1.md", "A_2-ver1.vtt", "sample-ver1.md"]);
        assert!(!list[0].has_audio && list[1].has_orig && list[2].current && list[2].has_audio);
        for name in ["../sample-ver1.md", "A_2-ver1.orig.vtt", "notes.txt", "._A.md", "sub/A.md", ""] {
            assert!(s.open_sibling(name).is_err(), "{name}");
        }
        s.open_sibling("A_10-ver1.md").unwrap();
        let st = s.snapshot();
        assert!(st.md_name == "A_10-ver1.md" && !st.has_audio);
    }

    #[test]
    fn dropped_files() {
        let (dir, md, _) = sample("sample-ver1.md");
        let other = dir.path().join("other.mp3");
        fs::write(&other, b"12").unwrap();
        let dropped = |p: &Path| {
            let meta = fs::metadata(p).unwrap();
            let mtime = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
            Dropped { name: name_of(p), size: meta.len(), mtime_ms: mtime.as_millis() as i64 }
        };
        let uris: Vec<String> = [&md, &other].iter().map(|p| format!("file://{}", p.display())).collect();
        let s = Session::default();
        let refused = |files: &[Dropped]| s.open_dropped(files, &uris).unwrap_err().status;
        assert_eq!(refused(&[]), StatusCode::BAD_REQUEST);
        assert_eq!(refused(&[dropped(&other)]), StatusCode::BAD_REQUEST, "還沒開逐字稿");
        assert_eq!(refused(&[dropped(&md), dropped(&md)]), StatusCode::BAD_REQUEST);
        let missing = Dropped { name: "no.md".into(), size: 1, mtime_ms: 0 };
        assert_eq!(refused(&[missing]), StatusCode::NOT_FOUND);
        if cfg!(windows) {
            return; // 上面的 URI 寫法只適用 Unix
        }
        // 逐字稿和音檔一起拖：拖入的音檔蓋過自動配對
        s.open_dropped(&[dropped(&other), dropped(&md)], &uris).unwrap();
        let st = s.snapshot();
        assert_eq!((st.md_name.as_str(), st.audio_name.as_str()), ("sample-ver1.md", "other.mp3"));
        // 已開著時，靠所在資料夾就找得到
        s.open_dropped(&[dropped(&dir.path().join("sample.mp3"))], &[]).unwrap();
        assert_eq!(s.snapshot().audio_name, "sample.mp3");
        assert_eq!((drop_kind("a.VTT"), drop_kind("a.txt")), (Some(DropKind::Transcript), None));
    }

    #[test]
    fn opening_a_draft_creates_the_final() {
        let (dir, md, src) = sample("sample-ver1.md");
        let draft = transcript::orig_path(&md);
        fs::rename(&md, &draft).unwrap();
        let s = Session::default();
        // 同資料夾清單列出還沒有定稿的初稿
        fs::write(dir.path().join("x.md"), &src).unwrap();
        s.open(&dir.path().join("x.md")).unwrap();
        assert!(s.siblings().unwrap().iter().any(|f| f.name == "sample-ver1.orig.md"));

        s.open_sibling("sample-ver1.orig.md").unwrap();
        assert_eq!(s.snapshot().md_name, "sample-ver1.md");
        assert_eq!(fs::read(&md).unwrap(), src);
        let list = s.siblings().unwrap();
        assert!(list.iter().all(|f| f.name != "sample-ver1.orig.md" && !f.has_orig));

        let hash = s.snapshot().hash;
        s.save(&hash, edit(2, "改過")).unwrap();
        assert_eq!(fs::read(&draft).unwrap(), src, "初稿不動");
        assert!(s.siblings().unwrap().iter().any(|f| f.has_orig));

        // 讀不懂的初稿不會生出定稿
        fs::write(dir.path().join("bad.orig.vtt"), b"not vtt").unwrap();
        assert!(s.open(&dir.path().join("bad.orig.vtt")).is_err());
        assert!(!dir.path().join("bad.vtt").exists());
    }

    #[test]
    fn files_under_root() {
        let (dir, md, _) = sample("sample-ver1.md");
        let mut s = Session::default();
        assert_eq!(s.browse("").unwrap().root, "");
        assert!(s.open_file("sample-ver1.md").is_err());
        s.set_root(dir.path());
        assert_eq!(s.browse("").unwrap().entries.len(), 2);
        assert!(s.open_file("sample.mp3").is_err(), "還沒開逐字稿");
        s.open_file("sample-ver1.md").unwrap();
        assert_eq!(s.snapshot().md_name, name_of(&md));
        fs::write(dir.path().join("other.mp3"), b"x").unwrap();
        s.open_file("other.mp3").unwrap();
        assert_eq!(s.snapshot().audio_name, "other.mp3");
        assert!(s.open_file("../x.md").is_err() && s.browse("..").is_err());
    }

    #[test]
    fn export_vtt() {
        let (_dir, md, src) = sample("sample-ver1.md");
        let s = Session::default();
        assert!(s.export_vtt("proofread", false).is_err());
        s.open(&md).unwrap();
        assert!(s.export_vtt("  ", false).is_err());
        // 樣本資料夾裡本來沒有 sample-ver1.vtt
        let r = s.export_vtt("proofread", false).unwrap();
        assert_eq!((r.name.as_str(), r.cues, r.replaced, r.unchanged), ("sample-ver1.vtt", 3, false, false));
        let vtt = md.with_file_name(&r.name);
        let first = fs::read(&vtt).unwrap();
        assert_eq!(fs::read(&md).unwrap(), src);

        assert!(s.export_vtt("proofread", false).unwrap().unchanged);
        assert_eq!(code(s.export_vtt("in-progress", false).unwrap_err()), Some("exists"));
        assert_eq!(fs::read(&vtt).unwrap(), first);
        assert!(s.export_vtt("in-progress", true).unwrap().replaced);
        assert!(fs::read_to_string(&vtt).unwrap().contains("status: in-progress"));

        fs::write(&md, [src, b"\n".to_vec()].concat()).unwrap();
        assert_eq!(code(s.export_vtt("in-progress", true).unwrap_err()), Some("conflict"));

        s.open(&vtt).unwrap();
        assert!(s.export_vtt("x", true).is_err());
    }
}
