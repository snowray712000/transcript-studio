//! 檔名判斷與音檔配對。

use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

static VER_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-ver[0-9]+$").unwrap());

/// 絕對路徑，並在字面上消掉 `.` / `..`（不解析 symlink）。
pub fn absolute_clean(path: &Path) -> PathBuf {
    let path = if path.as_os_str().is_empty() { Path::new(".") } else { path };
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// 檔名（不含目錄）。
fn file_name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

/// 最後一個 `.` 起的副檔名（含點）。跟 `Path::extension` 不同：`.md` 這種檔名也算。
pub(super) fn split_ext(name: &str) -> (&str, &str) {
    name.split_at(name.rfind('.').unwrap_or(name.len()))
}

/// 本工具建立的備份（`X.orig.md`、`X.orig.vtt`）。
pub fn is_orig_name(path: &Path) -> bool {
    let n = file_name(path).to_lowercase();
    n.ends_with(".orig.md") || n.ends_with(".orig.vtt")
}

/// 初稿 `X.orig.md` 對應的定稿 `X.md`（`.vtt` 同理）。不是初稿回 `None`。
pub fn final_path(draft: &Path) -> Option<PathBuf> {
    if !is_orig_name(draft) {
        return None;
    }
    let (stem, ext) = split_ext(file_name(draft));
    Some(draft.with_file_name(format!("{}{ext}", &stem[..stem.len() - ".orig".len()])))
}

pub fn is_vtt_name(path: &Path) -> bool {
    split_ext(file_name(path)).1.eq_ignore_ascii_case(".vtt")
}

pub fn is_transcript_name(path: &Path) -> bool {
    is_vtt_name(path) || split_ext(file_name(path)).1.eq_ignore_ascii_case(".md")
}

/// 一次去掉一個已知的尾綴找同名 mp3：`X-ver1-manual.md` 依序試
/// `X-ver1-manual.mp3`、`X-ver1.mp3`、`X.mp3`。
pub fn pair_audio(transcript: &Path) -> Option<PathBuf> {
    let dir = transcript.parent().unwrap_or(Path::new(""));
    let mut base = file_name(transcript);
    if is_transcript_name(transcript) {
        base = split_ext(base).0;
    }
    while !base.is_empty() {
        for ext in [".mp3", ".MP3"] {
            let p = dir.join(format!("{base}{ext}"));
            if p.metadata().is_ok_and(|m| !m.is_dir()) {
                return Some(p);
            }
        }
        base = if let Some(b) = base.strip_suffix(".orig").or_else(|| base.strip_suffix("-manual")) {
            b
        } else {
            &base[..VER_SUFFIX_RE.find(base)?.start()]
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_audio_by_stripping_suffixes() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["N59_1_12_1_13.mp3", "N59_x-ver1.mp3"] {
            std::fs::write(dir.path().join(n), b"").unwrap();
        }
        for (md, want) in [
            ("N59_1_12_1_13-ver1.md", "N59_1_12_1_13.mp3"),
            ("N59_1_12_1_13-ver1-manual.md", "N59_1_12_1_13.mp3"),
            ("N59_1_12_1_13-ver12.orig.md", "N59_1_12_1_13.mp3"),
            ("N59_1_12_1_13.md", "N59_1_12_1_13.mp3"),
            ("N59_1_12_1_13.VTT", "N59_1_12_1_13.mp3"),
            ("N59_1_12_1_13-ver1.vtt", "N59_1_12_1_13.mp3"),
            ("N59_x-ver1-manual.md", "N59_x-ver1.mp3"),
        ] {
            let got = pair_audio(&dir.path().join(md));
            assert_eq!(got, Some(dir.path().join(want)), "{md}");
        }
        assert_eq!(pair_audio(&dir.path().join("other-ver1.md")), None);
    }

    #[test]
    fn final_of_draft() {
        for (draft, want) in [("d/a-ver1.orig.md", Some("d/a-ver1.md")), ("X.ORIG.vtt", Some("X.vtt")), ("a.md", None)] {
            assert_eq!(final_path(Path::new(draft)), want.map(PathBuf::from), "{draft}");
        }
    }

    #[test]
    fn names() {
        for (n, orig) in [("a.orig.md", true), ("X-ver1.ORIG.vtt", true), ("a.md", false), ("X.vtt", false)] {
            assert_eq!(is_orig_name(Path::new(n)), orig, "{n}");
        }
        assert!(is_transcript_name(Path::new("d/.md")) && !is_transcript_name(Path::new("a.mp3")));
    }
}
