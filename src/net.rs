//! Network helpers: LAN address, port selection, terminal QR code, opening the browser.

use qrcode::{Color, EcLevel, QrCode};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};

/// The address other devices on the LAN can reach. Uses a connected UDP socket, which
/// only consults the routing table (no packet is sent).
pub fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:80").ok()?; // TEST-NET-1, never routed
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// Binds `host:port`; when `fallback` is set and the port is busy, tries the next 20 ports.
pub fn bind(host: IpAddr, port: u16, fallback: bool) -> std::io::Result<TcpListener> {
    let attempts = if fallback && port != 0 { 20 } else { 1 };
    let mut last_err = None;
    for i in 0..attempts {
        match TcpListener::bind(SocketAddr::new(host, port.saturating_add(i))) {
            Ok(l) => return Ok(l),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.expect("at least one attempt"))
}

/// A QR code drawn with half blocks, light modules as blocks (for dark terminals).
pub fn qr_lines(text: &str) -> Option<Vec<String>> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::L).ok()?;
    let w = code.width();
    let colors = code.to_colors();
    let margin = 2;
    let size = w + margin * 2;
    let light = |x: usize, y: usize| -> bool {
        if x < margin || y < margin || x >= w + margin || y >= w + margin {
            return true;
        }
        colors[(y - margin) * w + (x - margin)] == Color::Light
    };
    let mut lines = Vec::new();
    for y in (0..size).step_by(2) {
        let mut line = String::new();
        for x in 0..size {
            let top = light(x, y);
            let bottom = if y + 1 < size { light(x, y + 1) } else { false };
            line.push(match (top, bottom) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        lines.push(line);
    }
    Some(lines)
}

/// Opens a URL in the default browser (best effort).
pub fn open_browser(url: &str) {
    let result = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = result {
        eprintln!("could not open a browser: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_has_square_shape() {
        let lines = qr_lines("http://192.168.1.10:8080").unwrap();
        let width = lines[0].chars().count();
        assert!(lines.iter().all(|l| l.chars().count() == width));
        assert_eq!(lines.len(), width.div_ceil(2));
    }

    #[test]
    fn bind_falls_back_to_next_port() {
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = first.local_addr().unwrap().port();
        let host: IpAddr = "127.0.0.1".parse().unwrap();
        assert!(bind(host, port, false).is_err());
        let next = bind(host, port, true).unwrap();
        assert_ne!(next.local_addr().unwrap().port(), port);
    }

    #[test]
    fn lan_ip_is_not_loopback() {
        if let Some(ip) = lan_ip() {
            assert!(!ip.is_loopback());
        }
    }
}
