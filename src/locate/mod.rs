//! 瀏覽器只給得出拖進來的檔案的名稱、大小與修改時間，這裡把它找回磁碟上的路徑：
//! Safari 會附 `file://` URI；其他瀏覽器靠 Spotlight（macOS）和走訪幾個可能的資料夾。
//! 候選檔的大小與 mtime 都相符才算。自 sermon-proof 的 `internal/locate` 移植。
//!
//! 全部是同步的磁碟操作，可能花上十幾秒，請在 blocking 執行緒呼叫。

mod recent;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

use recent::Recent;

/// 開著的檔案附近往下找幾層。
const WALK_DEPTH: usize = 3;
const WIDE_DEPTH: usize = 12;
/// 每個根目錄各自的時限，大硬碟不會拖垮其他的。
const WIDE_DEADLINE: Duration = Duration::from_secs(15);
const SPOTLIGHT_TIMEOUT: Duration = Duration::from_secs(5);

/// 瀏覽器回報的拖曳檔案。
#[derive(Debug, Default)]
pub struct Query<'a> {
    pub name: &'a str,
    pub size: u64,
    /// `File.lastModified`。
    pub mtime_ms: i64,
    /// 同一次拖曳的 `text/uri-list`（可能是空的）。
    pub uris: &'a [String],
}

#[derive(Debug, PartialEq)]
pub enum Error {
    NotFound,
    /// 有多個一模一樣的檔案（給其中一個）。
    Ambiguous(PathBuf),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound => write!(f, "找不到這個檔案的位置，請改用「開啟」／「音檔」按鈕"),
            Error::Ambiguous(p) => {
                write!(f, "有多個一模一樣的檔案（{} 等），請改用「開啟」／「音檔」按鈕", p.display())
            }
        }
    }
}

/// 預設值只搜尋 URI 和給定的資料夾（測試用）；正式執行用 [`Locator::system`]。
#[derive(Default)]
pub struct Locator {
    recent: Recent,
    /// 最後手段要掃的根目錄。
    wide_roots: Vec<PathBuf>,
    spotlight: bool,
}

/// 同一個檔案（重疊的根目錄會用不同寫法找到它兩次）只算一次。
#[derive(Default)]
struct Found(Vec<PathBuf>);

impl Found {
    fn add(&mut self, p: PathBuf, q: &Query) {
        if matches(&p, q) && !self.0.iter().any(|f| same_file::is_same_file(f, &p).unwrap_or(false)) {
            self.0.push(p);
        }
    }
}

impl Locator {
    /// 記住開過的資料夾於 `recent_file`，並在其他方法都找不到時掃家目錄（Windows 加各磁碟）。
    pub fn system(recent_file: Option<PathBuf>) -> Self {
        let mut wide_roots: Vec<PathBuf> = dirs::home_dir().into_iter().collect();
        if cfg!(windows) {
            wide_roots.extend(('C'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).filter(|d| d.is_dir()));
        }
        Self { recent: Recent::load(recent_file), wide_roots, spotlight: cfg!(target_os = "macos") }
    }

    /// 記住開過的檔案所在的資料夾。
    pub fn remember(&self, file: &Path) {
        self.recent.remember(file);
    }

    /// 唯一符合 `q` 的檔案。`dirs` 是快的方法落空時要走訪的資料夾（通常是目前開著的檔案所在）。
    /// 依序嘗試，前一種找到了就不做下一種。
    pub fn find(&self, q: &Query, dirs: &[PathBuf]) -> Result<PathBuf, Error> {
        let mut found = Found::default();
        for p in q.uris.iter().filter_map(|u| uri_path(u)) {
            if p.file_name().is_some_and(|n| n == q.name) {
                found.add(p, q);
            }
        }
        if found.0.is_empty() && self.spotlight {
            spotlight(q.name).into_iter().for_each(|p| found.add(p, q));
        }
        if found.0.is_empty() {
            dirs.iter().for_each(|d| walk_near(d, q, &mut found));
        }
        // 拖進來的檔案幾乎都在開過的資料夾裡，先找那些再掃整個磁碟
        if found.0.is_empty() {
            self.recent.dirs().iter().for_each(|d| walk_near(d, q, &mut found));
        }
        if found.0.is_empty() {
            self.walk_wide(q, &mut found);
        }
        match found.0.len() {
            0 => Err(Error::NotFound),
            1 => Ok(found.0.remove(0)),
            _ => Err(Error::Ambiguous(found.0.remove(0))),
        }
    }

    /// 平行掃所有根目錄。某個根找到了也不停其他的，不同磁碟上的相同副本才看得出來。
    fn walk_wide(&self, q: &Query, found: &mut Found) {
        let name = q.name;
        let hits: Vec<PathBuf> = std::thread::scope(|s| {
            let threads: Vec<_> = self
                .wide_roots
                .iter()
                .map(|root| {
                    s.spawn(move || {
                        let mut hits = Vec::new();
                        let deadline = Instant::now() + WIDE_DEADLINE;
                        walk_tree(root, name, WIDE_DEPTH, Some(deadline), &mut hits);
                        hits
                    })
                })
                .collect();
            threads.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
        });
        hits.into_iter().for_each(|p| found.add(p, q));
    }
}

fn matches(p: &Path, q: &Query) -> bool {
    let Ok(meta) = fs::metadata(p) else { return false };
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    !meta.is_dir()
        && meta.len() == q.size
        && mtime.is_some_and(|d| same_mtime(d.as_millis() as i64, q.mtime_ms))
}

/// WebKit 的 `lastModified` 只到秒，回報整秒時就只比到秒。
fn same_mtime(disk_ms: i64, reported_ms: i64) -> bool {
    disk_ms.abs_diff(reported_ms) <= 1 || (reported_ms % 1000 == 0 && disk_ms - disk_ms % 1000 == reported_ms)
}

/// `file://` URI → 路徑。
fn uri_path(uri: &str) -> Option<PathBuf> {
    let uri = uri.trim();
    let scheme = uri.get(..5)?;
    if !scheme.eq_ignore_ascii_case("file:") {
        return None;
    }
    let rest = uri[5..].split(['?', '#']).next()?;
    let (host, path) = match rest.strip_prefix("//") {
        Some(r) => r.split_at(r.find('/')?),
        None => ("", rest),
    };
    if !path.starts_with('/') {
        return None;
    }
    let mut path = percent_encoding::percent_decode_str(path).decode_utf8().ok()?.into_owned();
    if cfg!(windows) {
        if path.as_bytes().get(2) == Some(&b':') {
            path.remove(0); // file:///C:/dir → C:/dir
        } else if !host.is_empty() && host != "localhost" {
            path = format!("//{host}{path}"); // file://server/share/x → \\server\share\x
        }
        path = path.replace('/', "\\");
    }
    Some(PathBuf::from(path))
}

/// 用檔名查。`mdfind -name` 比的是顯示名稱，有標題標籤的 mp3 顯示的是標題，會找不到。
fn spotlight_query(name: &str) -> String {
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"").replace('*', "\\*");
    format!("kMDItemFSName == \"{escaped}\"")
}

/// macOS 的 Spotlight 索引；其他平台不呼叫。
fn spotlight(name: &str) -> Vec<PathBuf> {
    let Ok(mut child) = Command::new("mdfind")
        .arg(spotlight_query(name))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let Some(mut stdout) = child.stdout.take() else { return Vec::new() };
    // 邊跑邊讀，結果很多時才不會塞住
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let ok = std::io::Read::read_to_string(&mut stdout, &mut out).is_ok();
        let _ = send.send(ok.then_some(out));
    });
    let out = receive.recv_timeout(SPOTLIGHT_TIMEOUT).ok().flatten();
    let _ = child.kill(); // 逾時才有作用
    let _ = child.wait();
    out.unwrap_or_default()
        .lines()
        .map(PathBuf::from)
        .filter(|p| p.file_name().is_some_and(|n| n == name))
        .collect()
}

/// `dir` 和它的上一層（逐字稿與音檔常在相鄰的資料夾）。
fn walk_near(dir: &Path, q: &Query, found: &mut Found) {
    let mut hits = Vec::new();
    for root in [Some(dir), dir.parent()].into_iter().flatten().filter(|r| !r.as_os_str().is_empty()) {
        walk_tree(root, q.name, WALK_DEPTH, None, &mut hits);
    }
    hits.into_iter().for_each(|p| found.add(p, q));
}

/// 不值得進去的資料夾：隱藏的、系統或套件的大樹。只在掃整個磁碟時略過。
fn skip_dir(name: &str) -> bool {
    name.starts_with(['.', '$'])
        || matches!(
            name.to_lowercase().as_str(),
            "appdata" | "node_modules" | "windows" | "program files" | "program files (x86)" | "programdata"
                | "system volume information" | "library"
        )
}

/// 收集 `root` 下名為 `name` 的檔案，最多進到第 `depth` 層。`deadline` 為 None 時不限時間。
/// 不跟隨 symlink；讀不到的資料夾就跳過。
fn walk_tree(root: &Path, name: &str, depth: usize, deadline: Option<Instant>, hits: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        if deadline.is_some_and(|d| Instant::now() > d) {
            return;
        }
        let file_name = entry.file_name();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let skip = deadline.is_some() && skip_dir(&file_name.to_string_lossy());
            if depth > 1 && !skip {
                walk_tree(&entry.path(), name, depth - 1, deadline, hits);
            }
        } else if file_name == name {
            hits.push(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::FileTimes;
    use std::time::SystemTime;

    use super::*;

    const MTIME_MS: i64 = 1_700_000_000_123;

    fn make(p: &Path, body: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
        let t: SystemTime = UNIX_EPOCH + Duration::from_millis(MTIME_MS as u64);
        let file = fs::File::options().write(true).open(p).unwrap();
        file.set_times(FileTimes::new().set_modified(t)).unwrap();
    }

    fn query(size: u64) -> Query<'static> {
        Query { name: "x.md", size, mtime_ms: MTIME_MS, uris: &[] }
    }

    fn wide(roots: Vec<PathBuf>) -> Locator {
        Locator { wide_roots: roots, ..Default::default() }
    }

    #[test]
    fn walk_needs_size_and_mtime() {
        let root = tempfile::tempdir().unwrap();
        let want = root.path().join("a/x.md");
        make(&want, "hello");
        make(&root.path().join("b/x.md"), "other!"); // 同名、大小不同
        let dirs = [root.path().join("a")];
        let l = Locator::default();
        assert_eq!(l.find(&query(5), &dirs), Ok(want));
        assert_eq!(l.find(&Query { mtime_ms: MTIME_MS + 5000, ..query(5) }, &dirs), Err(Error::NotFound));
        assert!(l.find(&Query { mtime_ms: MTIME_MS + 1, ..query(5) }, &dirs).is_ok());
    }

    #[test]
    fn uri_then_ambiguity() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("講 道#1/x.md");
        make(&p, "hello");
        let encoded = percent_encoding::utf8_percent_encode(
            &p.to_string_lossy().replace('\\', "/"),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string()
        .replace("%2F", "/")
        .replace("%3A", ":");
        let uris = [format!("file://{}{encoded}", if encoded.starts_with('/') { "" } else { "/" })];
        let l = Locator::default();
        assert_eq!(l.find(&Query { uris: &uris, ..query(5) }, &[]), Ok(p));

        make(&root.path().join("copy/x.md"), "hello");
        assert!(matches!(l.find(&query(5), &[root.path().join("copy")]), Err(Error::Ambiguous(_))));
    }

    #[test]
    fn parses_file_uris() {
        if cfg!(unix) {
            assert_eq!(uri_path("file:///a%20b/c.md?x#y"), Some("/a b/c.md".into()));
            assert_eq!(uri_path("FILE://localhost/a/b"), Some("/a/b".into()));
            assert_eq!(uri_path("file:/a/b"), Some("/a/b".into()));
        }
        for bad in ["https://x/a", "file:", "file://host", "a", "檔"] {
            assert_eq!(uri_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn wide_walk_when_nothing_is_open() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("信望愛/講道/x.md");
        make(&p, "hello");
        make(&root.path().join(".hidden/x.md"), "hello"); // 隱藏資料夾略過
        let l = wide(vec![root.path().into()]);
        assert_eq!(l.find(&query(5), &[]), Ok(p));
        assert_eq!(l.find(&query(6), &[]), Err(Error::NotFound));
    }

    #[test]
    fn recent_folders_come_before_the_wide_walk() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("a/b/c/d/e/f/g/x.md"); // 開著資料夾的走訪到不了這麼深
        make(&p, "hello");
        // 寬走訪若有執行，這個副本會讓結果變成「有多個」
        let other = tempfile::tempdir().unwrap();
        make(&other.path().join("x.md"), "hello");
        let l = wide(vec![other.path().into()]);
        l.remember(&p.with_file_name("y.mp3"));
        assert_eq!(l.find(&query(5), &[]), Ok(p));
    }

    #[test]
    fn copies_on_different_roots_are_ambiguous() {
        let (r1, r2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        make(&r1.path().join("x.md"), "hello");
        make(&r2.path().join("sub/x.md"), "hello");
        let l = wide(vec![r1.path().into(), r2.path().into()]);
        assert!(matches!(l.find(&query(5), &[]), Err(Error::Ambiguous(_))));
        // 重疊的根目錄找到同一個檔案兩次，仍然是一個
        let l = wide(vec![r1.path().into(), r1.path().join(".")]);
        assert_eq!(l.find(&query(5), &[]), Ok(r1.path().join("x.md")));
    }

    #[test]
    fn spotlight_query_quotes_the_name() {
        assert_eq!(spotlight_query(r#"a"*\.mp3"#), r#"kMDItemFSName == "a\"\*\\.mp3""#);
    }

    #[test]
    fn mtime_tolerance() {
        assert!(same_mtime(5453, 5453) && same_mtime(5453, 5452) && same_mtime(5453, 5000));
        assert!(!same_mtime(5453, 5001) && !same_mtime(5453, 4000) && !same_mtime(5453, 6000));
    }

    #[test]
    fn walk_depth_limit() {
        let root = tempfile::tempdir().unwrap();
        make(&root.path().join("1/2/x.md"), "hello");
        make(&root.path().join("1/2/3/x.md"), "hello");
        let mut hits = Vec::new();
        walk_tree(root.path(), "x.md", 3, None, &mut hits);
        assert_eq!(hits, [root.path().join("1/2/x.md")]);
    }
}
