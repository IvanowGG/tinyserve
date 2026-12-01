//! Command-line interface and server start-up.

use crate::net;
use crate::reload;
use crate::server::{self, AppState, Config};
use anyhow::{Context, Result};
use clap::Parser;
use colored::Colorize;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const EXAMPLES: &str = "\
Examples:
  tinyserve                       serve the current folder on http://127.0.0.1:8080
  tinyserve dist -p 3000 --spa    single-page app: unknown routes get index.html
  tinyserve site --lan            reachable from your phone; prints a QR code
  tinyserve . --open --cors       open the browser, allow cross-origin requests
  tinyserve docs --no-reload --no-listing

Live reload: HTML pages get a tiny script; saving a file reloads the page
(CSS-only changes are swapped in without a reload).";

/// Static dev server: directory listings, live reload, gzip, SPA fallback and a LAN QR code.
#[derive(Debug, Parser)]
#[command(name = "tinyserve", version, about, after_help = EXAMPLES)]
pub struct Cli {
    /// Folder to serve
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Port [default: 8080, or the next free one when 8080 is busy]
    #[arg(short, long, env = "PORT")]
    pub port: Option<u16>,

    /// Address to bind (default 127.0.0.1; --lan uses 0.0.0.0)
    #[arg(long, value_name = "IP")]
    pub host: Option<IpAddr>,

    /// Listen on all interfaces and print the LAN URL with a QR code
    #[arg(long)]
    pub lan: bool,

    /// Serve index.html for unknown routes without a file extension
    #[arg(long)]
    pub spa: bool,

    /// Disable live reload
    #[arg(long)]
    pub no_reload: bool,

    /// Disable directory listings
    #[arg(long)]
    pub no_listing: bool,

    /// Disable gzip/brotli compression
    #[arg(long)]
    pub no_gzip: bool,

    /// Add permissive CORS headers
    #[arg(long)]
    pub cors: bool,

    /// Serve and list hidden files (names starting with '.')
    #[arg(long)]
    pub hidden: bool,

    /// Open the browser after starting
    #[arg(short, long)]
    pub open: bool,

    /// Do not log requests
    #[arg(short, long)]
    pub quiet: bool,
}

/// Problems with the folder to serve.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("cannot serve {}: no such folder", .0.display())]
    Missing(PathBuf),
    #[error("{} is a file, not a folder", .0.display())]
    NotAFolder(PathBuf),
}

/// Path for humans: without the Windows `\\?\` verbatim prefix that `canonicalize` adds.
pub fn display_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

fn flag(on: bool) -> colored::ColoredString {
    if on { "on".green() } else { "off".dimmed() }
}

pub async fn run(cli: Cli) -> Result<()> {
    let root = cli
        .dir
        .canonicalize()
        .map_err(|_| StartError::Missing(cli.dir.clone()))?;
    if !root.is_dir() {
        return Err(StartError::NotAFolder(cli.dir.clone()).into());
    }
    let host = cli.host.unwrap_or(if cli.lan {
        [0, 0, 0, 0].into()
    } else {
        [127, 0, 0, 1].into()
    });
    // Only the default port falls back to the next free one; an explicit port must be exact.
    let (port, fallback) = match cli.port {
        Some(p) => (p, false),
        None => (8080, true),
    };
    let std_listener = net::bind(host, port, fallback)
        .with_context(|| format!("cannot listen on {host}:{port}"))?;
    std_listener.set_nonblocking(true)?;
    let addr = std_listener.local_addr()?;
    let listener = tokio::net::TcpListener::from_std(std_listener)?;

    let (reload_tx, _) = tokio::sync::broadcast::channel(16);
    let _watcher = if cli.no_reload {
        None
    } else {
        match reload::spawn_watcher(root.clone(), reload_tx.clone(), Duration::from_millis(120)) {
            Ok(w) => Some(w),
            Err(e) => {
                eprintln!("{} live reload disabled: {e}", "warning:".yellow().bold());
                None
            }
        }
    };
    let cfg = Config {
        root: root.clone(),
        live_reload: _watcher.is_some(),
        spa: cli.spa,
        listing: !cli.no_listing,
        hidden: cli.hidden,
        gzip: !cli.no_gzip,
        cors: cli.cors,
        quiet: cli.quiet,
    };

    let local_host = if host.is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        host.to_string()
    };
    let local_url = format!("http://{local_host}:{}", addr.port());
    println!();
    println!(
        "  {}  {}  {}",
        "▲ tinyserve".cyan().bold(),
        format!("v{}", env!("CARGO_PKG_VERSION")).dimmed(),
        display_path(&root).bold()
    );
    println!();
    println!("  {}  {}", "Local:  ".dimmed(), local_url.cyan().bold());
    let lan_url = if host.is_unspecified() {
        net::lan_ip().map(|ip| format!("http://{ip}:{}", addr.port()))
    } else {
        None
    };
    if let Some(url) = &lan_url {
        println!("  {}  {}", "Network:".dimmed(), url.cyan().bold());
    } else if !cli.lan {
        println!(
            "  {}  {}",
            "Network:".dimmed(),
            "use --lan to expose".dimmed()
        );
    }
    if fallback && addr.port() != port {
        println!(
            "  {}",
            format!("port {port} was busy, using {}", addr.port()).yellow()
        );
    }
    println!();
    println!(
        "  live reload {} · listing {} · gzip {} · SPA {} · CORS {}",
        flag(cfg.live_reload),
        flag(cfg.listing),
        flag(cfg.gzip),
        flag(cfg.spa),
        flag(cfg.cors)
    );
    if let Some(url) = &lan_url
        && let Some(lines) = net::qr_lines(url)
    {
        println!();
        for l in lines {
            println!("  {l}");
        }
        println!("  {}", "scan to open on your phone".dimmed());
    }
    println!();

    if cli.open {
        net::open_browser(&local_url);
    }
    let state = AppState {
        cfg: Arc::new(cfg),
        reload_tx,
    };
    let app = server::router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .context("server error")?;
    println!("\n  {}", "bye".dimmed());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn strips_verbatim_prefix() {
        assert_eq!(
            display_path(std::path::Path::new(r"\\?\C:\site")),
            r"C:\site"
        );
        assert_eq!(display_path(std::path::Path::new("/srv/site")), "/srv/site");
    }

    #[test]
    fn defaults() {
        let cli = Cli::try_parse_from(["tinyserve"]).unwrap();
        assert_eq!(cli.dir, PathBuf::from("."));
        assert!(!cli.lan && !cli.spa && !cli.no_reload);
    }
}
