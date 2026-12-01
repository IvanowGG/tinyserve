//! The HTTP server: routing, safe path resolution, HTML injection, listings and SSE.

use crate::listing::{self, SortKey};
use crate::reload::{self, EVENTS_PATH};
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Redirect, Response};
use colored::Colorize;
use std::convert::Infallible;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tower::ServiceExt;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeFile;
use tower_http::set_header::SetResponseHeaderLayer;

#[derive(Debug, Clone)]
pub struct Config {
    pub root: PathBuf,
    pub live_reload: bool,
    pub spa: bool,
    pub listing: bool,
    pub hidden: bool,
    pub gzip: bool,
    pub cors: bool,
    pub quiet: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub reload_tx: broadcast::Sender<String>,
}

/// Maps a URL path to a file under `root`, rejecting `..`, absolute parts and (unless allowed) hidden names.
pub fn resolve(root: &Path, url_path: &str, hidden: bool) -> Option<PathBuf> {
    let decoded = percent_encoding::percent_decode_str(url_path)
        .decode_utf8()
        .ok()?;
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut path = root.to_path_buf();
    for seg in decoded.split('/').filter(|s| !s.is_empty()) {
        let comp = Path::new(seg).components().next()?;
        match comp {
            Component::Normal(_) if Path::new(seg).components().count() == 1 => {}
            _ => return None,
        }
        // ':' would allow drive prefixes and NTFS alternate data streams on Windows.
        if seg == "." || seg == ".." || seg.contains(':') || (!hidden && seg.starts_with('.')) {
            return None;
        }
        path.push(seg);
    }
    // Symlinks must not lead outside the root.
    if let (Ok(real), Ok(real_root)) = (path.canonicalize(), root.canonicalize())
        && !real.starts_with(&real_root)
    {
        return None;
    }
    Some(path)
}

/// Name shown as the title of the root listing.
fn root_name(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string())
}

fn is_markdown(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

fn is_html(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

async fn html_file(path: &Path, live_reload: bool) -> Response {
    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let body = if live_reload {
                reload::inject(&text)
            } else {
                text.into_owned()
            };
            Html(body).into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn not_found(path: &str) -> Response {
    (StatusCode::NOT_FOUND, Html(listing::not_found(path))).into_response()
}

fn query_param<'a>(query: Option<&'a str>, key: &str) -> Option<&'a str> {
    query?
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}

async fn serve(State(state): State<AppState>, req: Request) -> Response {
    let cfg = &state.cfg;
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let url_path = req.uri().path().to_string();
    let Some(path) = resolve(&cfg.root, &url_path, cfg.hidden) else {
        return not_found(&url_path);
    };
    if path.is_dir() {
        if !url_path.ends_with('/') {
            let q = req
                .uri()
                .query()
                .map(|q| format!("?{q}"))
                .unwrap_or_default();
            return Redirect::permanent(&format!("{url_path}/{q}")).into_response();
        }
        let index = path.join("index.html");
        if index.is_file() {
            return html_file(&index, cfg.live_reload).await;
        }
        if !cfg.listing {
            return not_found(&url_path);
        }
        let query = req.uri().query();
        let sort = SortKey::parse(query_param(query, "sort"));
        let desc = query_param(query, "order") == Some("desc");
        return match listing::read_entries(&path, cfg.hidden) {
            Ok(mut entries) => {
                listing::sort_entries(&mut entries, sort, desc);
                let page = listing::render(
                    &url_path,
                    &root_name(&cfg.root),
                    &entries,
                    sort,
                    desc,
                    cfg.live_reload,
                );
                let page = if cfg.live_reload {
                    reload::inject(&page)
                } else {
                    page
                };
                Html(page).into_response()
            }
            Err(_) => StatusCode::FORBIDDEN.into_response(),
        };
    }
    if path.is_file() {
        if is_html(&path) {
            return html_file(&path, cfg.live_reload).await;
        }
        // Markdown opened in a browser is rendered; `?raw` (or non-browser clients) get the file.
        let wants_html = req
            .headers()
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("text/html"));
        let raw =
            query_param(req.uri().query(), "raw").is_some() || req.uri().query() == Some("raw");
        if is_markdown(&path)
            && wants_html
            && !raw
            && let Ok(source) = tokio::fs::read_to_string(&path).await
        {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let page = listing::markdown_page(&url_path, &name, &source);
            let page = if cfg.live_reload {
                reload::inject(&page)
            } else {
                page
            };
            return Html(page).into_response();
        }
        return match ServeFile::new(&path).oneshot(req).await {
            Ok(res) => res.map(Body::new).into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    }
    // SPA fallback: unknown routes without a file extension get index.html.
    let last = url_path.rsplit('/').next().unwrap_or("");
    let index = cfg.root.join("index.html");
    if cfg.spa && !last.contains('.') && index.is_file() {
        return html_file(&index, cfg.live_reload).await;
    }
    not_found(&url_path)
}

async fn events(State(state): State<AppState>) -> Response {
    if !state.cfg.live_reload {
        return StatusCode::NOT_FOUND.into_response();
    }
    let stream = BroadcastStream::new(state.reload_tx.subscribe())
        .filter_map(|msg| msg.ok())
        .map(|msg| Ok::<Event, Infallible>(Event::default().data(msg)));
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn log_requests(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let start = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let res = next.run(req).await;
    if !state.cfg.quiet && path != EVENTS_PATH {
        let status = res.status();
        let code = status.as_u16().to_string();
        let code = match status.as_u16() {
            200..=299 => code.green(),
            300..=399 => code.cyan(),
            400..=499 => code.yellow(),
            _ => code.red(),
        };
        let elapsed = format!("{:.1}ms", start.elapsed().as_secs_f64() * 1000.0);
        println!(
            "  {} {} {} {path}  {}",
            chrono::Local::now().format("%H:%M:%S").to_string().dimmed(),
            code.bold(),
            format!("{method:<4}").dimmed(),
            elapsed.dimmed()
        );
    }
    res
}

pub fn router(state: AppState) -> Router {
    let cfg = state.cfg.clone();
    let mut app = Router::new()
        .route(EVENTS_PATH, axum::routing::get(events))
        .fallback(serve)
        .layer(middleware::from_fn_with_state(state.clone(), log_requests))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        ))
        .with_state(state);
    if cfg.gzip {
        app = app.layer(CompressionLayer::new());
    }
    if cfg.cors {
        app = app.layer(CorsLayer::permissive());
    }
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_safely() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a b")).unwrap();
        assert_eq!(
            resolve(root, "/a%20b/x.txt", false),
            Some(root.join("a b").join("x.txt"))
        );
        assert_eq!(resolve(root, "/", false), Some(root.to_path_buf()));
        assert_eq!(resolve(root, "/../etc/passwd", false), None);
        assert_eq!(resolve(root, "/%2e%2e/secret", false), None);
        assert_eq!(resolve(root, "/a/..%2f..%2fx", false), None);
        assert_eq!(resolve(root, "/.env", false), None);
        assert!(resolve(root, "/.well-known/x", true).is_some());
        assert_eq!(resolve(root, "/a%5cb", false), None);
        assert_eq!(resolve(root, "/C:/Windows", false), None);
    }

    #[test]
    fn query_params() {
        assert_eq!(
            query_param(Some("sort=size&order=desc"), "order"),
            Some("desc")
        );
        assert_eq!(query_param(None, "sort"), None);
    }
}
