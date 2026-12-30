//! 逐字稿核心：解析成「原樣保留的區塊 + 可編輯的段落」，未改動就寫回時逐位元組相同。
//! 自 sermon-proof 的 `internal/transcript`（Go）移植；不碰網路與 session。

mod doc;
mod pair;
mod save;
mod vtt;
mod vttdoc;

pub use doc::{Document, Format, normalize_eol, parse};
pub use pair::{absolute_clean, final_path, is_orig_name, is_transcript_name, is_vtt_name, pair_audio};
pub use save::{Review, hash, load_review, orig_path, save, save_review, was_edited, write_atomic};
pub use vtt::{Kv, format_vtt_time, from_document, parse_vtt};
pub use vttdoc::parse_vtt_doc;

use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// 磁碟上的檔案不是當初載入的那份。
    Conflict,
    /// 缺少 WEBVTT 檔頭。
    NotVtt,
    /// 不是 UTF-8；硬讀的話，編輯後存檔會弄壞原本的字。
    NotUtf8,
    /// 沒有這個段落，或改後的文字無法寫回成合法的字幕。
    Edit(String),
    /// 時間格式錯誤（只有有損的 VTT 讀取器會回）。
    BadTime(String),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Conflict => write!(f, "磁碟上的檔案在載入後被改動過"),
            Error::NotVtt => write!(f, "不是 WebVTT 檔（缺少 WEBVTT 檔頭）"),
            Error::NotUtf8 => write!(f, "檔案不是 UTF-8 編碼，請先轉成 UTF-8 再開啟"),
            Error::Edit(m) => f.write_str(m),
            Error::BadTime(s) => write!(f, "時間格式錯誤: {s:?}"),
            Error::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// 檔案內容轉文字（BOM 保留在字串裡）。
pub fn decode(bytes: &[u8]) -> Result<&str, Error> {
    std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8)
}

/// 依副檔名選解析器（.vtt 或 .md）。
pub fn parse_by_name(name: &std::path::Path, text: &str) -> Result<Document, Error> {
    if is_vtt_name(name) { parse_vtt_doc(text) } else { Ok(parse(text)) }
}

#[cfg(test)]
mod testutil {
    use std::path::PathBuf;

    /// `testdata/` 下符合副檔名的樣本。
    pub fn samples(ext: &str) -> Vec<(PathBuf, String)> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let out = read_all(&dir, ext);
        assert!(!out.is_empty(), "testdata 沒有 .{ext} 樣本");
        out
    }

    pub fn read_all(dir: &std::path::Path, ext: &str) -> Vec<(PathBuf, String)> {
        let mut out: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == ext))
            .map(|p| {
                let s = String::from_utf8(std::fs::read(&p).unwrap()).unwrap();
                (p, s)
            })
            .collect();
        out.sort();
        out
    }

    /// 固定種子的 xorshift，隨機 round-trip 用。
    pub struct Rng(pub u64);
    impl Rng {
        pub fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 真實語料（唯讀）。沒設環境變數就略過。
    #[test]
    fn corpus_round_trip() {
        let Ok(dir) = std::env::var("TRANSCRIPT_STUDIO_CORPUS") else { return };
        let dir = std::path::Path::new(&dir);
        let md = testutil::read_all(dir, "md");
        for (p, s) in &md {
            assert!(parse(s).render() == *s, "round-trip 不同: {}", p.display());
        }
        let vtt = testutil::read_all(dir, "vtt");
        for (p, s) in &vtt {
            let d = parse_vtt_doc(s).unwrap();
            assert!(d.render() == *s, "round-trip 不同: {}", p.display());
            assert_eq!(parse_vtt(s).unwrap().cues.len(), d.num_segments(), "{}", p.display());
        }
        println!("{}: {} md, {} vtt", dir.display(), md.len(), vtt.len());
        assert!(!md.is_empty() || !vtt.is_empty(), "資料夾裡沒有逐字稿");
    }

    #[test]
    fn non_utf8_is_refused() {
        assert!(matches!(decode(b"\xa4\xa4\n"), Err(Error::NotUtf8)));
        assert_eq!(decode("\u{feff}中".as_bytes()).unwrap(), "\u{feff}中");
    }
}
