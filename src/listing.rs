//! The directory listing page.

use chrono::{DateTime, Local};
use std::cmp::Ordering;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
}

impl SortKey {
    pub fn parse(s: Option<&str>) -> Self {
        match s {
            Some("size") => SortKey::Size,
            Some("modified") => SortKey::Modified,
            _ => SortKey::Name,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Size => "size",
            SortKey::Modified => "modified",
        }
    }
}

/// Reads a directory (hidden entries only with `hidden`).
pub fn read_entries(dir: &Path, hidden: bool) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        let Ok(meta) = fs::metadata(e.path()) else {
            continue;
        };
        entries.push(Entry {
            name,
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta.modified().ok(),
        });
    }
    Ok(entries)
}

/// Folders first, then by the chosen key.
pub fn sort_entries(entries: &mut [Entry], key: SortKey, desc: bool) {
    entries.sort_by(|a, b| {
        let dirs = b.is_dir.cmp(&a.is_dir);
        let ord = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Modified => a.modified.cmp(&b.modified),
        };
        let ord = if desc { ord.reverse() } else { ord };
        dirs.then(ord).then_with(|| a.name.cmp(&b.name))
    });
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    format!("{v:.1} {}", UNITS[u])
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Percent-encodes one path segment for use in a link.
pub fn encode_segment(s: &str) -> String {
    use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
    const SEGMENT: &AsciiSet = &CONTROLS
        .add(b' ')
        .add(b'"')
        .add(b'#')
        .add(b'%')
        .add(b'<')
        .add(b'>')
        .add(b'?')
        .add(b'`')
        .add(b'{')
        .add(b'}')
        .add(b'/')
        .add(b'\\');
    utf8_percent_encode(s, SEGMENT).to_string()
}

fn kind(e: &Entry) -> &'static str {
    if e.is_dir {
        return "folder";
    }
    let ext = e
        .name
        .rsplit_once('.')
        .map(|(_, x)| x.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "avif" | "bmp" => "image",
        "html" | "htm" | "css" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "json" | "rs" | "py"
        | "go" | "c" | "h" | "cpp" | "java" | "sh" | "toml" | "yaml" | "yml" | "xml" | "wasm" => {
            "code"
        }
        "zip" | "gz" | "tgz" | "tar" | "7z" | "rar" | "xz" | "bz2" => "archive",
        "mp3" | "wav" | "ogg" | "flac" | "mp4" | "webm" | "mov" | "mkv" => "media",
        "md" | "txt" | "pdf" | "doc" | "docx" | "csv" | "log" => "doc",
        _ => "file",
    }
}

fn icon(kind: &str) -> &'static str {
    match kind {
        "folder" => {
            r#"<svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>"#
        }
        "image" => {
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="m21 17-5-5-8 8"/></svg>"#
        }
        "code" => r#"<svg viewBox="0 0 24 24"><path d="m9 8-4 4 4 4M15 8l4 4-4 4"/></svg>"#,
        "archive" => {
            r#"<svg viewBox="0 0 24 24"><rect x="4" y="3" width="16" height="18" rx="2"/><path d="M12 3v2m0 2v2m0 2v2m-1 2h2v3h-2z"/></svg>"#
        }
        "media" => {
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="m10 9 5 3-5 3z"/></svg>"#
        }
        "doc" => {
            r#"<svg viewBox="0 0 24 24"><path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4M9 12h6M9 16h6"/></svg>"#
        }
        _ => r#"<svg viewBox="0 0 24 24"><path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/></svg>"#,
    }
}

const STYLE: &str = r#"
:root{--bg:#f7f7fb;--card:#ffffff;--text:#17171c;--muted:#6b6b7b;--line:#e8e8ef;--accent:#5b5bd6;--accent-soft:#ececfb;--hover:#f3f3fa;
--folder:#e2a336;--image:#3aa877;--code:#5b5bd6;--archive:#b2723c;--media:#d6456b;--doc:#3b82c4;--file:#8a8a99}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){--bg:#0f0f14;--card:#17171f;--text:#ececf3;--muted:#8d8da0;--line:#262633;--accent:#8b8bf5;--accent-soft:#23233a;--hover:#1d1d28}}
:root[data-theme=dark]{--bg:#0f0f14;--card:#17171f;--text:#ececf3;--muted:#8d8da0;--line:#262633;--accent:#8b8bf5;--accent-soft:#23233a;--hover:#1d1d28}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);font:15px/1.5 Inter,"Segoe UI",system-ui,-apple-system,sans-serif;transition:background .2s,color .2s}
main{max-width:980px;margin:0 auto;padding:40px 20px 60px}
header{display:flex;gap:16px;align-items:center;justify-content:space-between;flex-wrap:wrap;margin-bottom:18px}
h1{font-size:24px;margin:0 0 4px;letter-spacing:-.02em}
.crumbs{font-size:14px;color:var(--muted)}.crumbs a{color:var(--accent);text-decoration:none}.crumbs a:hover{text-decoration:underline}
.tools{display:flex;gap:8px}
input{background:var(--card);color:var(--text);border:1px solid var(--line);border-radius:10px;padding:9px 12px;font:inherit;width:220px;outline:none;transition:border-color .15s,box-shadow .15s}
input:focus{border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-soft)}
button{background:var(--card);color:var(--text);border:1px solid var(--line);border-radius:10px;padding:0 12px;cursor:pointer;font:inherit}
button:hover{background:var(--hover)}
.card{background:var(--card);border:1px solid var(--line);border-radius:14px;overflow:hidden;box-shadow:0 1px 2px rgba(0,0,0,.04),0 8px 24px rgba(0,0,0,.04)}
table{width:100%;border-collapse:collapse}
th{font-size:12px;text-transform:uppercase;letter-spacing:.06em;color:var(--muted);font-weight:600;text-align:left;padding:12px 16px;border-bottom:1px solid var(--line)}
th a{color:inherit;text-decoration:none}th a:hover{color:var(--text)}th.num,td.num{text-align:right;white-space:nowrap}
td{padding:10px 16px;border-bottom:1px solid var(--line)}tr:last-child td{border-bottom:0}
tbody tr{transition:background .12s}tbody tr:hover{background:var(--hover)}
td.name a{display:flex;gap:12px;align-items:center;color:var(--text);text-decoration:none;font-weight:500}
td.name a:hover span{color:var(--accent)}
svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
.folder svg{fill:var(--folder);stroke:var(--folder)}.image{color:var(--image)}.code{color:var(--code)}.archive{color:var(--archive)}.media{color:var(--media)}.doc{color:var(--doc)}.file{color:var(--file)}
td.muted{color:var(--muted);font-variant-numeric:tabular-nums}
.empty{padding:40px;text-align:center;color:var(--muted)}
footer{margin-top:16px;font-size:13px;color:var(--muted);display:flex;justify-content:space-between;flex-wrap:wrap;gap:8px}
.dot{display:inline-block;width:8px;height:8px;border-radius:50%;background:#3aa877;margin-right:6px;box-shadow:0 0 0 3px rgba(58,168,119,.2)}
@media (max-width:640px){main{padding:24px 14px}input{width:100%}.tools{width:100%}th.hide,td.hide{display:none}}
"#;

const SCRIPT: &str = r#"
const q=document.getElementById('q'),rows=[...document.querySelectorAll('tbody tr[data-name]')];
q&&q.addEventListener('input',()=>{const v=q.value.toLowerCase();let n=0;rows.forEach(r=>{const m=r.dataset.name.includes(v);r.hidden=!m;n+=m});document.getElementById('count').textContent=v?n+' of '+rows.length+' shown':rows.length+' items'});
document.addEventListener('keydown',e=>{if(e.key==='/'&&document.activeElement!==q){e.preventDefault();q.focus()}});
const t=document.getElementById('theme');const root=document.documentElement;
try{const s=localStorage.getItem('tinyserve-theme');if(s)root.dataset.theme=s}catch(e){}
t.addEventListener('click',()=>{const dark=root.dataset.theme?root.dataset.theme==='dark':matchMedia('(prefers-color-scheme: dark)').matches;root.dataset.theme=dark?'light':'dark';try{localStorage.setItem('tinyserve-theme',root.dataset.theme)}catch(e){}});
"#;

fn format_time(t: Option<SystemTime>) -> String {
    t.map(|t| {
        DateTime::<Local>::from(t)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    })
    .unwrap_or_default()
}

/// Renders the listing for `url_path` (always ending with `/`).
pub fn render(
    url_path: &str,
    root_name: &str,
    entries: &[Entry],
    sort: SortKey,
    desc: bool,
    live_reload: bool,
) -> String {
    let mut crumbs = String::from(r#"<a href="/">~</a>"#);
    let mut href = String::from("/");
    let segments: Vec<&str> = url_path.split('/').filter(|s| !s.is_empty()).collect();
    for seg in &segments {
        let decoded = percent_encoding::percent_decode_str(seg).decode_utf8_lossy();
        href.push_str(seg);
        href.push('/');
        crumbs.push_str(&format!(
            r#" / <a href="{}">{}</a>"#,
            escape(&href),
            escape(&decoded)
        ));
    }
    let title = segments
        .last()
        .map(|s| {
            percent_encoding::percent_decode_str(s)
                .decode_utf8_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| root_name.to_string());

    let header_link = |key: SortKey, label: &str, class: &str| {
        let next_desc = key == sort && !desc;
        let arrow = if key == sort {
            if desc { " ↓" } else { " ↑" }
        } else {
            ""
        };
        format!(
            r#"<th class="{class}"><a href="?sort={}{}">{label}{arrow}</a></th>"#,
            key.as_str(),
            if next_desc { "&amp;order=desc" } else { "" }
        )
    };

    let mut rows = String::new();
    if !segments.is_empty() {
        rows.push_str(&format!(
            r#"<tr><td class="name"><a href="../"><span class="folder">{}</span><span>..</span></a></td><td class="num muted"></td><td class="num muted hide"></td></tr>"#,
            icon("folder")
        ));
    }
    for e in entries {
        let k = kind(e);
        let link = format!(
            "{}{}",
            encode_segment(&e.name),
            if e.is_dir { "/" } else { "" }
        );
        rows.push_str(&format!(
            r#"<tr data-name="{}"><td class="name"><a href="{}"><span class="{k}">{}</span><span>{}{}</span></a></td><td class="num muted">{}</td><td class="num muted hide">{}</td></tr>"#,
            escape(&e.name.to_lowercase()),
            escape(&link),
            icon(k),
            escape(&e.name),
            if e.is_dir { "/" } else { "" },
            if e.is_dir { "—".to_string() } else { human_size(e.size) },
            format_time(e.modified)
        ));
    }
    if entries.is_empty() {
        rows.push_str(r#"<tr><td colspan="3" class="empty">This folder is empty.</td></tr>"#);
    }
    let dirs = entries.iter().filter(|e| e.is_dir).count();
    let files = entries.len() - dirs;
    let total: u64 = entries.iter().map(|e| e.size).sum();
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title_e} · tinyserve</title><style>{STYLE}</style></head><body><main>
<header><div><h1>{title_e}</h1><div class="crumbs">{crumbs}</div></div>
<div class="tools"><input id="q" type="search" placeholder="Filter files  ( / )" aria-label="Filter files" autocomplete="off"><button id="theme" title="Toggle theme" aria-label="Toggle theme">◐</button></div></header>
<div class="card"><table><thead><tr>{h_name}{h_size}{h_mod}</tr></thead><tbody>{rows}</tbody></table></div>
<footer><span><b id="count">{count} items</b> · {dirs} folders · {files} files · {total}</span><span>{reload}tinyserve {version}</span></footer>
</main><script>{SCRIPT}</script></body></html>"#,
        title_e = escape(&title),
        h_name = header_link(SortKey::Name, "Name", ""),
        h_size = header_link(SortKey::Size, "Size", "num"),
        h_mod = header_link(SortKey::Modified, "Modified", "num hide"),
        count = entries.len(),
        total = human_size(total),
        reload = if live_reload {
            r#"<span class="dot"></span>live reload · "#
        } else {
            ""
        },
        version = env!("CARGO_PKG_VERSION"),
    )
}

const MARKDOWN_STYLE: &str = r#"
.md{padding:28px 36px;line-height:1.7}.md h1,.md h2,.md h3{line-height:1.25;letter-spacing:-.01em}.md h1{margin-top:0}
.md a{color:var(--accent)}.md code{font:13px/1.5 ui-monospace,Consolas,monospace;background:var(--hover);padding:2px 5px;border-radius:6px}
.md pre{background:var(--hover);padding:14px 16px;border-radius:10px;overflow:auto}.md pre code{padding:0;background:none}
.md blockquote{margin:0;padding:2px 16px;border-left:3px solid var(--line);color:var(--muted)}
.md table{border-collapse:collapse}.md td,.md th{border:1px solid var(--line);padding:6px 10px;text-transform:none;letter-spacing:0;font-size:14px}
.md img{max-width:100%}.md pre{line-height:1.5}.md tr:last-child td{border-bottom:1px solid var(--line)}
.md li:has(>input[type=checkbox]){list-style:none;margin-left:-1.2em}
.md input[type=checkbox]{width:auto;padding:0;margin:0 8px 0 0;box-shadow:none;vertical-align:middle;accent-color:var(--accent)}.raw{font-size:13px;color:var(--muted);text-decoration:none}.raw:hover{color:var(--accent)}
@media (max-width:640px){.md{padding:20px 18px}}
"#;

/// Renders a markdown file as a styled page with a link to the raw source.
pub fn markdown_page(url_path: &str, file_name: &str, source: &str) -> String {
    use pulldown_cmark::{Options, Parser, html};
    let mut body = String::new();
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    html::push_html(&mut body, Parser::new_ext(source, opts));
    let dir = url_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{name} · tinyserve</title><style>{STYLE}{MARKDOWN_STYLE}</style></head><body><main>
<header><div class="crumbs"><a href="{dir}/">← {dir_label}</a></div><a class="raw" href="?raw">view source</a></header>
<article class="card md">{body}</article></main></body></html>"#,
        name = escape(file_name),
        dir = escape(dir),
        dir_label = if dir.is_empty() {
            "/".to_string()
        } else {
            escape(&percent_encoding::percent_decode_str(dir).decode_utf8_lossy())
        },
    )
}

/// A friendly 404 page.
pub fn not_found(path: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Not found · tinyserve</title><style>{STYLE}</style></head>
<body><main><div class="card"><div class="empty"><h1>404</h1><p>Nothing at <code>{}</code>.</p><p><a href="/">Back to the root</a></p></div></div></main></body></html>"#,
        escape(path)
    )
}

pub fn cmp_names(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, dir: bool, size: u64) -> Entry {
        Entry {
            name: name.into(),
            is_dir: dir,
            size,
            modified: None,
        }
    }

    #[test]
    fn sorts_folders_first() {
        let mut v = vec![
            e("b.txt", false, 10),
            e("Zeta", true, 0),
            e("a.png", false, 99),
            e("alpha", true, 0),
        ];
        sort_entries(&mut v, SortKey::Name, false);
        let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Zeta", "a.png", "b.txt"]);
        sort_entries(&mut v, SortKey::Size, true);
        assert_eq!(v[2].name, "a.png");
    }

    #[test]
    fn renders_escaped_links_and_breadcrumbs() {
        let html = render(
            "/docs/my%20files/",
            "site",
            &[e("<x> & y.html", false, 2048), e("sub dir", true, 0)],
            SortKey::Name,
            false,
            true,
        );
        assert!(
            html.contains(r#"href="%3Cx%3E%20&amp;%20y.html""#),
            "{html}"
        );
        assert!(html.contains("&lt;x&gt; &amp; y.html"));
        assert!(html.contains(r#"href="sub%20dir/""#));
        assert!(html.contains(r#"<a href="/docs/my%20files/">my files</a>"#));
        assert!(html.contains("2.0 KB"));
        assert!(html.contains("live reload"));
        assert!(html.contains(r#"href="../""#));
    }

    #[test]
    fn sort_headers_toggle_order() {
        let html = render("/", "site", &[], SortKey::Size, false, false);
        assert!(html.contains(r#"href="?sort=size&amp;order=desc">Size ↑"#));
        assert!(html.contains("This folder is empty."));
        assert!(!html.contains(r#"href="../""#));
    }

    #[test]
    fn markdown_pages() {
        let html = markdown_page(
            "/docs/guide.md",
            "guide.md",
            "# Guide

- [x] done

| a | b |
|---|---|
| 1 | 2 |

<script>x</script>",
        );
        assert!(html.contains("<h1>Guide</h1>"));
        assert!(html.contains("<table>"));
        assert!(html.contains(r#"type="checkbox""#));
        assert!(html.contains(r#"href="/docs/""#));
        assert!(html.contains("view source"));
    }

    #[test]
    fn sizes_and_keys() {
        assert_eq!(human_size(5), "5 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(SortKey::parse(Some("modified")), SortKey::Modified);
        assert_eq!(SortKey::parse(None), SortKey::Name);
        assert_eq!(cmp_names("a", "B"), Ordering::Less);
    }
}
