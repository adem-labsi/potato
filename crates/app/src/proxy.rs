//! Pictures, video and sound for the UI. Qt's loaders can't send the session cookie, so they ask this
//! loopback-only relay, which adds it. Its address contains a random key and it only passes on hub files.
use crate::client::client;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

pub fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Starts the relay; returns its base address (append a hub path).
pub fn start() -> String {
    let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return String::new() };
    let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
    let key = random_hex(16);
    let base = format!("http://127.0.0.1:{port}/{key}");
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let key = key.clone();
            std::thread::spawn(move || {
                let _ = serve(s, &key);
            });
        }
    });
    base
}

fn serve(mut s: TcpStream, key: &str) -> std::io::Result<()> {
    s.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let mut r = BufReader::new(s.try_clone()?.take(32_768));
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut words = line.split(' ');
    let (method, target) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
    let mut range = None;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("range") {
                range = Some(v.trim().to_string());
            }
        }
    }
    let path = target.strip_prefix(&format!("/{key}")).unwrap_or("");
    let allowed = path.starts_with("/api/files/raw?") || path.starts_with("/api/preview?") || path.starts_with("/artcraft-icon/") || path.starts_with("/artcraft/");
    if !allowed || !matches!(method.as_str(), "GET" | "HEAD") {
        return s.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    }
    let Ok(res) = client().get(path, range.as_deref()) else {
        return s.write_all(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    };
    let mut head = format!("HTTP/1.1 {}\r\n", res.status());
    for k in ["content-type", "content-length", "content-range", "accept-ranges"] {
        if let Some(v) = res.headers().get(k).and_then(|v| v.to_str().ok()) {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    head.push_str("connection: close\r\n\r\n");
    s.write_all(head.as_bytes())?;
    if method == "GET" {
        std::io::copy(&mut res.into_body().into_reader(), &mut s)?;
    }
    Ok(())
}
