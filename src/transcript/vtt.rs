//! 簡化的 WebVTT 讀寫器，給「.md → .vtt」轉換與驗證用。**有損**（丟掉 CRLF、BOM、STYLE、
//! cue 設定等），不可拿來存使用者的檔案。

use serde::Serialize;

use super::Error;
use super::doc::{Document, normalize_eol, parse_time_ms};

/// metadata NOTE 區塊的一行。JSON 欄位名沿用 Go 版的大寫（前端改寫時一起調整）。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Kv {
    #[serde(rename = "Key")]
    pub key: String,
    #[serde(rename = "Value")]
    pub value: String,
}

impl Kv {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self { key: key.into(), value: value.into() }
    }
}

/// 一個字幕 = 一個逐字稿段落。
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub id: String,
    pub start_ms: i64,
    pub end_ms: i64,
    /// 解跳脫後，行以 `\n` 分隔。
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vtt {
    pub meta: Vec<Kv>,
    pub cues: Vec<Cue>,
}

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// 只掃一遍：`&amp;lt;` 要變成 `&lt;`，不能再解一次。
pub(super) fn unescape(mut s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    while let Some(i) = s.find('&') {
        out.push_str(&s[..i]);
        s = &s[i..];
        let (ch, len) = [("&lt;", '<'), ("&gt;", '>'), ("&amp;", '&')]
            .iter()
            .find(|(e, _)| s.starts_with(e))
            .map_or(('&', 1), |&(e, c)| (c, e.len()));
        out.push(ch);
        s = &s[len..];
    }
    out.push_str(s);
    out
}

/// 段落 → cue：內文去頭尾空白、行尾改成 `\n`，其他不動。
/// `duration_ms` 是音檔長度（最後一個 cue 的結束時間；<= 0 表示未知）。
pub fn from_document(d: &Document, meta: Vec<Kv>, duration_ms: i64) -> Vtt {
    let segs: Vec<_> = d.segments().collect();
    let cues = segs
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let end = segs.get(i + 1).map_or(duration_ms, |n| n.start_ms);
            Cue {
                id: format!("s{:03}", i + 1),
                start_ms: s.start_ms,
                end_ms: if end <= s.start_ms { s.start_ms + 1000 } else { end },
                text: normalize_eol(&s.body, "\n").trim().to_string(),
            }
        })
        .collect();
    Vtt { meta, cues }
}

/// `mm:ss.mmm`（一小時以上 `hh:mm:ss.mmm`）。
pub fn format_vtt_time(ms: i64) -> String {
    let (h, m, s, f) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000);
    if h > 0 { format!("{h:02}:{m:02}:{s:02}.{f:03}") } else { format!("{m:02}:{s:02}.{f:03}") }
}

impl Vtt {
    /// `\n` 行尾、結尾有換行。
    pub fn render(&self) -> String {
        let mut out = String::from("WEBVTT\n");
        if !self.meta.is_empty() {
            out.push_str("\nNOTE\n");
            for kv in &self.meta {
                let value = kv.value.replace("-->", "->");
                let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
                out.push_str(&format!("{}: {value}\n", kv.key));
            }
        }
        for c in &self.cues {
            out.push('\n');
            if !c.id.is_empty() {
                out.push_str(&c.id);
                out.push('\n');
            }
            out.push_str(&format!("{} --> {}\n", format_vtt_time(c.start_ms), format_vtt_time(c.end_ms)));
            out.push_str(&escape(&c.text));
            out.push('\n');
        }
        out
    }
}

/// 讀 [`Vtt::render`] 產生的檔（或一般 WebVTT：忽略 cue 設定與 STYLE / REGION / 其他 NOTE）。
pub fn parse_vtt(s: &str) -> Result<Vtt, Error> {
    let s = s.strip_prefix('\u{feff}').unwrap_or(s).replace("\r\n", "\n").replace('\r', "\n");
    if s != "WEBVTT" && !s.starts_with("WEBVTT\n") && !s.starts_with("WEBVTT ") {
        return Err(Error::NotVtt);
    }
    let mut v = Vtt::default();
    let mut have_meta = false;
    // 第一塊是檔頭；cue 前面要有空行
    for block in s.split("\n\n").skip(1) {
        let block = block.trim_matches('\n');
        if block.is_empty() {
            continue;
        }
        let lines: Vec<&str> = block.split('\n').collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")).filter(|&i| i <= 1) else {
            if lines[0] == "NOTE" && !have_meta {
                have_meta = true;
                v.meta.extend(lines[1..].iter().filter_map(|l| l.split_once(": ")).map(|(k, val)| Kv::new(k, val)));
            }
            continue;
        };
        let (start, end) = lines[ti].split_once("-->").expect("上面找過");
        let end = end.split_whitespace().next().unwrap_or("");
        v.cues.push(Cue {
            id: if ti == 1 { lines[0].to_string() } else { String::new() },
            start_ms: parse_time_ms(start.trim())?,
            end_ms: parse_time_ms(end)?,
            text: unescape(&lines[ti + 1..].join("\n")),
        });
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::parse;
    use crate::transcript::testutil::samples;

    #[test]
    fn from_md_samples() {
        for (p, s) in samples("md") {
            let d = parse(&s);
            let meta = vec![Kv::new("book", "合成樣本 (N00)"), Kv::new("status", "proofread")];
            let out = from_document(&d, meta.clone(), 0).render();
            let back = parse_vtt(&out).unwrap();
            assert_eq!(back.cues.len(), d.num_segments(), "{}", p.display());
            for (c, seg) in back.cues.iter().zip(d.segments()) {
                assert_eq!(c.start_ms, seg.start_ms);
                assert_eq!(c.text, normalize_eol(&seg.body, "\n").trim());
                assert!(c.end_ms > c.start_ms);
            }
            assert_eq!(back.meta, meta);
            assert_eq!(back.render(), out, "{}", p.display());
        }
    }

    #[test]
    fn escape_and_multiline() {
        let d = parse("[00:01.000] a <b> & c --> d\r\n  續行\r\n\r\n[00:05.500] 第二段\r\n");
        let out = from_document(&d, Vec::new(), 9000).render();
        assert_eq!(out.matches("-->").count(), 2, "內容的 --> 要跳脫:\n{out}");
        let back = parse_vtt(&out).unwrap();
        assert_eq!(back.cues[0].text, "a <b> & c --> d\n  續行");
        assert_eq!((back.cues[0].end_ms, back.cues[1].end_ms), (5500, 9000));
    }

    #[test]
    fn time_format() {
        assert_eq!(format_vtt_time(61 * 60_000 + 2500), "01:01:02.500");
        assert_eq!(format_vtt_time(9680), "00:09.680");
    }

    #[test]
    fn single_pass_unescape() {
        assert_eq!(unescape("&amp;lt; & &nbsp; &"), "&lt; & &nbsp; &");
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        assert!(parse_vtt("# not vtt").is_err());
        assert!(parse_vtt("WEBVTT\n\n00:01.000 -->\nx\n").is_err());
    }
}
