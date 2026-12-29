mod api;
mod audio;
mod auth;
mod browse;
mod error;
mod filedlg;
mod launch;
mod locate;
mod session;
mod tls;
mod transcript;
mod update;
mod vttexport;

use std::io::{ErrorKind, IsTerminal};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::{
    Router,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use axum_server::tls_rustls::RustlsConfig;
use clap::{Parser, Subcommand};
use rust_embed::{EmbeddedFile, RustEmbed};
use tokio::net::TcpListener;
use tokio::task::JoinSet;

use crate::auth::{Auth, NAME, ReqInfo};
use crate::error::err;
use crate::locate::Locator;
use crate::session::Session;

/// 前端 build 結果（web/dist）。debug build 時 rust-embed 直接讀磁碟，改前端不必重編 Rust。
#[derive(RustEmbed)]
#[folder = "web/dist/"]
#[allow_missing = true]
struct Assets;

/// 預設 port：開發建置 10020、release 10021（開發版與已安裝的穩定版可同時跑）。
const DEFAULT_PORT: u16 = if cfg!(debug_assertions) { 10020 } else { 10021 };
/// port 被佔用時往上找幾個，都不行再讓 OS 分配。
const PORT_SEARCH_RANGE: u16 = 20;
/// 線上更新重啟時，舊程序用這個環境變數交代「目前開著哪個檔」（JSON：[逐字稿, 音檔]）。
const OPEN_ENV: &str = "TRANSCRIPT_STUDIO_OPEN";

#[derive(Parser)]
#[command(
    version,
    about,
    args_conflicts_with_subcommands = true,
    after_help = "背景執行（Linux / macOS，需要 tmux；--start / --stop 要放第一個）：\n  \
                  transcript-studio --start [選項]   在 tmux 裡啟動（選項見 --start --help）\n  \
                  transcript-studio --stop           停止"
)]
struct Args {
    #[command(subcommand)]
    cmd: Option<Cmd>,

    /// 要開啟的逐字稿（.md / .vtt），可以再加一個音檔；不給音檔時自動找同名 mp3。
    #[arg(value_name = "檔案", num_args = 0..=2)]
    files: Vec<PathBuf>,

    /// 讓頁面從這個資料夾（含子資料夾）選逐字稿與音檔；遠端登入後也能用。
    #[arg(long, value_name = "資料夾")]
    dir: Option<PathBuf>,

    /// 啟動後不要自動開瀏覽器。
    #[arg(long)]
    no_open: bool,

    /// 監聽位址。預設只有本機；要給區網用請明確指定（會自動啟用 HTTPS）。
    /// 可指定多個：--host 127.0.0.1,192.168.1.5 或重複 --host；0.0.0.0 代表全部。
    #[arg(long, value_delimiter = ',', default_values_t = [IpAddr::V4(Ipv4Addr::LOCALHOST)])]
    host: Vec<IpAddr>,

    /// 監聽 port（debug 預設 10020、release 預設 10021）。被佔用時自動往上找。
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,

    /// 強制使用 HTTPS（loopback 預設是 http）。
    #[arg(long, conflicts_with = "http")]
    https: bool,

    /// 強制使用 http（即使 --host 非 loopback）。注意：遠端將無法登入。
    #[arg(long)]
    http: bool,

    /// 自備伺服器憑證（PEM），需搭配 --key。
    #[arg(long, requires = "key")]
    cert: Option<PathBuf>,

    /// 自備伺服器私鑰（PEM），需搭配 --cert。
    #[arg(long, requires = "cert")]
    key: Option<PathBuf>,

    /// 額外寫入伺服器憑證的名稱或 IP，可重複指定。
    #[arg(long = "san")]
    sans: Vec<String>,

    /// 連本機也要登入（共用主機、反向代理的情境）。
    #[arg(long)]
    no_trust_loopback: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// 產生本機 CA 與伺服器憑證，並顯示各裝置的信任方式。
    Trust {
        /// 把 CA 匯入這台機器（Windows: certutil -user；macOS: security add-trusted-cert；Linux 只印說明）。
        #[arg(long, conflicts_with = "from")]
        install: bool,
        /// 額外寫入憑證的名稱或 IP，可重複指定。
        #[arg(long = "san")]
        sans: Vec<String>,
        /// 從另一台的服務下載 CA（例如 https://192.168.1.5:10021），存到使用者目錄；不用 sudo、不改系統信任清單。
        #[arg(long)]
        from: Option<String>,
        /// 與 --from 一起用：預期的 SHA-256 指紋，不符就失敗。
        #[arg(long, requires = "from")]
        fingerprint: Option<String>,
        /// 與 --from 一起用：存檔位置（預設 ~/transcript-studio-ca.crt）。
        #[arg(long, requires = "from")]
        out: Option<PathBuf>,
    },
    /// 從 GitHub Release 更新這個執行檔（不重啟）。
    Update {
        /// 只查詢有沒有新版。
        #[arg(long)]
        check: bool,
    },
    /// 由 .md 逐字稿產生 WebVTT 副本（.md 只讀）。
    ExportVtt {
        /// .md 檔，或資料夾（取裡面符合 N59_1_2_3_4-verN.md 命名的檔）。
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// 輸出資料夾。
        #[arg(short, long)]
        out: PathBuf,
        /// 寫進 NOTE 的 status（.orig.md 一律是 machine-draft）。
        #[arg(long, default_value = "proofread")]
        status: String,
        /// 取代已經存在的 .vtt。
        #[arg(long)]
        force: bool,
    },
}

fn main() -> anyhow::Result<()> {
    // ureq 與 axum-server 都用這個預設；要在任何 TLS 操作之前設定。重複設定只會回 Err，可忽略。
    // rustls 把 ring 標為 deprecated（沒有後量子演算法）；專案指定用 ring。
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    launch::dispatch()?;
    update::remember_exe();
    let mut args = Args::parse();
    args.host = normalize_hosts(&args.host);
    match args.cmd {
        Some(Cmd::Update { check }) => return update::run_cli(check),
        Some(Cmd::Trust { from: Some(url), fingerprint, out, .. }) => {
            return tls::fetch_ca(&url, fingerprint.as_deref(), out);
        }
        Some(Cmd::Trust { install, sans, .. }) => return run_trust(install, &sans),
        Some(Cmd::ExportVtt { paths, out, status, force }) => {
            return vttexport::run_cli(&paths, &out, &status, force);
        }
        None => {}
    }

    // 線上更新重啟時開回原本的檔案。讀完就清掉（要在 tokio 多執行緒啟動前）
    let reopen = std::env::var(OPEN_ENV).ok();
    // SAFETY: 啟動階段只有主執行緒
    unsafe { std::env::remove_var(OPEN_ENV) };

    // 線上更新後的重新啟動：等舊程序放掉 port，沿用同一個 port
    let restart = update::restart_info();
    if let Some((pid, _)) = restart {
        update::wait_pid_exit(pid);
    }

    let use_tls = !args.http && (args.https || args.cert.is_some() || !all_loopback(&args.host));
    // 讀密碼環境變數並移除，要在 tokio 多執行緒啟動前做
    let auth = Arc::new(Auth::init(!args.no_trust_loopback, use_tls)?);

    let recent = dirs::config_dir().map(|d| d.join(NAME).join("recent-dirs.json"));
    let mut session = Session::new(Locator::system(recent));
    if let Some(dir) = &args.dir {
        anyhow::ensure!(dir.is_dir(), "--dir 不是資料夾: {}", dir.display());
        session.set_root(dir);
    }
    match reopen.and_then(|s| serde_json::from_str::<(PathBuf, Option<PathBuf>)>(&s).ok()) {
        // 重啟後檔案可能已經不在：印警告就好，不要讓服務起不來
        Some((md, audio)) => {
            if let Err(e) = open_files(&session, Some(&md), audio.as_deref()) {
                println!("警告: {e}");
            }
        }
        None => {
            let (md, audio) = args.opened_files();
            // 只給音檔沒有意義：還沒開逐字稿不能指定音檔
            open_files(&session, md.as_deref(), audio.as_deref())?;
        }
    }

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(args, auth, Arc::new(session), restart, use_tls))
}

impl Args {
    /// 命令列給的（逐字稿, 音檔）。
    fn opened_files(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        let pick = |want| self.files.iter().rev().find(|f| transcript::is_transcript_name(f) == want).cloned();
        (pick(true), pick(false))
    }
}

fn open_files(session: &Session, md: Option<&Path>, audio: Option<&Path>) -> anyhow::Result<()> {
    if let Some(md) = md {
        session.open(md).map_err(|e| anyhow::anyhow!("無法開啟: {}", e.message))?;
    }
    if let Some(audio) = audio {
        session.set_audio(audio).map_err(|e| anyhow::anyhow!("無法使用音檔: {}", e.message))?;
    }
    Ok(())
}

async fn serve(args: Args, auth: Arc<Auth>, session: Arc<Session>, restart: Option<(u32, u16)>, use_tls: bool) -> anyhow::Result<()> {
    // 先備妥憑證，失敗就不要繼續啟動
    let material = if use_tls {
        Some(match (&args.cert, &args.key) {
            (Some(c), Some(k)) => tls::Material { cert: c.clone(), key: k.clone(), ca: None, sans: Vec::new() },
            _ => tls::ensure(&args.sans)?,
        })
    } else {
        None
    };
    let ca_pem = material.as_ref().and_then(|m| m.ca.as_ref()).and_then(|p| std::fs::read(p).ok());
    let fingerprint = ca_pem.as_deref().and_then(|p| tls::fingerprint_pem(p).ok());

    let mut app = Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/version", get(|| async { env!("CARGO_PKG_VERSION") }))
        // 更新紀錄原文；哪些版本要顯示由前端決定
        .route("/api/changelog", get(|| async { include_str!("../doc/Versions.md") }))
        .merge(auth::router(auth.clone()))
        .merge(update::router(auth.clone()))
        .merge(api::router(auth.clone(), session.clone()));
    if let Some(pem) = ca_pem {
        let fp = fingerprint.clone().unwrap_or_default();
        app = app
            .route(
                "/ca.crt",
                get(move || {
                    let pem = pem.clone();
                    async move {
                        (
                            [
                                (header::CONTENT_TYPE, "application/x-x509-ca-cert"),
                                (header::CONTENT_DISPOSITION, "attachment; filename=\"transcript-studio-ca.crt\""),
                            ],
                            pem,
                        )
                    }
                }),
            )
            .route("/trust", get(move |req: ReqInfo| trust_page(req, fp.clone())));
    }
    let app = app.fallback(static_handler);

    let listeners = match restart {
        Some((_, port)) => bind_retry(&args.host, port).await?,
        None => bind(&args.host, args.port).await?,
    };
    let addrs = listeners.iter().map(TcpListener::local_addr).collect::<std::io::Result<Vec<_>>>()?;
    let port = addrs[0].port();
    if port != args.port && restart.is_none() {
        println!("port {} 已被佔用，改用 {port}", args.port);
    }
    print_urls(&addrs, material.as_ref(), fingerprint.as_deref());
    if let Some(root) = session.root() {
        println!("  可選檔案的資料夾: {}", root.display());
    }
    if auth.is_default {
        if all_loopback(&args.host) {
            println!("提示: 管理密碼仍是預設的 `{}`，可用 transcript-studio --start 互動模式設定", auth::DEFAULT_PASSWORD);
        } else {
            println!();
            println!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
            println!("!! 警告: 正在監聽非本機位址，但管理密碼仍是預設的 `{}`！", auth::DEFAULT_PASSWORD);
            println!("!! 區網上任何人都能用它登入。請用 transcript-studio --start（互動模式）設定新密碼。");
            println!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
            println!();
        }
    }

    let tls_config = match &material {
        Some(m) => Some(RustlsConfig::from_pem_file(&m.cert, &m.key).await?),
        None => None,
    };
    // 只在使用者直接執行時開：重啟、背景執行、輸出被導走、沒有圖形介面的 Linux 都不開
    let has_display = !cfg!(target_os = "linux")
        || std::env::var_os("DISPLAY").is_some()
        || std::env::var_os("WAYLAND_DISPLAY").is_some();
    if !args.no_open
        && restart.is_none()
        && has_display
        && std::io::stdout().is_terminal()
        && let Some(addr) = addrs.iter().find(|a| a.ip().is_loopback() || a.ip().is_unspecified())
    {
        let scheme = if use_tls { "https" } else { "http" };
        open_browser(&format!("{scheme}://localhost:{}", addr.port()));
    }
    // 每個監聽位址各開一個 task，任何一個結束就整個結束
    let mut servers = JoinSet::new();
    for listener in listeners {
        let svc = app.clone().into_make_service_with_connect_info::<SocketAddr>();
        let tls_config = tls_config.clone();
        servers.spawn(async move {
            match tls_config {
                Some(config) => {
                    axum_server::from_tcp_rustls(listener.into_std()?, config)?.serve(svc).await?;
                }
                None => axum::serve(listener, svc).await?,
            }
            anyhow::Ok(())
        });
    }
    tokio::select! {
        Some(r) = servers.join_next() => r??,
        _ = tokio::signal::ctrl_c() => println!("收到 Ctrl+C，結束"),
        _ = update::restart_requested() => {
            servers.shutdown().await;
            let open = session.opened().and_then(|o| serde_json::to_string(&o).ok());
            update::relaunch(port, open.as_deref().map(|v| (OPEN_ENV, v)));
        }
    }
    Ok(())
}

fn open_browser(url: &str) {
    let (program, first): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    // 開不了也沒關係，網址已經印出來
    let _ = std::process::Command::new(program)
        .args(first)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn run_trust(install: bool, sans: &[String]) -> anyhow::Result<()> {
    let m = tls::ensure(sans)?;
    let ca = m.ca.expect("自動產生一定有 CA");
    let fp = tls::fingerprint_file(&ca)?;
    println!("憑證目錄: {}", tls::tls_dir().display());
    println!("CA 憑證 : {}", ca.display());
    println!("SHA-256 : {fp}");
    println!("憑證涵蓋: {}", m.sans.join(", "));
    println!();
    if install {
        println!("{}", tls::install_ca_locally(&ca)?);
    } else {
        println!("這台機器要信任它：{NAME} trust --install（Windows / macOS）");
        println!("其他裝置：啟動 `{NAME} --host 0.0.0.0` 後開 https://<這台的IP>:<port>/trust，");
        println!("下載 ca.crt（第一次瀏覽器會警告，選擇繼續），再依下列方式匯入：");
        println!();
        println!("{}", tls::client_instructions("https://<這台的IP>:<port>", &fp));
    }
    Ok(())
}

async fn trust_page(req: ReqInfo, fp: String) -> impl IntoResponse {
    let host = req.host.unwrap_or_else(|| "<這台的IP>:<port>".into());
    let base = format!("https://{host}");
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let body = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\">\
         <title>信任 {NAME} 憑證</title>\
         <body style=\"font-family:sans-serif;max-width:52em;margin:2em auto;padding:0 1em;line-height:1.5\">\
         <h1>信任 {NAME} 憑證</h1>\
         <p>WebGPU、剪貼簿、相機等 API 只在 secure context（localhost 或 https）可用。\
         請先 <a href=\"/ca.crt\">下載 ca.crt</a>，匯入為「受信任的根憑證授權單位」，之後不會再出現警告；\
         IP 變動、伺服器憑證重簽都不必重新匯入（CA 重新產生時才要）。</p>\
         <p>SHA-256 指紋：<code style=\"word-break:break-all\">{}</code></p>\
         <pre style=\"white-space:pre-wrap;background:#8881;padding:1em;border-radius:6px\">{}</pre>",
        esc(&fp),
        esc(&tls::client_instructions(&base, &fp))
    );
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body)
}

/// 去掉重複；有 0.0.0.0 時其他 IPv4 已包含在內（同一個 port 也不能重複綁）。
fn normalize_hosts(hosts: &[IpAddr]) -> Vec<IpAddr> {
    let any_v4 = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    let has_any_v4 = hosts.contains(&any_v4);
    let mut out: Vec<IpAddr> = Vec::new();
    for &h in hosts {
        if !(out.contains(&h) || has_any_v4 && h.is_ipv4() && h != any_v4) {
            out.push(h);
        }
    }
    out
}

fn all_loopback(hosts: &[IpAddr]) -> bool {
    hosts.iter().all(IpAddr::is_loopback)
}

/// 所有位址用同一個 port；任何一個被佔用就整組換下一個。
async fn bind(hosts: &[IpAddr], port: u16) -> anyhow::Result<Vec<TcpListener>> {
    let last = port.saturating_add(PORT_SEARCH_RANGE);
    for p in port..=last {
        match bind_all(hosts, p).await {
            Ok(l) => return Ok(l),
            Err(e) if matches!(e.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(bind_all(hosts, 0).await?)
}

/// port 為 0 時由 OS 分配給第一個位址，其餘沿用。
async fn bind_all(hosts: &[IpAddr], mut port: u16) -> std::io::Result<Vec<TcpListener>> {
    let mut listeners = Vec::new();
    for &host in hosts {
        let l = TcpListener::bind(SocketAddr::new(host, port))
            .await
            .map_err(|e| std::io::Error::new(e.kind(), format!("無法監聽 {host}：{e}")))?;
        port = l.local_addr()?.port();
        listeners.push(l);
    }
    Ok(listeners)
}

/// 重新啟動時舊程序可能還沒完全放掉 port：同一個 port 重試最多 10 秒，不行才照一般規則往上找。
async fn bind_retry(hosts: &[IpAddr], port: u16) -> anyhow::Result<Vec<TcpListener>> {
    for _ in 0..50 {
        if let Ok(l) = bind_all(hosts, port).await {
            return Ok(l);
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    bind(hosts, port).await
}

fn print_urls(addrs: &[SocketAddr], tls: Option<&tls::Material>, fp: Option<&str>) {
    let port = addrs[0].port();
    let scheme = if tls.is_some() { "https" } else { "http" };
    // 有本機可連（loopback 或全部）就用 localhost，否則用第一個位址
    let local = addrs.iter().any(|a| a.ip().is_loopback() || a.ip().is_unspecified());
    let shown = if local { format!("{scheme}://localhost:{port}") } else { format!("{scheme}://{}", addrs[0]) };
    // start.sh 會從這一行取出網址做 health check，格式不要改
    println!("{NAME} v{} listening on {shown}", update::CURRENT);
    if addrs.iter().any(|a| a.ip().is_unspecified()) {
        for ip in tls::collect_sans(&[])
            .iter()
            .filter(|s| s.parse::<IpAddr>().is_ok_and(|i| i.is_ipv4() && !i.is_loopback()))
        {
            println!("  區網: {scheme}://{ip}:{port}");
        }
    } else {
        for a in addrs.iter().filter(|a| !a.ip().is_loopback()) {
            println!("  區網: {scheme}://{a}");
        }
    }
    if let Some(fp) = fp {
        println!("  CA 指紋 (SHA-256): {fp}");
        println!("  其他裝置第一次使用請先開 /trust 下載並信任 CA");
    }
    if addrs.iter().all(|a| a.ip().is_loopback()) && tls.is_none() {
        println!("  遠端使用: ssh -L {port}:localhost:{port} <這台主機>，再開 http://localhost:{port}");
    }
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if let Some(file) = Assets::get(path) {
        return serve_file(path, file);
    }
    // 未知的 API 回 JSON 404，不要回 index.html
    if path.starts_with("api/") || path == "api" {
        return err(StatusCode::NOT_FOUND, format!("沒有這個 API: /{path}")).into_response();
    }
    match Assets::get("index.html") {
        Some(file) => serve_file("index.html", file),
        None => (StatusCode::NOT_FOUND, "前端尚未 build：請在 web/ 執行 npm install && npm run build").into_response(),
    }
}

fn serve_file(path: &str, file: EmbeddedFile) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    // Vite 產出的 assets/ 檔名含 hash，可永久快取；index.html 每次重新驗證
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    (
        [(header::CONTENT_TYPE, mime.as_ref().to_owned()), (header::CACHE_CONTROL, cache.to_owned())],
        file.data,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_deduplicated_and_any_covers_ipv4() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let n = |v: &[&str]| normalize_hosts(&v.iter().map(|s| ip(s)).collect::<Vec<_>>());
        assert_eq!(n(&["127.0.0.1", "10.0.0.2", "127.0.0.1"]), [ip("127.0.0.1"), ip("10.0.0.2")]);
        assert_eq!(n(&["127.0.0.1", "0.0.0.0", "10.0.0.2", "::1"]), [ip("0.0.0.0"), ip("::1")]);
    }
}
