//! Runs the real binary, talks HTTP over TCP and checks live reload end to end.

use assert_cmd::Command;
use predicates::prelude::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(dir: &std::path::Path, extra: &[&str]) -> Server {
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("tinyserve"))
        .arg(dir)
        .args(["--port", "0", "--quiet"])
        .args(extra)
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut line = String::new();
    while Instant::now() < deadline {
        line.clear();
        if reader.read_line(&mut line).unwrap() == 0 {
            break;
        }
        if let Some(pos) = line.find("http://127.0.0.1:") {
            let port: u16 = line[pos + 17..].trim().parse().unwrap();
            // Keep draining stdout so the server never blocks on a full pipe.
            std::thread::spawn(move || {
                let mut sink = String::new();
                let _ = reader.read_to_string(&mut sink);
            });
            return Server { child, port };
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("server did not print its URL");
}

fn http_get(port: u16, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn help_has_examples() {
    Command::cargo_bin("tinyserve")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Examples:"))
        .stdout(predicate::str::contains("--spa"));
}

#[test]
fn missing_folder_fails() {
    Command::cargo_bin("tinyserve")
        .unwrap()
        .arg("definitely-not-here")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no such folder"));
}

#[test]
fn serves_listing_over_http() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("hello.txt"), "hi there").unwrap();
    let server = start(dir.path(), &[]);
    let listing = http_get(server.port, "/");
    assert!(listing.starts_with("HTTP/1.1 200"), "{listing}");
    assert!(listing.contains("hello.txt"));
    let file = http_get(server.port, "/hello.txt");
    assert!(file.contains("text/plain"));
    assert!(file.ends_with("hi there"));
}

#[test]
fn live_reload_sends_events() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "<body>v1</body>").unwrap();
    let server = start(dir.path(), &[]);
    let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    write!(
        s,
        "GET /__tinyserve/events HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n\r\n"
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(800));

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut received = String::new();
    let mut n = 0;
    while Instant::now() < deadline && !received.contains("data: reload") {
        // Touch the file repeatedly in case the first write raced the watcher start.
        if n % 4 == 0 {
            std::fs::write(dir.path().join("index.html"), format!("<body>v{n}</body>")).unwrap();
        }
        n += 1;
        let mut buf = [0u8; 4096];
        if let Ok(k) = s.read(&mut buf) {
            received.push_str(&String::from_utf8_lossy(&buf[..k]));
        }
    }
    assert!(received.contains("text/event-stream"), "{received}");
    assert!(received.contains("data: reload"), "{received}");
}

#[test]
fn explicit_busy_port_is_an_error() {
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port().to_string();
    let dir = tempfile::tempdir().unwrap();
    Command::cargo_bin("tinyserve")
        .unwrap()
        .arg(dir.path())
        .args(["--port", &port])
        .timeout(Duration::from_secs(20))
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot listen"));
}
