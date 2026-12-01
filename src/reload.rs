//! Live reload: watching the folder and the script injected into HTML pages.

use notify::{EventKind, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use tokio::sync::broadcast;

pub const EVENTS_PATH: &str = "/__tinyserve/events";

/// Reloads the page on `reload`, re-fetches stylesheets on `css`, and reconnects after restarts.
pub const CLIENT_SCRIPT: &str = r#"<script>/* tinyserve live reload */(()=>{let es;const connect=()=>{es=new EventSource('/__tinyserve/events');es.onmessage=e=>{if(e.data==='css'){document.querySelectorAll('link[rel="stylesheet"]').forEach(l=>{const u=new URL(l.href);u.searchParams.set('tinyserve',Date.now());l.href=u.href})}else{location.reload()}};es.onerror=()=>{es.close();setTimeout(connect,1000)}};connect()})();</script>"#;

/// Inserts the live-reload script before the last `</body>` (or at the end).
pub fn inject(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    match lower.rfind("</body>") {
        Some(pos) => format!("{}{}{}", &html[..pos], CLIENT_SCRIPT, &html[pos..]),
        None => format!("{html}{CLIENT_SCRIPT}"),
    }
}

/// Changes in hidden folders (.git), dependency/build folders and editor temp files are ignored.
pub fn is_relevant(path: &Path, root: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let ignored_dir = rel.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        s.starts_with('.') || s == "node_modules" || s == "target"
    });
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = name.ends_with('~')
        || name.ends_with(".swp")
        || name.ends_with(".tmp")
        || name.starts_with(".#");
    !ignored_dir && !temp
}

/// `css` when every changed file is a stylesheet, otherwise `reload`.
pub fn message_for(paths: &[PathBuf]) -> &'static str {
    let all_css = !paths.is_empty()
        && paths
            .iter()
            .all(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("css")));
    if all_css { "css" } else { "reload" }
}

/// Starts a watcher thread that sends debounced messages to `tx`. The returned watcher must be kept alive.
pub fn spawn_watcher(
    root: PathBuf,
    tx: broadcast::Sender<String>,
    debounce: Duration,
) -> notify::Result<notify::RecommendedWatcher> {
    let (raw_tx, raw_rx) = mpsc::channel::<PathBuf>();
    let filter_root = root.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res
            && matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            )
        {
            for p in event.paths {
                // Folder events (macOS FSEvents also reports the watched root itself) carry no
                // page content; the file events inside them trigger the reload.
                if p.is_dir() {
                    continue;
                }
                if is_relevant(&p, &filter_root) {
                    let _ = raw_tx.send(p);
                }
            }
        }
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;
    std::thread::spawn(move || {
        while let Ok(first) = raw_rx.recv() {
            let mut batch = vec![first];
            // Editors often write several times; wait until things settle.
            while let Ok(p) = raw_rx.recv_timeout(debounce) {
                batch.push(p);
            }
            let _ = tx.send(message_for(&batch).to_string());
        }
    });
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_before_body() {
        let html = "<html><body><h1>x</h1></BODY></html>";
        let out = inject(html);
        assert!(out.contains("<h1>x</h1><script>"));
        assert!(out.ends_with("</BODY></html>"));
        assert!(inject("<p>fragment</p>").ends_with("</script>"));
    }

    #[test]
    fn relevance_and_messages() {
        let root = Path::new("/site");
        assert!(is_relevant(Path::new("/site/css/app.css"), root));
        assert!(!is_relevant(Path::new("/site/.git/index"), root));
        assert!(!is_relevant(Path::new("/site/node_modules/x.js"), root));
        assert!(!is_relevant(Path::new("/site/index.html~"), root));
        assert_eq!(
            message_for(&[PathBuf::from("a.css"), PathBuf::from("b.CSS")]),
            "css"
        );
        assert_eq!(
            message_for(&[PathBuf::from("a.css"), PathBuf::from("i.html")]),
            "reload"
        );
    }

    #[test]
    fn watcher_reports_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let _w = spawn_watcher(root.clone(), tx, Duration::from_millis(100)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(root.join("style.css"), "body{}").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            match rx.try_recv() {
                Ok(msg) => {
                    assert_eq!(msg, "css");
                    break;
                }
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                Err(e) => panic!("no reload event: {e:?}"),
            }
        }
    }
}
