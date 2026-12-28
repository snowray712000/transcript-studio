//! 帶 Range 的音檔回應，行為比照 Go 的 `http.ServeContent`（瀏覽器靠它拖曳進度條）。
//! 差別：一次要求多段時不做 multipart，直接回整個檔案（RFC 9110 允許忽略 Range）；
//! 不送 ETag，所以只看 `If-Modified-Since` / 日期形式的 `If-Range`。

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use tokio_util::io::ReaderStream;

use super::mp3::Plan;
use crate::error::err;

#[derive(Debug, PartialEq)]
enum Ranges {
    /// 回整個檔案。
    Full,
    /// 起點、長度。
    One(u64, u64),
    /// 格式不對。
    Invalid,
    /// 全部落在檔案之外。
    NoOverlap,
}

fn parse_range(value: &str, size: u64) -> Ranges {
    if value.is_empty() {
        return Ranges::Full;
    }
    let Some(list) = value.strip_prefix("bytes=") else { return Ranges::Invalid };
    let number = |s: &str| s.parse::<i64>().ok().and_then(|n| u64::try_from(n).ok());
    let mut found = Vec::new();
    let mut no_overlap = false;
    for item in list.split(',').map(str::trim_ascii).filter(|s| !s.is_empty()) {
        let Some((start, end)) = item.split_once('-') else { return Ranges::Invalid };
        let (start, end) = (start.trim_ascii(), end.trim_ascii());
        if start.is_empty() {
            // 後綴：最後 N bytes
            if end.starts_with('-') {
                return Ranges::Invalid;
            }
            let Some(n) = number(end) else { return Ranges::Invalid };
            let n = n.min(size);
            found.push((size - n, n));
            continue;
        }
        let Some(start) = number(start) else { return Ranges::Invalid };
        if start >= size {
            no_overlap = true;
            continue;
        }
        let len = if end.is_empty() {
            size - start
        } else {
            match number(end) {
                Some(end) if end >= start => end.min(size - 1) - start + 1,
                _ => return Ranges::Invalid,
            }
        };
        found.push((start, len));
    }
    match found[..] {
        [(start, len)] => Ranges::One(start, len),
        [] if no_overlap && size > 0 => Ranges::NoOverlap,
        _ => Ranges::Full,
    }
}

/// HTTP 日期只到秒。
fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn header_str(headers: &HeaderMap, name: header::HeaderName) -> &str {
    headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

fn header_date(headers: &HeaderMap, name: header::HeaderName) -> Option<u64> {
    httpdate::parse_http_date(header_str(headers, name)).ok().map(unix_secs)
}

/// 依 `plan` 回應 GET / HEAD。`path` 是 plan 對應的檔案。
pub async fn serve(method: &Method, headers: &HeaderMap, plan: &Plan, path: &Path, content_type: &str) -> Response {
    let size = plan.size();
    let mtime = unix_secs(plan.mtime); // 0 = 不明
    let last_modified = (mtime > 0)
        .then(|| httpdate::fmt_http_date(plan.mtime))
        .and_then(|s| HeaderValue::from_str(&s).ok());
    let with_date = |mut resp: Response| {
        if let Some(v) = &last_modified {
            resp.headers_mut().insert(header::LAST_MODIFIED, v.clone());
        }
        resp
    };

    if mtime > 0 && header_date(headers, header::IF_MODIFIED_SINCE).is_some_and(|t| mtime <= t) {
        return with_date(StatusCode::NOT_MODIFIED.into_response());
    }
    let mut range = header_str(headers, header::RANGE);
    if headers.contains_key(header::IF_RANGE) && header_date(headers, header::IF_RANGE) != Some(mtime) {
        range = ""; // 檔案換過了（或給的是我們沒送過的 ETag）
    }

    let (status, start, len) = match parse_range(range, size) {
        Ranges::Full => (StatusCode::OK, 0, size),
        Ranges::One(start, len) => (StatusCode::PARTIAL_CONTENT, start, len),
        bad => {
            let mut resp = err(StatusCode::RANGE_NOT_SATISFIABLE, "要求的範圍不正確").into_response();
            if bad == Ranges::NoOverlap {
                resp.headers_mut().insert(header::CONTENT_RANGE, content_range(format!("bytes */{size}")));
            }
            return resp;
        }
    };

    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        match plan.open_range(path, start, len).await {
            Ok(reader) => Body::from_stream(ReaderStream::new(reader)),
            Err(e) => return err(StatusCode::NOT_FOUND, format!("無法讀取音檔: {e}")).into_response(),
        }
    };
    let mut resp = Response::new(body);
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    if status == StatusCode::PARTIAL_CONTENT {
        // len 為 0 只會出現在 "bytes=-0"
        let end = (start + len).saturating_sub(1);
        h.insert(header::CONTENT_RANGE, content_range(format!("bytes {start}-{end}/{size}")));
    }
    with_date(resp)
}

fn content_range(s: String) -> HeaderValue {
    HeaderValue::from_str(&s).expect("只有數字與 ASCII")
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;
    use crate::audio::build_plan;
    use crate::audio::testutil::{synth_mp3, write_tmp};

    #[test]
    fn parses_ranges() {
        for (value, want) in [
            ("", Ranges::Full),
            ("bytes=0-", Ranges::One(0, 100)),
            ("bytes=10-19", Ranges::One(10, 10)),
            ("bytes=90-500", Ranges::One(90, 10)),
            ("bytes=-5", Ranges::One(95, 5)),
            ("bytes=-500", Ranges::One(0, 100)),
            ("bytes= 1 - 2 ", Ranges::One(1, 2)),
            ("bytes=100-", Ranges::NoOverlap),
            ("bytes=200-, 0-9", Ranges::One(0, 10)),
            ("bytes=0-1,5-6", Ranges::Full),
            ("bytes=", Ranges::Full),
            ("bytes=5-4", Ranges::Invalid),
            ("bytes=a-", Ranges::Invalid),
            ("bytes=-", Ranges::Invalid),
            ("bytes=--1", Ranges::Invalid),
            ("bytes=5", Ranges::Invalid),
            ("items=0-1", Ranges::Invalid),
        ] {
            assert_eq!(parse_range(value, 100), want, "{value:?}");
        }
        assert_eq!(parse_range("bytes=0-", 0), Ranges::Full);
    }

    #[tokio::test]
    async fn responds_with_partial_content() {
        let (_dir, p) = write_tmp(&synth_mp3(200, false, false));
        let plan = build_plan(&p).unwrap();
        let size = plan.size();
        let get = async |method: Method, pairs: &[(header::HeaderName, &str)]| {
            let headers = pairs.iter().map(|(k, v)| (k.clone(), v.parse().unwrap())).collect();
            let resp = serve(&method, &headers, &plan, &p, "audio/mpeg").await;
            let (parts, body) = resp.into_parts();
            (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap())
        };

        let (status, h, all) = get(Method::GET, &[]).await;
        assert_eq!((status, all.len() as u64), (StatusCode::OK, size));
        assert_eq!(h[header::ACCEPT_RANGES], "bytes");
        let modified = h[header::LAST_MODIFIED].to_str().unwrap().to_string();

        let (status, h, body) = get(Method::GET, &[(header::RANGE, "bytes=100-299")]).await;
        assert_eq!((status, &body[..]), (StatusCode::PARTIAL_CONTENT, &all[100..300]));
        assert_eq!(h[header::CONTENT_RANGE], format!("bytes 100-299/{size}"));
        assert_eq!(h[header::CONTENT_LENGTH], "200");

        let (status, h, body) = get(Method::HEAD, &[(header::RANGE, "bytes=-10")]).await;
        assert_eq!((status, body.len()), (StatusCode::PARTIAL_CONTENT, 0));
        assert_eq!(h[header::CONTENT_LENGTH], "10");

        let (status, h, _) = get(Method::GET, &[(header::RANGE, "bytes=999999-")]).await;
        assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(h[header::CONTENT_RANGE], format!("bytes */{size}"));

        let (status, ..) = get(Method::GET, &[(header::IF_MODIFIED_SINCE, &modified)]).await;
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        let (status, ..) = get(Method::GET, &[(header::RANGE, "bytes=0-1"), (header::IF_RANGE, &modified)]).await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        let old = "Mon, 01 Jan 2001 00:00:00 GMT";
        let (status, ..) = get(Method::GET, &[(header::RANGE, "bytes=0-1"), (header::IF_RANGE, old)]).await;
        assert_eq!(status, StatusCode::OK);
    }
}
