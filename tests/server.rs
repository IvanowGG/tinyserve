//! In-process tests of the router with `tower::ServiceExt::oneshot`.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use std::fs;
use std::sync::Arc;
use tinyserve::server::{AppState, Config, router};
use tower::ServiceExt;

fn site() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("docs/sub dir")).unwrap();
    fs::create_dir_all(root.join("app")).unwrap();
    fs::write(
        root.join("index.html"),
        "<html><body><h1>Home</h1></body></html>",
    )
    .unwrap();
    fs::write(root.join("style.css"), "body { color: red }\n".repeat(200)).unwrap();
    fs::write(root.join("docs/guide.md"), "# Guide").unwrap();
    fs::write(root.join("docs/sub dir/data.json"), "{\"ok\":true}").unwrap();
    fs::write(root.join(".env"), "SECRET=1").unwrap();
    fs::write(root.join("app/index.html"), "<html><body>App</body></html>").unwrap();
    dir
}

fn app(root: &std::path::Path, spa: bool, live_reload: bool) -> axum::Router {
    let (tx, _) = tokio::sync::broadcast::channel(4);
    router(AppState {
        cfg: Arc::new(Config {
            root: root.to_path_buf(),
            live_reload,
            spa,
            listing: true,
            hidden: false,
            gzip: true,
            cors: false,
            quiet: true,
        }),
        reload_tx: tx,
    })
}

async fn get(app: axum::Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    let res = app
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn index_html_gets_live_reload_script() {
    let dir = site();
    let (status, headers, body) = get(app(dir.path(), false, true), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<h1>Home</h1><script>/* tinyserve live reload */"));
    assert!(body.ends_with("</body></html>"));
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
    let (_, _, body) = get(app(dir.path(), false, false), "/").await;
    assert!(!body.contains("tinyserve live reload"));
}

#[tokio::test]
async fn directory_listing_and_redirect() {
    let dir = site();
    let (status, headers, _) = get(app(dir.path(), false, true), "/docs").await;
    assert_eq!(status, StatusCode::PERMANENT_REDIRECT);
    assert_eq!(headers[header::LOCATION], "/docs/");
    let (status, _, body) = get(app(dir.path(), false, true), "/docs/?sort=size&order=desc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("guide.md"));
    assert!(body.contains(r#"href="sub%20dir/""#));
    assert!(body.contains("Size ↓"));
    let (_, _, body) = get(app(dir.path(), false, true), "/docs/sub%20dir/").await;
    assert!(body.contains("data.json"));
}

#[tokio::test]
async fn static_files_have_types_and_ranges() {
    let dir = site();
    let (status, headers, body) =
        get(app(dir.path(), false, true), "/docs/sub%20dir/data.json").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    assert_eq!(body, "{\"ok\":true}");

    let res = app(dir.path(), false, true)
        .oneshot(
            Request::get("/docs/guide.md")
                .header(header::RANGE, "bytes=2-6")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"Guide");
}

#[tokio::test]
async fn gzip_when_accepted() {
    let dir = site();
    let res = app(dir.path(), false, true)
        .oneshot(
            Request::get("/style.css")
                .header(header::ACCEPT_ENCODING, "gzip")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.headers()[header::CONTENT_ENCODING], "gzip");
    let compressed = res.into_body().collect().await.unwrap().to_bytes();
    assert!(compressed.len() < 4000);
}

#[tokio::test]
async fn hidden_traversal_and_missing_files_are_404() {
    let dir = site();
    for uri in [
        "/.env",
        "/../Cargo.toml",
        "/%2e%2e/x",
        "/nope.txt",
        "/docs/missing/",
    ] {
        let (status, _, body) = get(app(dir.path(), false, true), uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert!(body.contains("404"));
    }
}

#[tokio::test]
async fn spa_fallback_only_for_routes() {
    let dir = site();
    let (status, _, body) = get(app(dir.path(), true, false), "/users/42/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<h1>Home</h1>"));
    let (status, _, _) = get(app(dir.path(), true, false), "/missing.png").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = get(app(dir.path(), false, false), "/users/42").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A folder with its own index.html wins over the listing.
    let (_, _, body) = get(app(dir.path(), true, false), "/app/").await;
    assert!(body.contains("App"));
}

#[tokio::test]
async fn only_get_and_head() {
    let dir = site();
    let res = app(dir.path(), false, true)
        .oneshot(Request::post("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    let res = app(dir.path(), false, true)
        .oneshot(Request::head("/docs/guide.md").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn markdown_is_rendered_for_browsers_only() {
    let dir = site();
    let req = |uri: &str, accept: &str| {
        Request::get(uri)
            .header(header::ACCEPT, accept)
            .body(Body::empty())
            .unwrap()
    };
    let res = app(dir.path(), false, true)
        .oneshot(req("/docs/guide.md", "text/html,application/xhtml+xml"))
        .await
        .unwrap();
    let body =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(body.contains("<h1>Guide</h1>"), "{body}");
    assert!(body.contains("tinyserve live reload"));

    let res = app(dir.path(), false, true)
        .oneshot(req("/docs/guide.md?raw", "text/html"))
        .await
        .unwrap();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"# Guide");

    let (_, _, body) = get(app(dir.path(), false, true), "/docs/guide.md").await;
    assert_eq!(body, "# Guide");
}
