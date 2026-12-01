# Contributing to tinyserve

Thanks for helping improve tinyserve!

## Setup

Install Rust 1.91 or newer via [rustup](https://rustup.rs), then:

```bash
git clone https://github.com/IvanowGG/tinyserve.git
cd tinyserve
cargo test
cargo run -- ./some-folder
```

## Before opening a pull request

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

- Routing changes need a test in `tests/server.rs` (in-process with `oneshot`).
- Anything that touches path handling must keep the traversal/hidden-file tests in `src/server.rs` passing
  and add new cases for new edge cases.
- The listing page must stay a single self-contained response (no external assets) and work in both themes
  and at phone width.
- Add an entry under `## [Unreleased]` in `CHANGELOG.md` and use [Conventional Commits](https://www.conventionalcommits.org/).

## Reporting bugs

Please include `tinyserve --version`, your OS and browser, the command you ran and the request that misbehaved.
