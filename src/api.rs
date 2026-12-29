//! 逐字稿的 HTTP API。
//!
//! 逐字稿與音檔是私人資料，**讀取也要 guard**：遠端未登入一律 401。
//! 原版的隨機 token 由權限規則取代：Host 不是 localhost 就不算本機（擋 DNS rebinding），
//! 寫入要帶 `X-Transcript-Studio-Requested`（擋 CSRF）。

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequest, Query, Request, State},
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

use crate::audio;
use crate::auth::{Auth, Level, ReqInfo};
use crate::error::{ApiError, err};
use crate::filedlg::{self, Kind};
use crate::session::{Dropped, Edit, Session};
use crate::transcript::Review;

#[derive(Clone)]
struct App {
    auth: Arc<Auth>,
    session: Arc<Session>,
    plans: Arc<audio::Cache>,
}

pub fn router(auth: Arc<Auth>, session: Arc<Session>) -> Router {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/siblings", get(get_siblings))
        .route("/api/audio", get(get_audio))
        .route("/api/browse", get(get_browse))
        .route("/api/open-file", post(post_open_file))
        .route("/api/pick-md", post(post_pick_transcript))
        .route("/api/pick-audio", post(post_pick_audio))
        .route("/api/open-dropped", post(post_open_dropped))
        .route("/api/open-sibling", post(post_open_sibling))
        .route("/api/reload", post(post_reload))
        .route("/api/save", post(post_save).layer(DefaultBodyLimit::max(32 << 20)))
        .route("/api/export-vtt", post(post_export_vtt))
        .route("/api/review", put(put_review).layer(DefaultBodyLimit::max(4 << 20)))
        .with_state(App { auth, session, plans: Arc::default() })
}

type Reply = Result<Response, ApiError>;

fn reply(value: impl Serialize) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}

/// 讀寫磁碟的工作放到 blocking 執行緒。
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(err(StatusCode::INTERNAL_SERVER_ERROR, format!("內部錯誤: {e}"))))
}

/// 通過權限檢查後才讀 body；解析失敗回本專案的 JSON 錯誤格式。
async fn body<T: DeserializeOwned>(request: Request) -> Result<T, ApiError> {
    Json::<T>::from_request(request, &())
        .await
        .map(|j| j.0)
        .map_err(|e| err(e.status(), e.body_text()))
}

async fn get_state(State(app): State<App>, req: ReqInfo) -> Reply {
    app.auth.guard(&req, Level::Admin, false).await?;
    blocking(move || Ok(reply(app.session.snapshot()))).await
}

async fn get_siblings(State(app): State<App>, req: ReqInfo) -> Reply {
    app.auth.guard(&req, Level::Admin, false).await?;
    blocking(move || app.session.siblings().map(reply)).await
}

async fn get_audio(State(app): State<App>, req: ReqInfo, method: Method) -> Reply {
    app.auth.guard(&req, Level::Admin, false).await?;
    // <audio> 不需要 CORS 就能跨站載入；別的網站不該能在使用者的瀏覽器裡播放它
    let site = req.headers.get("sec-fetch-site").and_then(|v| v.to_str().ok());
    if site.is_some_and(|s| s != "same-origin" && s != "none") {
        return Err(err(StatusCode::FORBIDDEN, "不接受跨站載入音檔"));
    }
    let Some(path) = app.session.audio_path() else {
        return Err(err(StatusCode::NOT_FOUND, "沒有音檔"));
    };
    let (plans, file) = (app.plans.clone(), path.clone());
    let plan = blocking(move || {
        plans.get(&file).map_err(|e| err(StatusCode::NOT_FOUND, format!("無法讀取音檔: {e}")))
    })
    .await?;
    let m4a = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("m4a"));
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let content_type = if m4a { "audio/mp4" } else { mime.as_ref() };
    Ok(audio::serve(&method, &req.headers, &plan, &path, content_type).await)
}

#[derive(Deserialize)]
struct OpenSibling {
    name: String,
}

async fn post_open_sibling(State(app): State<App>, req: ReqInfo, request: Request) -> Reply {
    app.auth.guard(&req, Level::Admin, true).await?;
    let OpenSibling { name } = body(request).await?;
    blocking(move || {
        app.session.open_sibling(&name)?;
        Ok(reply(app.session.snapshot()))
    })
    .await
}

#[derive(Deserialize)]
struct Browse {
    #[serde(default)]
    dir: String,
}

// `--dir` 的瀏覽是啟動者明確開放的範圍，登入的遠端也能用（沒有畫面的主機靠它選檔）。
async fn get_browse(State(app): State<App>, req: ReqInfo, Query(Browse { dir }): Query<Browse>) -> Reply {
    app.auth.guard(&req, Level::Admin, false).await?;
    blocking(move || app.session.browse(&dir).map(reply)).await
}

#[derive(Deserialize)]
struct OpenFile {
    path: String,
}

async fn post_open_file(State(app): State<App>, req: ReqInfo, request: Request) -> Reply {
    app.auth.guard(&req, Level::Admin, true).await?;
    let OpenFile { path } = body(request).await?;
    blocking(move || {
        app.session.open_file(&path)?;
        Ok(reply(app.session.snapshot()))
    })
    .await
}

async fn post_reload(State(app): State<App>, req: ReqInfo) -> Reply {
    app.auth.guard(&req, Level::Admin, true).await?;
    blocking(move || {
        app.session.reload()?;
        Ok(reply(app.session.snapshot()))
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Save {
    base_hash: String,
    edits: Vec<Edit>,
}

async fn post_save(State(app): State<App>, req: ReqInfo, request: Request) -> Reply {
    app.auth.guard(&req, Level::Admin, true).await?;
    let Save { base_hash, edits } = body(request).await?;
    blocking(move || app.session.save(&base_hash, edits).map(reply)).await
}

#[derive(Deserialize)]
struct Export {
    status: String,
    #[serde(default)]
    overwrite: bool,
}

async fn post_export_vtt(State(app): State<App>, req: ReqInfo, request: Request) -> Reply {
    app.auth.guard(&req, Level::Admin, true).await?;
    let Export { status, overwrite } = body(request).await?;
    blocking(move || app.session.export_vtt(&status, overwrite).map(reply)).await
}

// 以下三個只限本機：選檔視窗開在伺服器那台機器上，拖曳找的也是它的磁碟。

async fn pick(app: App, kind: Kind) -> Reply {
    let picked = filedlg::pick(kind).await.map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let Some(path) = picked else {
        return Ok(reply(json!({ "cancelled": true })));
    };
    blocking(move || {
        match kind {
            Kind::Transcript => app.session.open(&path)?,
            Kind::Audio => app.session.set_audio(&path)?,
        }
        Ok(reply(app.session.snapshot()))
    })
    .await
}

async fn post_pick_transcript(State(app): State<App>, req: ReqInfo) -> Reply {
    app.auth.guard(&req, Level::LocalOnly, true).await?;
    pick(app, Kind::Transcript).await
}

async fn post_pick_audio(State(app): State<App>, req: ReqInfo) -> Reply {
    app.auth.guard(&req, Level::LocalOnly, true).await?;
    pick(app, Kind::Audio).await
}

#[derive(Deserialize)]
struct Drop {
    files: Vec<Dropped>,
    #[serde(default)]
    uris: Vec<String>,
}

async fn post_open_dropped(State(app): State<App>, req: ReqInfo, request: Request) -> Reply {
    app.auth.guard(&req, Level::LocalOnly, true).await?;
    let Drop { files, uris } = body(request).await?;
    blocking(move || {
        app.session.open_dropped(&files, &uris)?;
        Ok(reply(app.session.snapshot()))
    })
    .await
}

async fn put_review(State(app): State<App>, req: ReqInfo, request: Request) -> Reply {
    app.auth.guard(&req, Level::Admin, true).await?;
    let review: Review = body(request).await?;
    blocking(move || {
        app.session.save_review(review)?;
        Ok(reply(json!({ "ok": true })))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use axum::body::{Body, to_bytes};
    use axum::extract::ConnectInfo;
    use axum::http::HeaderMap;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::auth::{self, REQUESTED_HEADER};

    const LOCAL: (&str, &str) = ("127.0.0.1:5000", "localhost:10021");
    const REMOTE: (&str, &str) = ("192.168.1.9:5000", "192.168.1.5:10021");
    const WRITE: (&str, &str) = (REQUESTED_HEADER, "1");

    const LOCAL_ONLY: [&str; 3] = ["/api/pick-md", "/api/pick-audio", "/api/open-dropped"];

    const ENDPOINTS: [(&str, &str, &str); 13] = [
        ("POST", "/api/pick-md", "{}"),
        ("POST", "/api/pick-audio", "{}"),
        ("POST", "/api/open-dropped", r#"{"files":[]}"#),
        ("GET", "/api/state", ""),
        ("GET", "/api/siblings", ""),
        ("GET", "/api/audio", ""),
        ("GET", "/api/browse?dir=..", ""),
        ("POST", "/api/open-file", r#"{"path":"sample-ver1.md"}"#),
        ("POST", "/api/open-sibling", r#"{"name":"sample-ver1.md"}"#),
        ("POST", "/api/reload", "{}"),
        ("POST", "/api/save", r#"{"baseHash":"x","edits":[]}"#),
        ("POST", "/api/export-vtt", r#"{"status":"s"}"#),
        ("PUT", "/api/review", "{}"),
    ];

    struct Server {
        app: Router,
        session: Arc<Session>,
        dir: tempfile::TempDir,
    }

    impl Server {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let md = dir.path().join("sample-ver1.md");
            let src = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/sample-ver1.md");
            std::fs::copy(src, &md).unwrap();
            std::fs::write(dir.path().join("sample.mp3"), b"0123456789").unwrap();
            let session = Arc::new(Session::default());
            session.open(&md).unwrap();
            let hash = auth::hash_password("s3cret").unwrap();
            let auth = Arc::new(Auth::with_hash(hash, false, true, true));
            let app = router(auth.clone(), session.clone()).merge(auth::router(auth));
            Self { app, session, dir }
        }

        async fn call(
            &self,
            from: (&str, &str),
            method: &str,
            uri: &str,
            headers: &[(&str, &str)],
            body: &str,
        ) -> (StatusCode, HeaderMap, Vec<u8>) {
            let mut b = Request::builder().method(method).uri(uri).header(header::HOST, from.1);
            if !body.is_empty() {
                b = b.header(header::CONTENT_TYPE, "application/json");
            }
            for (k, v) in headers {
                b = b.header(*k, *v);
            }
            let mut req = b.body(Body::from(body.to_string())).unwrap();
            req.extensions_mut().insert(ConnectInfo(from.0.parse::<SocketAddr>().unwrap()));
            let resp = self.app.clone().oneshot(req).await.unwrap();
            let (parts, body) = resp.into_parts();
            (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap().to_vec())
        }
    }

    fn parse(body: &[u8]) -> Value {
        serde_json::from_slice(body).unwrap_or_else(|_| panic!("不是 JSON: {:?}", String::from_utf8_lossy(body)))
    }

    #[tokio::test]
    async fn remote_without_login_is_401_everywhere() {
        let s = Server::new();
        let rebinding = (LOCAL.0, "evil.example:10021");
        for (method, uri, body) in ENDPOINTS {
            for from in [REMOTE, rebinding] {
                for headers in [&[][..], &[WRITE]] {
                    let (status, _, out) = s.call(from, method, uri, headers, body).await;
                    assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} {from:?}");
                    assert!(parse(&out)["error"].is_string());
                }
            }
        }
        // 解析不了的 body 也是先擋權限
        let (status, ..) = s.call(REMOTE, "POST", "/api/save", &[WRITE], "not json").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn writes_need_the_requested_header() {
        let s = Server::new();
        for (method, uri, body) in ENDPOINTS.iter().filter(|e| e.0 != "GET") {
            let (status, ..) = s.call(LOCAL, method, uri, &[], body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        }
    }

    #[tokio::test]
    async fn remote_login_and_bearer() {
        let s = Server::new();
        let (status, h, _) = s.call(REMOTE, "POST", "/api/login", &[WRITE], r#"{"password":"s3cret"}"#).await;
        assert_eq!(status, StatusCode::OK);
        let cookie = h[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap().to_string();
        let jar = [("cookie", cookie.as_str()), WRITE];
        for uri in ["/api/state", "/api/audio"] {
            assert_eq!(s.call(REMOTE, "GET", uri, &jar, "").await.0, StatusCode::OK, "{uri}");
        }
        assert_eq!(s.call(REMOTE, "POST", "/api/reload", &jar, "{}").await.0, StatusCode::OK);
        let bearer = [("authorization", "Bearer s3cret")];
        assert_eq!(s.call(REMOTE, "POST", "/api/reload", &bearer, "{}").await.0, StatusCode::OK);
    }

    #[tokio::test]
    async fn local_only_endpoints_refuse_logged_in_remote() {
        let s = Server::new();
        let bearer = [("authorization", "Bearer s3cret")];
        for uri in LOCAL_ONLY {
            let (status, _, out) = s.call(REMOTE, "POST", uri, &bearer, r#"{"files":[]}"#).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
            assert!(parse(&out)["error"].is_string());
        }
        // 本機呼叫得到（選檔視窗不在測試裡開）
        let (status, ..) = s.call(LOCAL, "POST", "/api/open-dropped", &[WRITE], r#"{"files":[]}"#).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn state_save_and_export() {
        let s = Server::new();
        let (status, h, out) = s.call(LOCAL, "GET", "/api/state", &[], "").await;
        assert_eq!((status, h[header::CACHE_CONTROL].to_str().unwrap()), (StatusCode::OK, "no-store"));
        let st = parse(&out);
        assert_eq!((&st["open"], &st["mdName"], &st["eol"]), (&json!(true), &json!("sample-ver1.md"), &json!("crlf")));
        assert_eq!((&st["segments"][1]["startMs"], &st["hasAudio"]), (&json!(32780), &json!(true)));
        assert!(st["segments"][0].get("endMs").is_none() && st["review"]["segments"].is_object());

        let save = json!({ "baseHash": st["hash"], "edits": [{ "id": 0, "text": "改" }] }).to_string();
        let (status, _, out) = s.call(LOCAL, "POST", "/api/save", &[WRITE], &save).await;
        assert_eq!((status, &parse(&out)["segments"][0]["body"]), (StatusCode::OK, &json!("改")));
        let (status, _, out) = s.call(LOCAL, "POST", "/api/save", &[WRITE], &save).await;
        assert_eq!((status, &parse(&out)["code"]), (StatusCode::CONFLICT, &json!("conflict")));

        let export = |status: &str| json!({ "status": status }).to_string();
        let (status, ..) = s.call(LOCAL, "POST", "/api/export-vtt", &[WRITE], &export("a")).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, out) = s.call(LOCAL, "POST", "/api/export-vtt", &[WRITE], &export("b")).await;
        assert_eq!((status, &parse(&out)["code"]), (StatusCode::CONFLICT, &json!("exists")));

        let (status, ..) = s.call(LOCAL, "PUT", "/api/review", &[WRITE], r#"{"segments":{"0":true}}"#).await;
        assert_eq!(status, StatusCode::OK);
        assert!(s.dir.path().join("sample-ver1.review.json").exists());

        let (status, _, out) = s.call(LOCAL, "GET", "/api/siblings", &[], "").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(parse(&out).as_array().unwrap().len(), 2); // .md 與剛匯出的 .vtt
    }

    #[tokio::test]
    async fn bad_bodies_are_json_errors_and_large_saves_pass() {
        let s = Server::new();
        let (status, _, out) = s.call(LOCAL, "POST", "/api/save", &[WRITE], "not json").await;
        assert!(status.is_client_error() && parse(&out)["error"].is_string());
        // 超過 axum 預設的 2 MB
        let big = json!({ "baseHash": s.session.snapshot().hash, "edits": [{ "id": 0, "text": "字".repeat(1 << 20) }] });
        let (status, ..) = s.call(LOCAL, "POST", "/api/save", &[WRITE], &big.to_string()).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn audio_ranges_and_cross_site() {
        let s = Server::new();
        let (status, h, out) = s.call(LOCAL, "GET", "/api/audio?p=x", &[("range", "bytes=2-4")], "").await;
        assert_eq!((status, &out[..]), (StatusCode::PARTIAL_CONTENT, &b"234"[..]));
        assert_eq!(h[header::CONTENT_TYPE], "audio/mpeg");
        for site in ["cross-site", "same-site"] {
            let (status, ..) = s.call(LOCAL, "GET", "/api/audio", &[("sec-fetch-site", site)], "").await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{site}");
        }
    }
}
