//! `--dir` 指定的資料夾：列出裡面的逐字稿與音檔，讓頁面選。
//!
//! 頁面只送相對路徑（用 `/` 分隔），這裡保證解析結果不會跑出根資料夾：
//! 不接受 `..`、絕對路徑與隱藏名稱；symlink 指到外面的也不算。

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::transcript;

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Dir,
    Transcript,
    /// AI 初稿 `.orig.md` / `.orig.vtt`。
    Draft,
    Audio,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    /// 逐字稿與初稿：找得到同名 mp3。
    pub has_audio: bool,
    /// 只有逐字稿：改過（內容和 `.orig` 不同）。
    pub has_orig: bool,
    /// 只有初稿：已經有定稿。
    pub has_final: bool,
}

/// 根資料夾內的相對路徑轉成實際路徑。空字串是根資料夾本身。不合法或不存在回 `None`。
pub fn resolve(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = Path::new(relative);
    let plain = relative.components().all(|c| match c {
        Component::Normal(n) => !n.to_string_lossy().starts_with('.'),
        _ => false,
    });
    if !plain {
        return None;
    }
    let path = root.join(relative);
    path.canonicalize().ok()?.starts_with(root.canonicalize().ok()?).then_some(path)
}

fn kind_of(path: &Path) -> Option<EntryKind> {
    if path.is_dir() {
        return Some(EntryKind::Dir);
    }
    if transcript::is_transcript_name(path) {
        return Some(if transcript::is_orig_name(path) { EntryKind::Draft } else { EntryKind::Transcript });
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    matches!(ext.as_str(), "mp3" | "m4a" | "wav").then_some(EntryKind::Audio)
}

/// 一層的內容：資料夾在前，其餘依檔名。`dir` 必須是 [`resolve`] 的結果。
pub fn list(root: &Path, dir: &Path) -> io::Result<Vec<Entry>> {
    let root = root.canonicalize()?;
    let mut out = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let Ok(name) = item.file_name().into_string() else { continue };
        if name.starts_with('.') {
            continue;
        }
        let path = dir.join(&name);
        if item.file_type()?.is_symlink() && !path.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
            continue;
        }
        let Some(kind) = kind_of(&path) else { continue };
        let is_transcript = kind == EntryKind::Transcript;
        out.push(Entry {
            has_audio: (is_transcript || kind == EntryKind::Draft) && transcript::pair_audio(&path).is_some(),
            has_orig: is_transcript && transcript::was_edited(&path),
            has_final: transcript::final_path(&path).is_some_and(|f| f.exists()),
            name,
            kind,
        });
    }
    out.sort_by(|a, b| (a.kind != EntryKind::Dir, &a.name).cmp(&(b.kind != EntryKind::Dir, &b.name)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("子資料夾")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        for n in ["a-ver1.md", "a-ver1.orig.md", "a.mp3", "b.VTT", "notes.txt", "._a.md", "子資料夾/c.md"] {
            fs::write(root.join(n), b"x").unwrap();
        }
        fs::write(dir.path().join("outside.md"), b"x").unwrap();
        (dir, root)
    }

    #[test]
    fn resolve_stays_inside_root() {
        let (dir, root) = tree();
        assert_eq!(resolve(&root, ""), Some(root.join("")));
        assert_eq!(resolve(&root, "子資料夾/c.md"), Some(root.join("子資料夾/c.md")));
        let absolute = dir.path().join("outside.md");
        for bad in ["..", "../outside.md", "子資料夾/../../outside.md", ".hidden", "._a.md", "missing.md"] {
            assert_eq!(resolve(&root, bad), None, "{bad}");
        }
        assert_eq!(resolve(&root, absolute.to_str().unwrap()), None);
    }

    #[test]
    fn lists_folders_transcripts_and_audio() {
        let (_dir, root) = tree();
        let got = list(&root, &root).unwrap();
        let names: Vec<_> = got.iter().map(|e| (e.name.as_str(), e.kind)).collect();
        use EntryKind::{Audio, Dir, Draft, Transcript};
        assert_eq!(names, [("子資料夾", Dir), ("a-ver1.md", Transcript), ("a-ver1.orig.md", Draft), ("a.mp3", Audio), ("b.VTT", Transcript)]);
        assert!(got[1].has_audio && !got[1].has_orig && got[2].has_final && got[2].has_audio && !got[4].has_audio);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_leaving_root_are_ignored() {
        use std::os::unix::fs::symlink;
        let (dir, root) = tree();
        symlink(dir.path(), root.join("out")).unwrap();
        symlink(dir.path().join("outside.md"), root.join("link.md")).unwrap();
        symlink(root.join("b.VTT"), root.join("inside.vtt")).unwrap();
        let names: Vec<_> = list(&root, &root).unwrap().into_iter().map(|e| e.name).collect();
        assert!(!names.contains(&"out".to_string()) && !names.contains(&"link.md".to_string()));
        assert!(names.contains(&"inside.vtt".to_string()));
        for bad in ["out", "out/outside.md", "link.md"] {
            assert_eq!(resolve(&root, bad), None, "{bad}");
        }
    }
}
