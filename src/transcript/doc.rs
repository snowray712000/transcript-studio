//! `.md` 逐字稿的解析與輸出，以及 md / vtt 共用的 [`Document`]。

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::Error;
use super::vtt::Kv;
use super::vttdoc;

/// 段落第一行：`**[mm:ss.mmm]**` 或不加粗的 `[mm:ss.mmm]`。
/// 群組：1 前綴、2 時間、3 分隔空白、4 內文。
static SEG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^((?:\*\*)?\[([0-9]{1,3}(?::[0-9]{1,3}){1,2}\.[0-9]{3})\](?:\*\*)?)([ \t\x{3000}]*)(.*)$").unwrap()
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Md,
    Vtt,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Md => "md",
            Format::Vtt => "vtt",
        }
    }
}

/// 原樣照抄的一段，或一個可編輯的段落。
#[derive(Clone, Debug)]
pub enum Block {
    Raw(String),
    Segment(Segment),
}

#[derive(Clone, Debug)]
pub struct Segment {
    /// 原始文字（含行尾）。
    pub raw: String,
    pub id: usize,
    pub start_ms: i64,
    /// md：`**[00:00.000]**`；vtt：cue id 行 + 時間行（含行尾）。
    pub prefix: String,
    /// 例如 `00:00.000`。
    pub time: String,
    /// 前綴與內文之間的空白（只有 md）。
    pub sep: String,
    /// 分隔之後的文字；可能含行尾（vtt：已解跳脫）。
    pub body: String,
    /// 解析時的內文，用來判斷有沒有改過。
    pub orig_body: String,
    /// 段落最後一行的行尾（檔尾沒有換行時是空字串）。
    pub eol: &'static str,
    /// 以下只有 vtt。
    pub end_ms: i64,
    /// 字幕含 WebVTT 標籤或未跳脫的 `&`，`body` 無法代表原文。
    pub read_only: bool,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub format: Format,
    /// 開頭 NOTE 區塊的 `key: value`（只有 vtt，唯讀）。
    pub meta: Vec<Kv>,
    pub blocks: Vec<Block>,
    /// 佔多數的行尾，新文字用它。
    pub eol: &'static str,
    /// 段落 id → blocks 的索引。
    seg_idx: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct Line<'a> {
    pub text: &'a str,
    pub eol: &'static str,
}

/// 依 `\n` / `\r\n` 切行並保留行尾；單獨的 `\r` 不算換行。
pub(super) fn split_lines(s: &str) -> Vec<Line<'_>> {
    s.split_inclusive('\n')
        .map(|l| {
            if let Some(text) = l.strip_suffix("\r\n") {
                Line { text, eol: "\r\n" }
            } else if let Some(text) = l.strip_suffix('\n') {
                Line { text, eol: "\n" }
            } else {
                Line { text: l, eol: "" }
            }
        })
        .collect()
}

/// 超過半數的行用 `\r\n` 才算 CRLF。
pub(super) fn dominant_eol(lines: &[Line]) -> &'static str {
    let crlf = lines.iter().filter(|l| l.eol == "\r\n").count();
    if crlf * 2 > lines.len() { "\r\n" } else { "\n" }
}

/// 緊接在段落行後面的這一行是否屬於該段（非空行，且不是標題／表格／引言／清單／程式區塊／段落）。
fn is_continuation(text: &str) -> bool {
    let t = text.trim();
    !(t.is_empty()
        || SEG_RE.is_match(text)
        || t.starts_with(['#', '|', '>'])
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("```"))
}

/// `mm:ss.mmm` 或 `h:mm:ss.mmm` → 毫秒。
pub fn parse_time_ms(s: &str) -> Result<i64, Error> {
    let bad = || Error::BadTime(s.to_string());
    let (hms, ms) = s.rsplit_once('.').ok_or_else(bad)?;
    let ms: i64 = ms.parse().map_err(|_| bad())?;
    let total = hms.split(':').try_fold(0i64, |total, p| {
        let n: i64 = p.parse().ok()?;
        total.checked_mul(60)?.checked_add(n)
    });
    total.and_then(|t| t.checked_mul(1000)?.checked_add(ms)).ok_or_else(bad)
}

/// 任何文字都能解析；認不得的內容就是 Raw。
pub fn parse(s: &str) -> Document {
    let lines = split_lines(s);
    let mut d = Document::new(Format::Md, dominant_eol(&lines));
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let Some(m) = SEG_RE.captures(line.text) else {
            d.push_raw(&[line]);
            i += 1;
            continue;
        };
        let mut raw = format!("{}{}", line.text, line.eol);
        let mut body = m[4].to_string();
        let mut eol = line.eol;
        i += 1;
        while i < lines.len() && is_continuation(lines[i].text) {
            body.push_str(eol); // 上一行的行尾變成內文的一部分
            body.push_str(lines[i].text);
            raw.push_str(lines[i].text);
            raw.push_str(lines[i].eol);
            eol = lines[i].eol;
            i += 1;
        }
        d.push_segment(Segment {
            raw,
            id: 0,
            start_ms: parse_time_ms(&m[2]).unwrap_or(0), // regex 已保證格式
            prefix: m[1].to_string(),
            time: m[2].to_string(),
            sep: m[3].to_string(),
            orig_body: body.clone(),
            body,
            eol,
            end_ms: 0,
            read_only: false,
        });
    }
    d
}

/// 把任何行尾統一成 `eol`。
pub fn normalize_eol(text: &str, eol: &str) -> String {
    let unix = text.replace("\r\n", "\n").replace('\r', "\n");
    if eol == "\n" { unix } else { unix.replace('\n', eol) }
}

impl Document {
    pub(super) fn new(format: Format, eol: &'static str) -> Self {
        Self { format, meta: Vec::new(), blocks: Vec::new(), eol, seg_idx: Vec::new() }
    }

    /// 接在前一個 Raw 後面，沒有就開新的。
    pub(super) fn push_raw(&mut self, lines: &[Line]) {
        if !matches!(self.blocks.last(), Some(Block::Raw(_))) {
            self.blocks.push(Block::Raw(String::new()));
        }
        let Some(Block::Raw(raw)) = self.blocks.last_mut() else { unreachable!() };
        for l in lines {
            raw.push_str(l.text);
            raw.push_str(l.eol);
        }
    }

    pub(super) fn push_segment(&mut self, mut seg: Segment) {
        seg.id = self.seg_idx.len();
        self.seg_idx.push(self.blocks.len());
        self.blocks.push(Block::Segment(seg));
    }

    pub fn num_segments(&self) -> usize {
        self.seg_idx.len()
    }

    pub fn segment(&self, id: usize) -> Option<&Segment> {
        match self.blocks.get(*self.seg_idx.get(id)?)? {
            Block::Segment(s) => Some(s),
            Block::Raw(_) => None,
        }
    }

    pub fn segments(&self) -> impl Iterator<Item = &Segment> {
        self.blocks.iter().filter_map(|b| match b {
            Block::Segment(s) => Some(s),
            Block::Raw(_) => None,
        })
    }

    /// 套用新內文（以段落 id 為鍵），回傳實際改到幾段。任何一段不合法就整批不套用。
    pub fn apply(&mut self, edits: &BTreeMap<usize, String>) -> Result<usize, Error> {
        let mut changed = Vec::new();
        for (&id, text) in edits {
            let seg = self.segment(id).ok_or_else(|| Error::Edit(format!("沒有第 {id} 段")))?;
            let text = normalize_eol(text, self.eol);
            if text == seg.body {
                continue;
            }
            if self.format == Format::Vtt {
                vttdoc::check_edit(seg, &text)?;
            }
            changed.push((self.seg_idx[id], text));
        }
        let n = changed.len();
        for (i, text) in changed {
            if let Block::Segment(seg) = &mut self.blocks[i] {
                seg.body = text;
            }
        }
        Ok(n)
    }

    /// 沒改過的段落輸出原始位元組，round-trip 靠這點保證。
    pub fn render(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            match block {
                Block::Raw(raw) => out.push_str(raw),
                Block::Segment(s) if s.body == s.orig_body => out.push_str(&s.raw),
                Block::Segment(s) if self.format == Format::Vtt => vttdoc::render_cue(&mut out, s, self.eol),
                Block::Segment(s) => {
                    let sep = if s.sep.is_empty() && !s.body.is_empty() { " " } else { &s.sep };
                    out.extend([s.prefix.as_str(), sep, s.body.as_str(), s.eol]);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::testutil::{Rng, samples};

    fn round_trip(name: &str, input: &str) {
        assert_eq!(parse(input).render(), input, "{name}");
    }

    fn edits(list: &[(usize, &str)]) -> BTreeMap<usize, String> {
        list.iter().map(|&(i, t)| (i, t.to_string())).collect()
    }

    const SAMPLE: &str = "# 標題\r\n\r\n- 說明\r\n\r\n## 一、逐字稿\r\n\r\n**[00:00.000]** 第一段[疑似：詞，00:05.420]……\r\n\r\n**[00:32.780]** 第二段\r\n\r\n## 二、清單\r\n\r\n| a | b |\r\n| 00:05.420 | 詞 |\r\n";

    #[test]
    fn round_trip_samples() {
        for (p, s) in samples("md") {
            round_trip(&p.display().to_string(), &s);
            assert!(parse(&s).num_segments() > 0);
        }
    }

    #[test]
    fn round_trip_edge_cases() {
        for (name, c) in [
            ("empty", ""),
            ("no trailing", "**[00:00.000]** a"),
            ("bom", "\u{feff}# t\n\n**[00:01.000]** a\n"),
            ("mixed eol", "# t\r\n\n**[00:01.000]** a\r\n\r\n[00:02.000] b\n"),
            ("only blank", "\n\n\n"),
            ("lone cr", "x\ry\n**[00:01.000]** a\rb\n"),
            ("no sep", "**[00:01.000]**\n"),
            ("fullwidth", "**[00:01.000]**\u{3000}a\n"),
            ("hours", "[1:02:03.004] a\n"),
            ("table", "| a | b |\n| - | - |\n| 00:01.000 | x |\n"),
            ("unknown", "random\n\n[not a time] x\n"),
        ] {
            round_trip(name, c);
        }
    }

    #[test]
    fn round_trip_random() {
        let pieces = [
            "**[00:01.000]**", "[02:03.456]", " ", "\u{3000}", "文字", "，", "[疑似：詞，00:05.420]", "\n", "\r\n",
            "\r", "#", "|", "- ", "...", "……", "\u{feff}",
        ];
        let mut rng = Rng(1);
        for _ in 0..3000 {
            let s: String = (0..rng.below(30)).map(|_| pieces[rng.below(pieces.len())]).collect();
            round_trip("random", &s);
        }
    }

    #[test]
    fn parses_segments() {
        let d = parse(SAMPLE);
        assert_eq!((d.num_segments(), d.eol), (2, "\r\n"));
        let s = d.segment(1).unwrap();
        assert_eq!((s.start_ms, s.time.as_str(), s.body.as_str(), s.eol), (32780, "00:32.780", "第二段", "\r\n"));
        assert_eq!(d.segment(0).unwrap().body, "第一段[疑似：詞，00:05.420]……");
    }

    #[test]
    fn plain_prefix_and_continuation() {
        let d = parse("[00:01.000] a\nb\n\n[00:02.000] c\n# h\n");
        assert_eq!(d.num_segments(), 2);
        assert_eq!(d.segment(0).unwrap().body, "a\nb");
        assert_eq!(d.segment(1).unwrap().body, "c");
    }

    #[test]
    fn fullwidth_digits_are_not_a_timestamp() {
        assert_eq!(parse("[００:０１.０００] a\n").num_segments(), 0);
    }

    #[test]
    fn edit_changes_only_that_segment() {
        let mut d = parse(SAMPLE);
        assert_eq!(d.apply(&edits(&[(1, "第二段改過\n新行")])).unwrap(), 1);
        let want = SAMPLE.replacen("**[00:32.780]** 第二段\r\n", "**[00:32.780]** 第二段改過\r\n新行\r\n", 1);
        assert_eq!(d.render(), want);
    }

    #[test]
    fn unchanged_text_is_noop_and_bad_id_fails() {
        let mut d = parse(SAMPLE);
        assert_eq!(d.apply(&edits(&[(0, "第一段[疑似：詞，00:05.420]……"), (1, "第二段")])).unwrap(), 0);
        assert_eq!(d.render(), SAMPLE);
        assert!(d.apply(&edits(&[(0, "改"), (9, "x")])).is_err());
        assert_eq!(d.render(), SAMPLE, "失敗的批次不可套用任何一段");
    }

    #[test]
    fn edit_last_line_without_eol() {
        let mut d = parse("**[00:00.000]** a");
        d.apply(&edits(&[(0, "b")])).unwrap();
        assert_eq!(d.render(), "**[00:00.000]** b");
    }

    #[test]
    fn huge_time_does_not_overflow() {
        assert!(parse_time_ms("99999999999999999999:00.000").is_err());
        assert!(parse_time_ms("9999999999999999:00.000").is_err());
        assert_eq!(parse_time_ms("1:02:03.004").unwrap(), 3_723_004);
    }
}
