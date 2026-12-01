<div align="center">

# ⚡ tinyserve

**A zero-config static dev server: polished directory listings, live reload, gzip, SPA fallback and a QR code for your phone.**

[![CI](https://github.com/IvanowGG/tinyserve/actions/workflows/ci.yml/badge.svg)](https://github.com/IvanowGG/tinyserve/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/IvanowGG/tinyserve)](https://github.com/IvanowGG/tinyserve/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.91%2B-orange?logo=rust)
![axum](https://img.shields.io/badge/built%20with-axum%20%2B%20tokio-6f42c1)

<img src="docs/screenshots/listing-light.png" alt="tinyserve directory listing (light theme)" width="760">

</div>

## Features

- **One command** to serve any folder: `tinyserve` (defaults to `.` on `http://127.0.0.1:8080`, or the next free port)
- **Directory listings** that look good: breadcrumbs, file-type icons, sizes and dates, sortable columns,
  instant filter (`/` to focus), light/dark theme (follows the system, toggle remembered), mobile friendly
- **Live reload** over Server-Sent Events: a file watcher ([notify](https://crates.io/crates/notify)) triggers a reload
  in every open tab; **CSS-only changes are hot-swapped** without a reload; tabs reconnect when the server restarts
- **gzip/brotli** compression, **Range** requests (video seeking), correct MIME types, `Cache-Control: no-cache`
- **SPA fallback**: `--spa` serves `index.html` for unknown routes without a file extension
- **Markdown preview**: `.md` files open as rendered pages (tables, task lists, code) with live reload; `?raw` shows the source
- **`--lan`**: binds `0.0.0.0`, prints your network URL and a **terminal QR code** to open it on a phone
- **Safe by default**: no `..` traversal, no symlink escapes, no `:` tricks on Windows, hidden files (`.env`, `.git`) are not served unless `--hidden`
- Colored request log, `--cors`, `--open`, `--no-listing`, `--no-reload`, `--no-gzip`

## Quick start

```bash
cargo install --git https://github.com/IvanowGG/tinyserve
tinyserve                 # serve the current folder
tinyserve dist --spa --lan
```

## Installation

**Release binary**: download the archive for your platform from the
[releases page](https://github.com/IvanowGG/tinyserve/releases) (`x86_64-unknown-linux-gnu`,
`x86_64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`):

```bash
curl -LO https://github.com/IvanowGG/tinyserve/releases/download/v1.1.0/tinyserve-v1.1.0-x86_64-unknown-linux-musl.tar.gz
tar xzf tinyserve-v1.1.0-x86_64-unknown-linux-musl.tar.gz
sudo mv tinyserve-v1.1.0-x86_64-unknown-linux-musl/tinyserve /usr/local/bin/
```

On Windows, unzip `tinyserve-v1.1.0-x86_64-pc-windows-msvc.zip` and add the folder to `PATH`.

**With cargo** (Rust 1.91+): `cargo install --git https://github.com/IvanowGG/tinyserve`

**From source**: `git clone https://github.com/IvanowGG/tinyserve && cd tinyserve && cargo build --release`

## Usage

```bash
tinyserve                          # . on http://127.0.0.1:8080 (next free port if busy)
tinyserve public -p 3000           # exact port (fails if busy)
tinyserve dist --spa               # React/Vue/Svelte builds: client-side routes work on reload
tinyserve site --lan               # open it on your phone: prints the LAN URL + QR code
tinyserve . --open --cors          # open the browser, allow cross-origin fetches
tinyserve docs --no-listing --no-reload --quiet
PORT=9000 tinyserve
```

<img src="docs/screenshots/terminal.png" alt="tinyserve start-up output with LAN QR code and request log" width="520">

### Live reload

Every HTML page (and the listing) gets a tiny script before `</body>` that listens on
`/__tinyserve/events`. Saving a file in the served folder sends one debounced event:

- only `.css` files changed → stylesheets are re-fetched in place (scroll position and state stay)
- anything else → the page reloads

Changes inside hidden folders (`.git`), `node_modules`, `target` and editor temp files are ignored.

## Options

| Option | Default | Description |
|--------|---------|-------------|
| `[DIR]` | `.` | Folder to serve |
| `-p, --port <PORT>` / `PORT` | `8080`* | Port; *the default moves to the next free port when busy |
| `--host <IP>` | `127.0.0.1` | Address to bind |
| `--lan` | off | Bind `0.0.0.0`, print the network URL and a QR code |
| `--spa` | off | Serve `index.html` for unknown routes without an extension |
| `--no-reload` | | Disable live reload |
| `--no-listing` | | 404 instead of directory listings |
| `--no-gzip` | | Disable compression |
| `--cors` | off | Permissive CORS headers |
| `--hidden` | off | Serve and list dot-files |
| `-o, --open` | off | Open the browser |
| `-q, --quiet` | off | No request log |

## Screenshots

| Dark theme, sorted by size | Instant filter | Phone |
|----------------------------|----------------|-------|
| <img src="docs/screenshots/sorted.png" width="330"> | <img src="docs/screenshots/filter.png" width="330"> | <img src="docs/screenshots/mobile.png" width="150"> |

| Rendered markdown (light) | Rendered markdown (dark) |
|---------------------------|--------------------------|
| <img src="docs/screenshots/markdown.png" width="420"> | <img src="docs/screenshots/markdown-dark.png" width="420"> |

<img src="docs/screenshots/listing-dark.png" alt="tinyserve listing in dark mode" width="640">

## How it works

```
TcpListener (127.0.0.1 / 0.0.0.0, port fallback)
  └─ axum Router
       ├─ GET /__tinyserve/events  → SSE stream ◄── broadcast ◄── notify watcher (debounced, css vs reload)
       └─ fallback: resolve(path)  (decode, reject .. / : / hidden, symlink check)
             ├─ folder/ → index.html (+script) │ listing.rs page │ 404
             ├─ *.html  → file + injected script
             ├─ *.md    → rendered page for browsers (pulldown-cmark), raw otherwise
             ├─ file    → tower-http ServeFile (MIME, Range, ETag)
             └─ missing → SPA index.html │ styled 404
  layers: request log · Cache-Control: no-cache · gzip/br · CORS
```

```
src/
├── main.rs      # tokio entry point
├── cli.rs       # options, start-up banner, port fallback, graceful shutdown
├── server.rs    # router, safe path resolution, HTML injection, SSE, logging
├── listing.rs   # directory listing page (HTML/CSS/JS, escaping, sorting)
├── reload.rs    # file watcher, debounce, client script
└── net.rs       # LAN IP, port binding, terminal QR code, open browser
tests/server.rs  # router tests with tower::ServiceExt::oneshot
tests/cli.rs     # real binary over TCP, live-reload SSE end to end
```

## Development

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Roadmap

- [ ] HTTPS with a self-signed certificate (`--https`)
- [ ] Proxy `/api` to a backend during development

## License

[MIT](LICENSE) © Ivailo Ivanov
