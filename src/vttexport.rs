//! `.md`（唯一來源）→ 衍生的 WebVTT 副本：一段一個 cue，背景資料（經卷、經文、講員、音檔、
//! 狀態）放在開頭的 NOTE。[`from_md`] 只轉換文字；`export-vtt` 子命令負責寫檔。
//! 自 sermon-proof 的 `internal/vttexport` 與 `tools/mdtovtt` 移植。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, bail, ensure};
use regex::Regex;

use crate::audio;
use crate::transcript::{self, Kv};

/// 講道檔名 `N59_5_10_5_11-ver1[.orig].md`。
static NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(N[0-9]+)_([0-9]+)_([0-9]+)_([0-9]+)_([0-9]+)-ver([0-9]+)(\.orig)?\.md$").unwrap()
});
static FOLDER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(N[0-9]+)_(.+)$").unwrap());

/// 轉換結果，尚未寫到任何地方。
#[derive(Debug)]
pub struct Export {
    pub text: String,
    /// `.vtt` 檔名（`X-ver1.md` → `X-ver1.vtt`）。
    pub name: String,
    pub cues: usize,
    /// 旁邊沒有 mp3 時是 0。
    pub duration_ms: i64,
    /// 來源裡還有幾個 `[疑似`。
    pub suspects: usize,
}

fn base_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// 把 `data`（讀自 `path`，只用它的檔名、資料夾與旁邊的 mp3）轉成 VTT。回傳前會解析回來
/// 和來源段落比對。`status` 由使用者宣告，不自行推斷；`.orig.md` 一律是 `machine-draft`。
pub fn from_md(path: &Path, data: &[u8], status: &str) -> anyhow::Result<Export> {
    let name = base_name(path);
    let split = name.len().saturating_sub(3);
    ensure!(name.get(split..).is_some_and(|e| e.eq_ignore_ascii_case(".md")), "不是 .md 檔");
    let stem = &name[..split];
    let is_orig = stem.ends_with(".orig");
    let stem = stem.strip_suffix(".orig").unwrap_or(stem);
    let base = stem.split("-ver").next().unwrap_or(stem);
    let m = NAME_RE.captures(&name); // None：自由命名，背景資料只有一部分

    let text = transcript::decode(data)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let doc = transcript::parse(text);
    ensure!(doc.num_segments() > 0, "沒有任何段落");

    let dir = path.parent().unwrap_or(Path::new(""));
    let mut mp3 = format!("{base}.mp3");
    let duration_ms = match audio::duration(&dir.join(&mp3)) {
        Ok(d) => d.as_millis() as i64,
        Err(_) => {
            mp3.clear();
            0
        }
    };

    let mut meta = Vec::new();
    let mut add = |key: &str, value: &str| {
        if !value.is_empty() {
            meta.push(Kv::new(key, value));
        }
    };
    if let Some(m) = &m {
        let (code, c1, v1, c2, v2) = (&m[1], &m[2], &m[3], &m[4], &m[5]);
        // 資料夾 <講員>/<代碼>_<書名>/ 提供書名與講員
        let abs = transcript::absolute_clean(dir);
        let folder = base_name(&abs);
        let (book, speaker) = match FOLDER_RE.captures(&folder) {
            Some(f) if &f[1] == code => (f[2].to_string(), abs.parent().map(base_name).unwrap_or_default()),
            _ => Default::default(),
        };
        let mut passage = format!("{c1}:{v1}");
        if c1 != c2 {
            passage += &format!("–{c2}:{v2}");
        } else if v1 != v2 {
            passage += &format!("–{v2}");
        }
        add("book", &if book.is_empty() { code.to_string() } else { format!("{book} ({code})") });
        add("passage", &passage);
        add("speaker", &speaker);
    }
    add("audio", &mp3);
    if duration_ms > 0 {
        add("duration", &transcript::format_vtt_time(duration_ms));
    }
    if let Some(m) = &m {
        add("version", &format!("ver{}", &m[6]));
    }
    if is_orig {
        add("status", "machine-draft");
    } else {
        add("status", status);
        add("draft", &format!("{stem}.orig.vtt"));
    }
    add("timing", "每段開始時間為自動對齊，未經人工校準；結束時間為下一段開始時間");
    let mut note = String::from("「……」與「...」表示停頓、轉折或未完成句，不是刪節");
    if text.contains("???") {
        note += "；「???」表示未知";
    }
    add("notation", &note);
    add("converted-from", &name);

    let out = transcript::from_document(&doc, meta, duration_ms).render();

    let back = transcript::parse_vtt(&out)?;
    let cues = doc.num_segments();
    ensure!(back.cues.len() == cues, "verify: {} cues for {cues} segments", back.cues.len());
    for (i, (seg, cue)) in doc.segments().zip(&back.cues).enumerate() {
        let want = transcript::normalize_eol(&seg.body, "\n");
        if cue.start_ms != seg.start_ms || cue.text != want.trim() {
            bail!("verify: cue {} differs", i + 1);
        }
    }
    Ok(Export {
        text: out,
        name: format!("{stem}{}.vtt", if is_orig { ".orig" } else { "" }),
        cues,
        duration_ms,
        suspects: text.matches("[疑似").count(),
    })
}

/// 展開參數：檔案照用；資料夾取裡面符合講道命名的 `.md`。
fn collect(paths: &[PathBuf]) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for p in paths {
        if !fs::metadata(p).with_context(|| format!("找不到 {}", p.display()))?.is_dir() {
            files.push(p.clone());
            continue;
        }
        for entry in fs::read_dir(p).with_context(|| format!("無法讀取 {}", p.display()))? {
            let path = entry?.path();
            if NAME_RE.is_match(&base_name(&path)) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// 轉一個檔並寫進 `out_dir`，回傳要印的那一行。
fn convert(src: &Path, out_dir: &Path, status: &str, force: bool) -> anyhow::Result<String> {
    let export = from_md(src, &fs::read(src)?, status)?;
    let dst = out_dir.join(&export.name);
    let mut verb = "ok  ";
    if dst.exists() {
        if !force {
            return Ok(format!("SKIP {} (exists; --force replaces it)", export.name));
        }
        if fs::read(&dst).is_ok_and(|old| old == export.text.as_bytes()) {
            return Ok(format!("same {} (unchanged)", export.name));
        }
        verb = "NEW ";
    }
    transcript::write_atomic(&dst, export.text.as_bytes(), None)?;
    let extra = if export.suspects > 0 && !transcript::is_orig_name(src) {
        format!("  ({} '[疑似' still in source, in table or text)", export.suspects)
    } else {
        String::new()
    };
    Ok(format!(
        "{verb} {:<36} {:3} cues  {}{extra}",
        export.name,
        export.cues,
        transcript::format_vtt_time(export.duration_ms)
    ))
}

/// `transcript-studio export-vtt`。任何一個檔失敗就以狀態 1 結束（其餘照做）。
pub fn run_cli(paths: &[PathBuf], out_dir: &Path, status: &str, force: bool) -> anyhow::Result<()> {
    let files = collect(paths)?;
    fs::create_dir_all(out_dir).with_context(|| format!("無法建立 {}", out_dir.display()))?;
    let mut failed = 0;
    for f in &files {
        match convert(f, out_dir, status, force) {
            Ok(line) => println!("{line}"),
            Err(e) => {
                println!("FAIL {}: {e}", base_name(f));
                failed += 1;
            }
        }
    }
    println!("{} files, {failed} failed", files.len());
    if failed > 0 {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::{parse_vtt, parse_vtt_doc};

    const SRC: &str = "# t\r\n\r\n**[00:00.000]** 第一段[疑似：詞，00:05.420]……\r\n\r\n**[00:32.780]** ???\r\n續行\r\n";

    fn sermon_dir(root: &Path) -> PathBuf {
        let dir = root.join("某講員").join("N59_雅各書");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn meta(text: &str) -> std::collections::HashMap<String, String> {
        parse_vtt(text).unwrap().meta.into_iter().map(|kv| (kv.key, kv.value)).collect()
    }

    #[test]
    fn names_status_and_meta() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = sermon_dir(tmp.path());
        let convert = |name: &str, status: &str| from_md(&dir.join(name), SRC.as_bytes(), status).unwrap();

        let r = convert("N59_1_12_1_13-ver1.md", "proofread");
        assert_eq!((r.name.as_str(), r.cues, r.suspects), ("N59_1_12_1_13-ver1.vtt", 2, 1));
        let m = meta(&r.text);
        for (key, want) in [
            ("book", "雅各書 (N59)"),
            ("passage", "1:12–13"),
            ("speaker", "某講員"),
            ("version", "ver1"),
            ("status", "proofread"),
            ("draft", "N59_1_12_1_13-ver1.orig.vtt"),
        ] {
            assert_eq!(m[key], want, "{key}");
        }
        assert!(!m.contains_key("audio") && !m.contains_key("duration"));
        assert!(m["notation"].contains("???"));
        // 編輯器讀回來逐位元組相同
        assert_eq!(parse_vtt_doc(&r.text).unwrap().render(), r.text);

        // 機器初稿不吃宣告的 status，也有自己的檔名
        let o = convert("N59_1_12_1_13-ver1.orig.md", "proofread");
        assert_eq!(o.name, "N59_1_12_1_13-ver1.orig.vtt");
        assert_eq!(meta(&o.text)["status"], "machine-draft");

        // 自由命名也能轉，背景資料只有一部分
        let f = convert("講道.MD", "draft");
        assert_eq!(f.name, "講道.vtt");
        assert!(!meta(&f.text).contains_key("book"));

        // 跨章、單節
        assert_eq!(meta(&convert("N59_1_18_2_3-ver2.md", "x").text)["passage"], "1:18–2:3");
        assert_eq!(meta(&convert("N59_1_1_1_1-ver1.md", "x").text)["passage"], "1:1");
    }

    #[test]
    fn rejects() {
        for (name, data) in [("a.txt", &b"x"[..]), ("中.d", b"x"), ("a.md", b"# nothing\n"), ("a.md", b"\xa4\xa4")] {
            assert!(from_md(Path::new(name), data, "s").is_err(), "{name}");
        }
    }

    #[test]
    fn writes_skips_and_replaces() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = sermon_dir(tmp.path());
        let src = dir.join("N59_1_1_1_1-ver1.md");
        fs::write(&src, SRC).unwrap();
        fs::write(dir.join("notes.md"), "x").unwrap();
        assert_eq!(collect(std::slice::from_ref(&dir)).unwrap(), std::slice::from_ref(&src));

        let out = tmp.path().join("out");
        fs::create_dir(&out).unwrap();
        let dst = out.join("N59_1_1_1_1-ver1.vtt");
        assert!(convert(&src, &out, "a", false).unwrap().starts_with("ok"));
        let first = fs::read(&dst).unwrap();
        assert!(convert(&src, &out, "b", false).unwrap().starts_with("SKIP"));
        assert_eq!(fs::read(&dst).unwrap(), first);
        assert!(convert(&src, &out, "a", true).unwrap().starts_with("same"));
        assert!(convert(&src, &out, "b", true).unwrap().starts_with("NEW"));
        assert_ne!(fs::read(&dst).unwrap(), first);
        assert_eq!(fs::read_to_string(&src).unwrap(), SRC, "來源只讀");
    }
}
