# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.0] - 2026-12-01

### Added

- Markdown files opened in a browser are rendered (tables, task lists, code, both themes, live reload);
  `?raw` or non-browser clients still get the file itself.

### Fixed

- Folder events from the watcher are ignored, so CSS-only changes hot-swap on macOS too.

## [1.0.0] - 2026-12-01

### Added

- Static file server (axum + tokio) with MIME types, Range requests and no-cache headers.
- Directory listing page with breadcrumbs, icons, sorting, instant filter and light/dark themes.
- Live reload over Server-Sent Events with CSS hot-swap and automatic reconnect.
- gzip/brotli compression, SPA fallback, CORS, hidden-file protection and traversal checks.
- `--lan` with network URL and terminal QR code; port fallback; `--open`.
- Release binaries for Linux (gnu, musl), macOS (x86_64, arm64) and Windows.

[Unreleased]: https://github.com/IvanowGG/tinyserve/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/IvanowGG/tinyserve/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/IvanowGG/tinyserve/releases/tag/v1.0.0
