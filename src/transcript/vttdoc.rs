//! `.vtt` 讀成同一種 [`Document`]：原樣區塊 + 每個 cue 一個段落。段落的 prefix 是 cue id 行
//! 與時間行（含行尾），body 是解跳脫後的內容。沒改過的 cue 輸出原始位元組；只有使用者改過
//! 的 cue 內容會重新跳脫產生。

use std::sync::LazyLock;

use regex::Regex;

use super::Error;
use super::doc::{Document, Format, Line, Segment, dominant_eol, parse_time_ms, split_lines};
use super::vtt::{Kv, escape, unescape};

/// cue 時間行：`start --> end`，後面可接設定。
static TIMING_RE: LazyLock<Regex> = LazyLock::new(|| {
    let t = r"((?:[0-9]{2,}:)?[0-9]{2}:[0-9]{2}\.[0-9]{3})";
    Regex::new(&format!(r"^{t}[ \t]+-->[ \t]+{t}(?:[ \t].*)?$")).unwrap()
});

fn is_header(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text == "WEBVTT" || text.starts_with("WEBVTT ") || text.starts_with("WEBVTT\t")
}

/// 不是完整 cue 的內容（檔頭、NOTE、STYLE、REGION、奇怪的區塊、多餘空行）一律原樣保留。
/// 只有開頭不是 WEBVTT 才失敗。
pub fn parse_vtt_doc(s: &str) -> Result<Document, Error> {
    let lines = split_lines(s);
    if !lines.first().is_some_and(|l| is_header(l.text)) {
        return Err(Error::NotVtt);
    }
    let mut d = Document::new(Format::Vtt, dominant_eol(&lines));

    let header = lines.iter().take_while(|l| !l.text.is_empty()).count();
    d.push_raw(&lines[..header]);
    let mut rest = &lines[header..];
    while let Some(first) = rest.first() {
        let n = if first.text.is_empty() { 1 } else { rest.iter().take_while(|l| !l.text.is_empty()).count() };
        let (block, tail) = rest.split_at(n);
        if first.text.is_empty() {
            d.push_raw(block);
        } else {
            add_block(&mut d, block);
        }
        rest = tail;
    }
    Ok(d)
}

/// 判斷一個以空行分隔的區塊。
fn add_block(d: &mut Document, block: &[Line]) {
    let first = block[0].text;
    if first == "NOTE" || first.starts_with("NOTE ") || first.starts_with("NOTE\t") {
        if d.meta.is_empty() && d.num_segments() == 0 {
            d.meta = block[1..]
                .iter()
                .filter_map(|l| l.text.split_once(": "))
                .map(|(k, v)| Kv::new(k, v))
                .collect();
        }
        d.push_raw(block);
        return;
    }
    let timing = if TIMING_RE.is_match(first) {
        0
    } else if block.len() > 1 && !first.contains("-->") && TIMING_RE.is_match(block[1].text) {
        1
    } else {
        d.push_raw(block);
        return;
    };
    let (head, payload) = block.split_at(timing + 1);
    // 內容裡的 --> 會讓播放器當成另一個 cue
    if payload.iter().any(|l| l.text.contains("-->")) {
        d.push_raw(block);
        return;
    }
    let m = TIMING_RE.captures(head[timing].text).expect("上面比對過");
    let (Ok(start_ms), Ok(end_ms)) = (parse_time_ms(&m[1]), parse_time_ms(&m[2])) else {
        d.push_raw(block);
        return;
    };
    let prefix: String = head.iter().flat_map(|l| [l.text, l.eol]).collect();
    let mut raw = prefix.clone();
    let mut body = String::new();
    let mut eol = head[timing].eol; // 沒有內容時用時間行的行尾
    for (k, l) in payload.iter().enumerate() {
        if k > 0 {
            body.push_str(eol);
        }
        body.push_str(l.text);
        raw.push_str(l.text);
        raw.push_str(l.eol);
        eol = l.eol;
    }
    let text = unescape(&body);
    d.push_segment(Segment {
        raw,
        id: 0,
        start_ms,
        prefix,
        time: m[1].to_string(),
        sep: String::new(),
        orig_body: text.clone(),
        read_only: escape(&text) != body,
        body: text,
        eol,
        end_ms,
    });
}

/// 擋掉無法寫回成合法 cue 的修改。
pub(super) fn check_edit(seg: &Segment, text: &str) -> Result<(), Error> {
    if seg.read_only {
        return Err(Error::Edit(format!("字幕 {} 含 WebVTT 標籤或未跳脫的 & < >，本工具不編輯這一段", seg.time)));
    }
    if !text.is_empty() && text.split('\n').any(|l| l.is_empty() || l == "\r") {
        return Err(Error::Edit(format!("字幕 {}：段落內不能有空行（WebVTT 會把空行當成字幕結束）", seg.time)));
    }
    Ok(())
}

/// 改過的 cue：id / 時間行照舊，接跳脫後的新內容；清空就只留前綴。
pub(super) fn render_cue(out: &mut String, seg: &Segment, eol: &str) {
    out.push_str(&seg.prefix);
    if seg.body.is_empty() {
        return;
    }
    if !seg.prefix.ends_with('\n') {
        out.push_str(eol); // 時間行是檔案最後一行且沒有換行
    }
    out.push_str(&escape(&seg.body));
    out.push_str(seg.eol);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::transcript::parse_vtt;
    use crate::transcript::testutil::{Rng, samples};

    fn round_trip(name: &str, input: &str) -> Document {
        let d = parse_vtt_doc(input).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(d.render(), input, "{name}");
        d
    }

    fn edit(d: &mut Document, id: usize, text: &str) -> Result<usize, Error> {
        d.apply(&BTreeMap::from([(id, text.to_string())]))
    }

    fn body(d: &Document, id: usize) -> &str {
        &d.segment(id).unwrap().body
    }

    #[test]
    fn round_trip_samples() {
        for (p, s) in samples("vtt") {
            let d = round_trip(&p.display().to_string(), &s);
            assert!(d.num_segments() > 0 && !d.meta.is_empty(), "{}", p.display());
            assert_eq!(parse_vtt(&s).unwrap().cues.len(), d.num_segments());
        }
    }

    #[test]
    fn round_trip_edge_cases() {
        for (name, c) in [
            ("header only", "WEBVTT\n"),
            ("header no eol", "WEBVTT"),
            ("header title", "WEBVTT - some title\nKind: captions\n\n00:00.000 --> 00:01.000\na\n"),
            ("bom", "\u{feff}WEBVTT\n\nNOTE\nbook: x\n\ns001\n00:00.000 --> 00:01.000\nhi\n"),
            ("crlf", "WEBVTT\r\n\r\ns1\r\n00:00.000 --> 00:01.000\r\nhi\r\nthere\r\n\r\n"),
            ("mixed eol", "WEBVTT\r\n\n00:00.000 --> 00:01.000\r\na\nb\r\n\r\n00:01.000 --> 00:02.000\nc\r\n"),
            ("no trailing eol", "WEBVTT\n\n00:00.000 --> 00:01.000\nlast"),
            ("no id", "WEBVTT\n\n00:00.000 --> 00:01.000\nx\n"),
            ("cue settings", "WEBVTT\n\nid\n00:00.000 --> 00:01.000 align:start position:10%\nx\n"),
            ("hours", "WEBVTT\n\n01:02:03.004 --> 100:00:00.000\nx\n"),
            ("style region note", "WEBVTT\n\nSTYLE\n::cue { color: red }\n\nREGION\nid:r\n\nNOTE a comment\nover two lines\n\n00:00.000 --> 00:01.000\nx\n"),
            ("empty payload", "WEBVTT\n\n00:00.000 --> 00:01.000\n\n00:01.000 --> 00:02.000\nx\n"),
            ("empty at eof", "WEBVTT\n\n00:00.000 --> 00:01.000"),
            ("empty at eof nl", "WEBVTT\n\n00:00.000 --> 00:01.000\n"),
            ("many blanks", "WEBVTT\n\n\n\n00:00.000 --> 00:01.000\nx\n\n\n\n"),
            ("spaces line", "WEBVTT\n\n00:00.000 --> 00:01.000\nx\n  \ny\n"),
            ("tags", "WEBVTT\n\n00:00.000 --> 00:01.000\n<v Bob>hi <b>there</b>\n"),
            ("bare amp", "WEBVTT\n\n00:00.000 --> 00:01.000\nAT&T &nbsp;\n"),
            ("arrow in payload", "WEBVTT\n\n00:00.000 --> 00:01.000\na --> b\n"),
            ("bad timing", "WEBVTT\n\n00:00.0 --> 00:01.000\nx\n"),
            ("timing no id", "WEBVTT\n\nx\ny\nz\n"),
            ("id with arrow", "WEBVTT\n\na --> b\n00:00.000 --> 00:01.000\nx\n"),
            ("lone cr", "WEBVTT\n\n00:00.000 --> 00:01.000\nx\ry\n"),
            ("escaped", "WEBVTT\n\n00:00.000 --> 00:01.000\na &amp; b &lt;c&gt; &amp;lt;\n"),
            ("unicode id", "WEBVTT\n\n第一段\n00:00.000 --> 00:01.000\n文字\n"),
        ] {
            round_trip(name, c);
        }
    }

    #[test]
    fn rejects_non_vtt() {
        for s in ["", "\n", "# md\n", "WEBVTTX\n", " WEBVTT\n", "**[00:00.000]** a\n"] {
            assert!(matches!(parse_vtt_doc(s), Err(Error::NotVtt)), "{s:?}");
        }
    }

    #[test]
    fn round_trip_random() {
        let pieces = [
            "\n", "\r\n", "\n", "\n\n", "00:01.000 --> 00:02.500", "01:02:03.004 --> 01:02:04.000 line:0", "s001",
            "NOTE", "NOTE x", "STYLE", "REGION", "文字", "，", " ", "&amp;", "&", "<b>", "&lt;", "-->",
            "[疑似：詞，00:05.420]", "\r", "\u{feff}", "key: value", "id:r",
        ];
        let mut rng = Rng(7);
        for _ in 0..4000 {
            let mut s = ["WEBVTT\n\n", "\u{feff}WEBVTT\r\n\r\n", "WEBVTT - t\n"][rng.below(3)].to_string();
            s.extend((0..rng.below(40)).map(|_| pieces[rng.below(pieces.len())]));
            round_trip("random", &s);
        }
    }

    const SAMPLE: &str = "WEBVTT\r\n\r\nNOTE\r\nbook: 雅各書 (N59)\r\nstatus: proofread\r\n\r\ns001\r\n00:00.000 --> 00:05.000\r\n第一段\r\n\r\ns002\r\n00:05.000 --> 00:09.000 align:start\r\n第二段\r\n第二行\r\n\r\ns003\r\n00:09.000 --> 00:12.000\r\na &amp; b &lt;c&gt;\r\n";

    #[test]
    fn parses_cues() {
        let d = round_trip("sample", SAMPLE);
        assert_eq!((d.format, d.eol, d.num_segments()), (Format::Vtt, "\r\n", 3));
        assert_eq!(d.meta, [Kv::new("book", "雅各書 (N59)"), Kv::new("status", "proofread")]);
        let s = d.segment(1).unwrap();
        assert_eq!((s.start_ms, s.end_ms, s.time.as_str()), (5000, 9000, "00:05.000"));
        assert_eq!(s.body, "第二段\r\n第二行");
        assert_eq!(body(&d, 2), "a & b <c>");
    }

    #[test]
    fn edit_changes_only_that_cue() {
        let mut d = parse_vtt_doc(SAMPLE).unwrap();
        assert_eq!(edit(&mut d, 1, "改過\n兩行 & <x>").unwrap(), 1);
        let want = SAMPLE.replacen("第二段\r\n第二行", "改過\r\n兩行 &amp; &lt;x&gt;", 1);
        assert_eq!(d.render(), want);
        let mut d2 = round_trip("edited", &want);
        assert_eq!(body(&d2, 1), "改過\r\n兩行 & <x>");
        assert_eq!(edit(&mut d2, 1, "改過\n兩行 & <x>").unwrap(), 0);
    }

    #[test]
    fn edit_empty_payload_cases() {
        for (input, text, want) in [
            // 原本沒內容的 cue 填字
            (
                "WEBVTT\n\n00:00.000 --> 00:01.000\n\n00:01.000 --> 00:02.000\nx\n",
                "新",
                "WEBVTT\n\n00:00.000 --> 00:01.000\n新\n\n00:01.000 --> 00:02.000\nx\n",
            ),
            // 時間行是沒換行的檔尾
            ("WEBVTT\r\n\r\n00:00.000 --> 00:01.000", "新", "WEBVTT\r\n\r\n00:00.000 --> 00:01.000\r\n新"),
            // 清空：不留多餘空行
            (
                "WEBVTT\n\n00:00.000 --> 00:01.000\nabc\n\n00:01.000 --> 00:02.000\nx\n",
                "",
                "WEBVTT\n\n00:00.000 --> 00:01.000\n\n00:01.000 --> 00:02.000\nx\n",
            ),
            // 沒有結尾換行的維持沒有
            ("WEBVTT\n\n00:00.000 --> 00:01.000\nlast", "changed", "WEBVTT\n\n00:00.000 --> 00:01.000\nchanged"),
        ] {
            let mut d = parse_vtt_doc(input).unwrap();
            edit(&mut d, 0, text).unwrap();
            assert_eq!(d.render(), want);
        }
    }

    #[test]
    fn rejects_unwritable_edits() {
        let input = "WEBVTT\n\n00:00.000 --> 00:01.000\na\n\n00:01.000 --> 00:02.000\n<b>x</b>\n";
        let mut d = parse_vtt_doc(input).unwrap();
        for bad in ["a\n\nb", "\nb", "b\n"] {
            assert!(edit(&mut d, 0, bad).is_err(), "{bad:?}");
        }
        assert!(d.segment(1).unwrap().read_only);
        assert!(edit(&mut d, 1, "y").is_err());
        assert_eq!(d.render(), input);
        // CRLF 檔案裡的空行同樣要擋
        let mut d = parse_vtt_doc(SAMPLE).unwrap();
        assert!(edit(&mut d, 0, "a\n\nb").is_err());
    }

    #[test]
    fn matches_lossy_reader() {
        for (p, s) in samples("vtt") {
            let d = parse_vtt_doc(&s).unwrap();
            let v = parse_vtt(&s).unwrap();
            for (seg, cue) in d.segments().zip(&v.cues) {
                assert_eq!((seg.start_ms, seg.end_ms), (cue.start_ms, cue.end_ms), "{}", p.display());
            }
        }
    }
}
