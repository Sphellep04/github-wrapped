//! The web service: anyone signs in with GitHub and gets their own wrap.
//!
//! Privacy by design: the GitHub token is used for one fetch and then dropped.
//! Only the fetched activity data is cached (so repeat visits stay inside
//! GitHub's rate limits), and private repository names are always masked.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::model::RawData;
use crate::{demo, github, render, stats};

const LANDING: &str = include_str!("../web/landing.html");

pub struct Config {
    pub client_id: String,
    pub client_secret: String,
    pub base_url: String,
    pub port: u16,
    pub cache_dir: PathBuf,
    pub ttl: Duration,
    pub oauth_url: String,
}

impl Config {
    pub fn from_env() -> Config {
        let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let port = get("PORT").and_then(|p| p.parse().ok()).unwrap_or(8080);
        let hours: u64 = get("CACHE_TTL_HOURS").and_then(|p| p.parse().ok()).unwrap_or(6);
        Config {
            client_id: get("GITHUB_CLIENT_ID").unwrap_or_default(),
            client_secret: get("GITHUB_CLIENT_SECRET").unwrap_or_default(),
            base_url: get("BASE_URL").unwrap_or_else(|| format!("http://localhost:{port}")).trim_end_matches('/').to_string(),
            port,
            cache_dir: get("CACHE_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("cache")),
            ttl: Duration::from_secs(hours * 3600),
            oauth_url: get("GITHUB_OAUTH_URL").unwrap_or_else(|| "https://github.com".into()),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    offset: i64,
    private: bool,
    raw: RawData,
}

struct Entry {
    stored: Arc<Stored>,
    at: SystemTime,
}

struct App {
    cfg: Config,
    cache: Mutex<HashMap<String, Entry>>,
    states: Mutex<HashMap<String, Instant>>,
    gate: Semaphore,
}

type Shared = Arc<App>;

pub fn run(cfg: Config) -> Result<()> {
    std::fs::create_dir_all(&cfg.cache_dir).context("cannot create the cache folder")?;
    if cfg.client_id.is_empty() || cfg.client_secret.is_empty() {
        eprintln!("note: GITHUB_CLIENT_ID / GITHUB_CLIENT_SECRET are not set, so sign-in is switched off (the demo still works)");
    }
    let port = cfg.port;
    let app = Arc::new(App { cfg, cache: Mutex::default(), states: Mutex::default(), gate: Semaphore::new(4) });

    let router = Router::new()
        .route("/", get(landing))
        .route("/fonts/{name}", get(font))
        .route("/login", get(login))
        .route("/callback", get(callback))
        .route("/demo", get(|| async { Redirect::permanent("/demo/") }))
        .route("/demo/", get(demo_page))
        .route("/demo/fonts/{name}", get(font))
        .route("/demo/share.svg", get(demo_svg))
        .route("/demo/share.png", get(demo_png))
        .route("/u/{login}/{year}", get(|Path((l, y)): Path<(String, i32)>| async move { Redirect::permanent(&format!("/u/{l}/{y}/")) }))
        .route("/u/{login}/{year}/", get(wrap_page))
        .route("/u/{login}/{year}/fonts/{name}", get(|Path((_, _, n)): Path<(String, i32, String)>| font(Path(n))))
        .route("/u/{login}/{year}/share.svg", get(wrap_svg))
        .route("/u/{login}/{year}/share.png", get(wrap_png))
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(app);

    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.with_context(|| format!("cannot listen on port {port}"))?;
        println!("GitHub Wrapped is running on http://localhost:{port}");
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        Ok(())
    })
}

// ---------- helpers ----------

fn valid_login(l: &str) -> bool {
    !l.is_empty() && l.len() <= 39 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
}

fn random_token() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("the system has no random source");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn notice(status: StatusCode, title: &str, body: &str) -> Response {
    let page = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>{t}</title>\
<style>@font-face{{font-family:O;src:url(/fonts/overpass.woff2);font-weight:400 900}}\
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#f2f3ef;color:#101317;font:16px/1.5 O,system-ui,sans-serif;padding:24px}}\
main{{max-width:34rem}}h1{{font-size:clamp(40px,9vw,72px);line-height:.95;margin:0 0 16px;font-weight:900;letter-spacing:-.025em}}\
a{{color:#101317;font-weight:700}}a:hover{{color:#1d5bd8}}</style><main><h1>{t}</h1><p>{b}</p><p><a href=\"/\">Back to the start</a></p></main>",
        t = esc(title),
        b = esc(body)
    );
    (status, Html(page)).into_response()
}

fn cached_ok(bytes: Vec<u8>, content_type: &'static str) -> Response {
    let mut r = bytes.into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
    r
}

fn cache_file(app: &App, login: &str, year: i32) -> PathBuf {
    app.cfg.cache_dir.join(format!("{}-{year}.json", login.to_ascii_lowercase()))
}

/// Find a stored wrap in memory or on disk. Returns when it was fetched.
fn lookup(app: &App, login: &str, year: i32) -> Option<(Arc<Stored>, SystemTime)> {
    let key = format!("{}-{year}", login.to_ascii_lowercase());
    if let Some(e) = app.cache.lock().unwrap().get(&key) {
        return Some((e.stored.clone(), e.at));
    }
    let path = cache_file(app, login, year);
    let at = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let stored: Stored = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    let stored = Arc::new(stored);
    app.cache.lock().unwrap().insert(key, Entry { stored: stored.clone(), at });
    Some((stored, at))
}

fn save(app: &App, login: &str, year: i32, stored: Stored) -> Result<()> {
    let text = serde_json::to_string(&stored)?;
    let path = cache_file(app, login, year);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    let key = format!("{}-{year}", login.to_ascii_lowercase());
    app.cache.lock().unwrap().insert(key, Entry { stored: Arc::new(stored), at: SystemTime::now() });
    Ok(())
}

fn wrap_of(s: &Stored) -> stats::Wrap {
    stats::compute(&s.raw, &stats::Options { utc_offset_hours: s.offset, show_private: false, today: Utc::now().date_naive() })
}

fn meta_tags(app: &App, w: &stats::Wrap, path: &str) -> String {
    let title = format!("@{}'s GitHub Wrapped {}", w.login, w.year);
    let desc = format!("{} contributions in {}. Make yours.", w.total_contributions, w.year);
    let img = format!("{}{path}share.png", app.cfg.base_url);
    format!(
        "<meta property=\"og:title\" content=\"{t}\"><meta property=\"og:description\" content=\"{d}\"><meta property=\"og:type\" content=\"website\">\
<meta property=\"og:image\" content=\"{i}\"><meta property=\"og:url\" content=\"{u}{p}\"><meta name=\"twitter:card\" content=\"summary_large_image\">\
<meta name=\"twitter:title\" content=\"{t}\"><meta name=\"twitter:image\" content=\"{i}\"><meta name=\"description\" content=\"{d}\">",
        t = esc(&title),
        d = esc(&desc),
        i = esc(&img),
        u = esc(&app.cfg.base_url),
        p = esc(path)
    )
}

// ---------- handlers ----------

async fn landing(State(app): State<Shared>) -> Html<String> {
    let enabled = !app.cfg.client_id.is_empty();
    Html(LANDING.replace("__SIGNIN__", if enabled { "1" } else { "0" }))
}

async fn font(Path(name): Path<String>) -> Response {
    match render::font_bytes(&name) {
        Some(b) => {
            let mut r = b.to_vec().into_response();
            r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("font/woff2"));
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
            r
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct LoginQ {
    private: Option<String>,
}

async fn login(State(app): State<Shared>, Query(q): Query<LoginQ>) -> Response {
    if app.cfg.client_id.is_empty() {
        return notice(StatusCode::SERVICE_UNAVAILABLE, "Sign-in is off", "This copy of the service has no GitHub app configured. The demo still works.");
    }
    let private = q.private.is_some();
    let state = format!("{}{}", if private { "p" } else { "u" }, random_token());
    {
        let mut s = app.states.lock().unwrap();
        s.retain(|_, t| t.elapsed() < Duration::from_secs(600));
        s.insert(state.clone(), Instant::now());
    }
    let url = format!(
        "{}/login/oauth/authorize?client_id={}&redirect_uri={}&scope={}&state={}&allow_signup=false",
        app.cfg.oauth_url.trim_end_matches('/'),
        app.cfg.client_id,
        urlenc(&format!("{}/callback", app.cfg.base_url)),
        if private { "read:user%20repo" } else { "read:user" },
        state
    );
    let secure = if app.cfg.base_url.starts_with("https") { "; Secure" } else { "" };
    let mut r = Redirect::to(&url).into_response();
    r.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!("gw_state={state}; HttpOnly; SameSite=Lax; Path=/; Max-Age=600{secure}")).unwrap(),
    );
    r
}

fn urlenc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Deserialize)]
struct CallbackQ {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn callback(State(app): State<Shared>, headers: HeaderMap, Query(q): Query<CallbackQ>) -> Response {
    if q.error.is_some() {
        return notice(StatusCode::OK, "Sign-in cancelled", "You did not approve the sign-in, so nothing was fetched. You can try again whenever you like.");
    }
    let (Some(code), Some(state)) = (q.code, q.state) else {
        return notice(StatusCode::BAD_REQUEST, "Something is missing", "GitHub did not send back the details this page needs. Start again from the home page.");
    };
    let from_cookie = cookie(&headers, "gw_state");
    let known = app.states.lock().unwrap().remove(&state).is_some();
    if !known || from_cookie.as_deref() != Some(state.as_str()) {
        return notice(StatusCode::BAD_REQUEST, "That sign-in expired", "The sign-in could not be matched to this browser, or took too long. Start again from the home page.");
    }
    let private = state.starts_with('p');
    let offset = cookie(&headers, "gw_tz").and_then(|v| v.parse::<i64>().ok()).filter(|o| (-14..=14).contains(o)).unwrap_or(0);
    let year = Utc::now().year();

    let Ok(permit) = app.gate.acquire().await else {
        return notice(StatusCode::SERVICE_UNAVAILABLE, "Shutting down", "The service is stopping. Try again in a moment.");
    };
    let app2 = app.clone();
    let result = tokio::task::spawn_blocking(move || -> Result<String> {
        let token = github::exchange_code(
            &app2.cfg.oauth_url,
            &app2.cfg.client_id,
            &app2.cfg.client_secret,
            &code,
            &format!("{}/callback", app2.cfg.base_url),
        )?;
        let login = github::viewer_login(&token)?;
        // Reuse a recent copy so repeat sign-ins cost no API calls.
        if let Some((s, at)) = lookup(&app2, &login, year) {
            let fresh = at.elapsed().map(|e| e < app2.cfg.ttl).unwrap_or(false);
            if fresh && (s.private || !private) {
                return Ok(login);
            }
        }
        let raw = github::fetch(&login, year, &token, true)?;
        save(&app2, &login, year, Stored { offset, private, raw })?;
        Ok(login)
    })
    .await;
    drop(permit);

    let clear = HeaderValue::from_static("gw_state=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0");
    match result {
        Ok(Ok(login)) => {
            let mut r = Redirect::to(&format!("/u/{login}/{year}/")).into_response();
            r.headers_mut().insert(header::SET_COOKIE, clear);
            r
        }
        Ok(Err(e)) => {
            eprintln!("sign-in failed: {e:#}");
            notice(StatusCode::BAD_GATEWAY, "Could not build your wrap", &format!("{e}. Nothing was saved. Try again in a minute."))
        }
        Err(_) => notice(StatusCode::INTERNAL_SERVER_ERROR, "Something broke", "The wrap could not be built. Try again in a minute."),
    }
}

fn find(app: &App, login: &str, year: i32) -> Result<Arc<Stored>, Response> {
    if !valid_login(login) {
        return Err(notice(StatusCode::NOT_FOUND, "No such wrap", "That does not look like a GitHub username."));
    }
    lookup(app, login, year).map(|(s, _)| s).ok_or_else(|| {
        notice(StatusCode::NOT_FOUND, "No wrap here yet", "Nobody has signed in as that user for this year. Wraps are only built for people who sign in themselves.")
    })
}

async fn wrap_page(State(app): State<Shared>, Path((login, year)): Path<(String, i32)>) -> Response {
    let s = match find(&app, &login, year) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let w = wrap_of(&s);
    let meta = meta_tags(&app, &w, &format!("/u/{}/{year}/", w.login));
    match render::render_html(&w, &meta) {
        Ok(h) => Html(h).into_response(),
        Err(e) => notice(StatusCode::INTERNAL_SERVER_ERROR, "Something broke", &e.to_string()),
    }
}

async fn wrap_svg(State(app): State<Shared>, Path((login, year)): Path<(String, i32)>) -> Response {
    match find(&app, &login, year) {
        Ok(s) => cached_ok(render::share_card(&wrap_of(&s)).into_bytes(), "image/svg+xml"),
        Err(r) => r,
    }
}

async fn wrap_png(State(app): State<Shared>, Path((login, year)): Path<(String, i32)>) -> Response {
    match find(&app, &login, year) {
        Ok(s) => png_of(&app, wrap_of(&s)).await,
        Err(r) => r,
    }
}

async fn png_of(app: &Shared, w: stats::Wrap) -> Response {
    let Ok(_permit) = app.gate.acquire().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match tokio::task::spawn_blocking(move || crate::png::svg_to_png(&render::share_card(&w))).await {
        Ok(Ok(bytes)) => cached_ok(bytes, "image/png"),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn demo_wrap() -> stats::Wrap {
    let raw = demo::demo("octocat-demo", Utc::now().year());
    stats::compute(&raw, &stats::Options { utc_offset_hours: 2, show_private: false, today: Utc::now().date_naive() })
}

async fn demo_page() -> Response {
    match render::render_html(&demo_wrap(), "") {
        Ok(h) => Html(h).into_response(),
        Err(e) => notice(StatusCode::INTERNAL_SERVER_ERROR, "Something broke", &e.to_string()),
    }
}

async fn demo_svg() -> Response {
    cached_ok(render::share_card(&demo_wrap()).into_bytes(), "image/svg+xml")
}

async fn demo_png(State(app): State<Shared>) -> Response {
    png_of(&app, demo_wrap()).await
}
