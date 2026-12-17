//! Downloads that resume, run in parallel ranges when large, and are only accepted with a matching checksum.
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256, Sha512};
use ureq::Agent;

/// Files larger than this download as several parallel byte ranges.
const SEGMENT_MIN: u64 = 16 * 1024 * 1024;

pub fn env_num(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

pub fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent("agent-hub-fetch")
        .build()
        .into()
}

fn size_of(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

fn file_name(url: &str) -> &str {
    url.rsplit('/').next().unwrap_or(url)
}

fn backoff(i: usize) {
    std::thread::sleep(Duration::from_millis((1000 * i as u64).min(8000)));
}

/// Small text documents (indexes, checksum lists, registry metadata), with retries.
pub fn fetch_text(url: &str) -> Result<String> {
    let mut last = None;
    for i in 1..=4 {
        let got = (|| -> Result<String> {
            let mut res = agent(Duration::from_secs(60)).get(url).call()?;
            if !res.status().is_success() {
                bail!("HTTP {}", res.status());
            }
            Ok(res.body_mut().with_config().limit(50 * 1024 * 1024).read_to_string()?)
        })();
        match got {
            Ok(t) => return Ok(t),
            Err(e) => last = Some(e),
        }
        backoff(i);
    }
    Err(last.unwrap()).with_context(|| format!("fetch {url} failed"))
}

/// One stream, continuing from the bytes already written when the connection drops.
pub fn download(url: &str, dest: &Path, tries: usize) -> Result<()> {
    let part = with_suffix(dest, ".part");
    let mut last = None;
    for i in 1..=tries {
        let have = size_of(&part);
        let got = (|| -> Result<()> {
            let mut req = agent(Duration::from_secs(3600)).get(url);
            if have > 0 {
                req = req.header("range", format!("bytes={have}-"));
            }
            let res = req.call()?;
            let status = res.status().as_u16();
            // nothing left to send: the checksum decides whether the file is right
            if status == 416 {
                return Ok(());
            }
            if !res.status().is_success() {
                bail!("HTTP {status}");
            }
            let resumed = have > 0 && status == 206;
            let mut out = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part)?;
            io::copy(&mut res.into_body().into_reader(), &mut out)?;
            Ok(())
        })();
        match got {
            Ok(()) => return Ok(fs::rename(&part, dest)?),
            Err(e) => {
                eprintln!("    retry {i}/{tries} {}: {e} (have {:.1} MB)", file_name(url), size_of(&part) as f64 / 1048576.0);
                last = Some(e);
            }
        }
        backoff(i);
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("no attempts"))).with_context(|| format!("download failed after {tries} tries: {url}"))
}

/// Total size when the server supports byte ranges.
fn ranged_size(url: &str) -> Option<u64> {
    let res = agent(Duration::from_secs(30)).get(url).header("range", "bytes=0-0").call().ok()?;
    if res.status().as_u16() != 206 {
        return None;
    }
    res.headers().get("content-range")?.to_str().ok()?.rsplit('/').next()?.parse().ok()
}

/// One byte range `start..=end` into `part`, resuming from what is already there.
fn download_range(url: &str, part: &Path, start: u64, end: u64, tries: usize) -> Result<()> {
    let want = end - start + 1;
    let mut i = 0;
    loop {
        let have = size_of(part);
        if have >= want {
            return Ok(());
        }
        i += 1;
        let got = (|| -> Result<()> {
            let res = agent(Duration::from_secs(1800)).get(url).header("range", format!("bytes={}-{end}", start + have)).call()?;
            if res.status().as_u16() != 206 {
                bail!("HTTP {}", res.status());
            }
            let mut out = OpenOptions::new().create(true).append(true).open(part)?;
            io::copy(&mut res.into_body().into_reader().take(want - have), &mut out)?;
            Ok(())
        })();
        if let Err(e) = got {
            if i >= tries {
                return Err(e).with_context(|| format!("range of {} failed after {tries} tries", file_name(url)));
            }
            backoff(i);
        } else if i > tries * 4 {
            bail!("{}: the server keeps sending short ranges", file_name(url));
        }
    }
}

/// Big files as parallel ranges, each resuming on its own, then joined; otherwise one stream.
pub fn download_fast(url: &str, dest: &Path) -> Result<()> {
    let tries = env_num("ARTCRAFT_RETRIES", 10).max(1);
    let segments = env_num("ARTCRAFT_SEGMENTS", 4) as u64;
    let size = match ranged_size(url) {
        Some(s) if s >= SEGMENT_MIN && segments >= 2 => s,
        _ => return download(url, dest, tries),
    };
    let step = size.div_ceil(segments);
    let parts: Vec<(PathBuf, u64, u64)> = (0..segments)
        .map(|k| (with_suffix(dest, &format!(".seg{k}")), k * step, size.min((k + 1) * step) - 1))
        .filter(|p| p.1 <= p.2)
        .collect();
    std::thread::scope(|s| -> Result<()> {
        let jobs: Vec<_> = parts.iter().map(|(f, a, b)| s.spawn(move || download_range(url, f, *a, *b, tries))).collect();
        for j in jobs {
            j.join().map_err(|_| anyhow::anyhow!("download thread panicked"))??;
        }
        Ok(())
    })?;
    let joined = with_suffix(dest, ".part");
    let mut out = File::create(&joined)?;
    for (f, ..) in &parts {
        io::copy(&mut File::open(f)?, &mut out)?;
    }
    out.flush()?;
    for (f, ..) in &parts {
        let _ = fs::remove_file(f);
    }
    if size_of(&joined) != size {
        let _ = fs::remove_file(&joined);
        bail!("size mismatch for {url}");
    }
    Ok(fs::rename(joined, dest)?)
}

/// A published checksum.
#[derive(Debug, Clone, PartialEq)]
pub enum Checksum {
    /// lower-case hex
    Sha256(String),
    /// base64, as in npm's `sha512-…`
    Sha512(String),
}

impl Checksum {
    pub fn sha256(hex: &str) -> Result<Self> {
        let h = hex.trim().to_ascii_lowercase();
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("not a SHA-256: {hex:?}");
        }
        Ok(Self::Sha256(h))
    }
    /// npm's `dist.integrity` (several hashes may be listed; the sha512 one is used).
    pub fn npm(integrity: &str) -> Result<Self> {
        let b64 = integrity.split_whitespace().find_map(|p| p.strip_prefix("sha512-")).context("no sha512 integrity published")?;
        if STANDARD.decode(b64).map(|b| b.len()).unwrap_or(0) != 64 {
            bail!("malformed sha512 integrity");
        }
        Ok(Self::Sha512(b64.to_string()))
    }
    pub fn matches(&self, file: &Path) -> Result<bool> {
        fn digest<D: Digest + Write>(file: &Path) -> Result<Vec<u8>> {
            let mut h = D::new();
            io::copy(&mut File::open(file)?, &mut h)?;
            Ok(h.finalize().to_vec())
        }
        Ok(match self {
            Self::Sha256(want) => digest::<Sha256>(file)?.iter().map(|b| format!("{b:02x}")).collect::<String>() == *want,
            Self::Sha512(want) => STANDARD.encode(digest::<Sha512>(file)?) == *want,
        })
    }
}

/// Get `url` as `dest`, reusing a cached copy only if its checksum still matches. A wrong file is deleted.
pub fn fetch_verified(url: &str, dest: &Path, sum: &Checksum) -> Result<()> {
    if dest.exists() && sum.matches(dest)? {
        return Ok(());
    }
    if let Some(d) = dest.parent() {
        fs::create_dir_all(d)?;
    }
    download_fast(url, dest)?;
    accept(dest, sum)
}

fn accept(dest: &Path, sum: &Checksum) -> Result<()> {
    if sum.matches(dest)? {
        return Ok(());
    }
    let _ = fs::remove_file(dest);
    bail!("checksum mismatch for {}", dest.file_name().unwrap_or_default().to_string_lossy());
}

/// `<sha256>  <file>` lines (also with a `*` before the name).
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (hash, file) = l.trim().split_once(char::is_whitespace)?;
            let hash = hash.to_ascii_lowercase();
            let file = file.trim_start().trim_start_matches('*').trim();
            (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && !file.is_empty()).then(|| (file.to_string(), hash))
        })
        .collect()
}

/// The first usable cache folder, else a temporary one.
pub fn cache_dir(env: &str, fallback: &str) -> Result<PathBuf> {
    let dirs = std::env::var_os(env).filter(|v| !v.is_empty()).map(PathBuf::from).into_iter().chain([PathBuf::from(fallback)]);
    for d in dirs {
        if fs::create_dir_all(&d).is_ok() && tempfile::tempfile_in(&d).is_ok() {
            return Ok(d);
        }
    }
    Ok(tempfile::Builder::new().prefix("hub-fetch-").tempdir()?.keep())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn sums_are_parsed() {
        let text = format!("{ABC}  a.tar.gz\n{} *b c.zip\nnot-a-hash  x\n\n", ABC.to_uppercase());
        let m = parse_sums(&text);
        assert_eq!(m.len(), 2);
        assert_eq!(m["a.tar.gz"], ABC);
        assert_eq!(m["b c.zip"], ABC);
    }

    #[test]
    fn wrong_file_is_refused_and_deleted() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x");
        fs::write(&f, "abc").unwrap();
        let sum = Checksum::sha256(ABC).unwrap();
        accept(&f, &sum).unwrap();
        fs::write(&f, "abd").unwrap();
        assert!(accept(&f, &sum).unwrap_err().to_string().contains("checksum mismatch"));
        assert!(!f.exists());
    }

    #[test]
    fn npm_integrity() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x");
        fs::write(&f, "abc").unwrap();
        let ok = "sha512-3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw==";
        assert!(Checksum::npm(ok).unwrap().matches(&f).unwrap());
        assert!(Checksum::npm("sha1-qZk+NkcGgWq6PiVxeFDCbJzQ2J0=").is_err());
        assert!(Checksum::npm("sha512-AAAA").is_err());
        assert!(Checksum::sha256("").is_err());
    }

    /// Serves `body` with range support, cutting the first answer short to force a resume.
    fn flaky_server(body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file.bin", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for (n, conn) in l.incoming().enumerate() {
                let mut c = conn.unwrap();
                let mut req = vec![];
                let mut b = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    req.push(b[0]);
                }
                let req = String::from_utf8_lossy(&req).to_lowercase();
                let from: usize = req.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok()).unwrap_or(0);
                let rest = &body[from..];
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                let _ = write!(c, "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", rest.len());
                let _ = c.write_all(if n == 0 { &rest[..rest.len() / 2] } else { rest });
            }
        });
        url
    }

    #[test]
    fn dropped_download_resumes() {
        let body: Vec<u8> = (0..200_000u32).flat_map(|n| n.to_le_bytes()).collect();
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("file.bin");
        download(&flaky_server(body.clone()), &f, 3).unwrap();
        assert!(fs::read(f).unwrap() == body);
    }
}
