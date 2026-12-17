//! What `hub-fetch` installs: the ArtCraft apps, Blender and the agent CLIs. Always the latest stable
//! release; downloads are cached, the version lookup never is.
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use regex::Regex;
use serde_json::Value;
use ureq::ResponseExt;

use crate::archive::{extract_from_tar_gz, extract_zip, precompress, unpack_tar_xz};
use crate::download::{agent, cache_dir, download, env_num, fetch_text, fetch_verified, parse_sums, Checksum};

fn read_version(f: &Path) -> String {
    fs::read_to_string(f).map(|s| s.trim().to_string()).unwrap_or_default()
}
fn make_executable(f: &Path) -> Result<()> {
    Ok(fs::set_permissions(f, fs::Permissions::from_mode(0o755))?)
}
/// Versions end up in URLs and file names.
fn check_version(v: &str) -> Result<&str> {
    let ok = v.starts_with(|c: char| c.is_ascii_digit()) && v.contains('.') && !v.contains("..") && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b));
    if !ok {
        bail!("{v:?} is not a release version");
    }
    Ok(v)
}

// ------------------------------------------------------------------ ArtCraft
#[derive(Debug, PartialEq)]
pub struct AppLine {
    pub id: String,
    pub web: bool,
}

/// `app version web` lines; the version is only a note.
pub fn parse_releases(text: &str) -> Vec<AppLine> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<_> = l.split_whitespace().collect();
            let ok = f.len() >= 3 && f[0].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            ok.then(|| AppLine { id: f[0].into(), web: f[2] == "yes" })
        })
        .collect()
}

fn version_from_release_path(path: &str) -> Result<String> {
    let tag = path.split_once("/releases/tag/").map(|(_, t)| t.split(['/', '?', '#']).next().unwrap_or(t)).with_context(|| format!("no release tag in {path}"))?;
    Ok(check_version(tag.trim_start_matches(['v', 'V']))?.to_string())
}

/// GitHub's /releases/latest redirects to the newest release that isn't a prerelease.
fn latest_artcraft(app: &str) -> Result<String> {
    let url = format!("https://github.com/storytold/{app}/releases/latest");
    let mut last = None;
    for i in 0..3u64 {
        let got = (|| {
            let res = agent(Duration::from_secs(60)).get(&url).call()?;
            if !res.status().is_success() {
                bail!("HTTP {}", res.status());
            }
            version_from_release_path(res.get_uri().path())
        })();
        match got {
            Ok(v) => return Ok(v),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(1500 * (i + 1)));
    }
    Err(last.unwrap()).with_context(|| format!("could not resolve the latest stable release of {app}"))
}

fn install_app(cache: &Path, out: &Path, app: &AppLine) -> Result<()> {
    let id = &app.id;
    let ver = latest_artcraft(id)?;
    let cli = out.join("bin").join(format!("{id}-cli"));
    let icon = out.join("icons").join(format!("{id}.png"));
    let web = out.join("web").join(id);
    let version_file = out.join("bin").join(format!(".{id}.version"));
    if read_version(&version_file) == ver && cli.exists() && (!app.web || web.join("index.html").exists()) {
        println!("  ✓ {id} {ver} (already installed, latest stable)");
        return Ok(());
    }
    let base = format!("https://github.com/storytold/{id}/releases/download/v{ver}");
    let dir = cache.join(id).join(&ver);
    fs::create_dir_all(&dir)?;
    let sums_file = dir.join("SHA256SUMS.txt");
    if fs::metadata(&sums_file).map(|m| m.len()).unwrap_or(0) == 0 {
        download(&format!("{base}/SHA256SUMS.txt"), &sums_file, env_num("ARTCRAFT_RETRIES", 10).max(1))?;
    }
    let sums = parse_sums(&fs::read_to_string(&sums_file)?);
    let get = |name: &str| -> Result<PathBuf> {
        let sum = sums.get(name).with_context(|| format!("no checksum for {name} in SHA256SUMS.txt"))?;
        let file = dir.join(name);
        fetch_verified(&format!("{base}/{name}"), &file, &Checksum::sha256(sum)?)?;
        Ok(file)
    };

    let root = format!("{id}-{ver}-linux-x86_64");
    let tgz = get(&format!("{root}.tar.gz"))?;
    extract_from_tar_gz(&tgz, &[(format!("{root}/bin/{id}-cli"), cli.clone())])?;
    make_executable(&cli)?;
    // the icon is optional
    let icon_entry = format!("{root}/share/icons/hicolor/128x128/apps/ai.storyteller.{id}.png");
    if extract_from_tar_gz(&tgz, &[(icon_entry, icon.clone())]).is_err() {
        let _ = fs::remove_file(&icon);
    }
    let _ = fs::remove_dir_all(&web);
    if app.web {
        let zip = get(&format!("{id}-web-{ver}.zip"))?;
        extract_zip(&zip, &format!("{id}-web-{ver}"), &web)?;
        fs::write(web.join(".version"), format!("{ver}\n"))?;
        precompress(&web)?;
    }
    // last, so an interrupted install is redone
    fs::write(version_file, format!("{ver}\n"))?;
    println!("  ✓ {id} {ver} (latest stable)");
    Ok(())
}

pub fn artcraft(list: &Path, out: &Path) -> Result<()> {
    let text = fs::read_to_string(list).with_context(|| format!("can't read {}", list.display()))?;
    let apps = parse_releases(&text);
    if apps.is_empty() {
        bail!("no apps listed in {}", list.display());
    }
    let total = apps.len();
    let cache = cache_dir("ARTCRAFT_CACHE", "/cache")?;
    for d in ["bin", "web", "icons"] {
        fs::create_dir_all(out.join(d))?;
    }
    let queue = Mutex::new(apps.into_iter());
    let failed = Mutex::new(0);
    std::thread::scope(|s| {
        for _ in 0..env_num("ARTCRAFT_JOBS", 6).clamp(1, total) {
            s.spawn(|| loop {
                let Some(app) = queue.lock().unwrap().next() else { return };
                if let Err(e) = install_app(&cache, out, &app) {
                    eprintln!("  ✗ {}: {e:#}", app.id);
                    *failed.lock().unwrap() += 1;
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    if failed > 0 {
        bail!("{failed} app(s) failed");
    }
    println!("ArtCraft installed in {} ({total} apps)", out.display());
    Ok(())
}

// ------------------------------------------------------------------ Blender
const BLENDER_URL: &str = "https://download.blender.org/release/";

fn numbers(v: &str) -> Vec<u32> {
    v.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Release folders, newest first.
pub fn blender_dirs(index: &str) -> Vec<String> {
    let mut dirs: Vec<_> = Regex::new(r#"href="(Blender(\d+\.\d+))/""#).unwrap().captures_iter(index).map(|c| (numbers(&c[2]), c[1].to_string())).filter(|d| d.0[0] >= 3).collect();
    dirs.sort_by(|a, b| b.cmp(a));
    dirs.dedup();
    dirs.into_iter().map(|d| d.1).collect()
}

/// Newest stable Linux build in a release folder: (file, version).
pub fn blender_build(page: &str) -> Option<(String, String)> {
    Regex::new(r#"href="(blender-(\d+\.\d+\.\d+)-linux-x64\.tar\.xz)""#)
        .unwrap()
        .captures_iter(page)
        .map(|c| (c[1].to_string(), c[2].to_string()))
        .max_by_key(|f| numbers(&f.1))
}

pub fn blender(out: &Path) -> Result<()> {
    let mut found = None;
    // the newest folders may only hold test builds
    for dir in blender_dirs(&fetch_text(BLENDER_URL)?).into_iter().take(4) {
        if let Some((file, ver)) = blender_build(&fetch_text(&format!("{BLENDER_URL}{dir}/"))?) {
            found = Some((dir, file, ver));
            break;
        }
    }
    let (dir, file, ver) = found.context("no stable Blender linux-x64 release found")?;
    if read_version(&out.join(".version")) == ver && out.join("blender").exists() {
        println!("Blender {ver} is already the latest stable ({})", out.display());
        return Ok(());
    }
    println!("Blender: latest stable is {ver} ({file})");
    let sums_url = format!("{BLENDER_URL}{dir}/blender-{ver}.sha256");
    let sums = parse_sums(&fetch_text(&sums_url)?);
    let sum = sums.get(&file).with_context(|| format!("no checksum for {file} in {sums_url}"))?;
    let tarball = cache_dir("BLENDER_CACHE", "/cache/blender")?.join(&file);
    fetch_verified(&format!("{BLENDER_URL}{dir}/{file}"), &tarball, &Checksum::sha256(sum)?)?;

    // unpack beside the target, then swap
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = tempfile::Builder::new().prefix(".blender-").tempdir_in(parent)?;
    let top = unpack_tar_xz(&tarball, tmp.path())?;
    if !top.join("blender").exists() {
        bail!("{file} has no blender executable");
    }
    fs::write(top.join(".version"), format!("{ver}\n"))?;
    if out.exists() {
        fs::remove_dir_all(out)?;
    }
    fs::rename(top, out)?;
    println!("Blender {ver} installed in {}", out.display());
    Ok(())
}

// ------------------------------------------------------------------ agent CLIs
const NPM: &str = "https://registry.npmjs.org";

/// Their faster builds need AVX2; the "baseline" ones run on any x86-64.
fn target(avx2: bool) -> Result<&'static str> {
    Ok(match std::env::consts::ARCH {
        "x86_64" if avx2 => "linux-x64",
        "x86_64" => "linux-x64-baseline",
        "aarch64" => "linux-arm64",
        a => bail!("no agent CLI builds for {a}"),
    })
}
fn has_avx2() -> bool {
    fs::read_to_string("/proc/cpuinfo").is_ok_and(|s| s.lines().any(|l| l.starts_with("flags") && l.split_whitespace().any(|f| f == "avx2")))
}

fn npm(pkg: &str, version: &str) -> Result<Value> {
    Ok(serde_json::from_str(&fetch_text(&format!("{NPM}/{}/{version}", pkg.replace('/', "%2f")))?)?)
}

/// Where a tarball comes from and the checksum the npm registry publishes for it.
fn npm_dist(meta: &Value) -> Result<(String, Checksum)> {
    let url = meta["dist"]["tarball"].as_str().filter(|u| u.starts_with(&format!("{NPM}/"))).context("unexpected tarball address")?;
    Ok((url.to_string(), Checksum::npm(meta["dist"]["integrity"].as_str().unwrap_or(""))?))
}

/// Freebuff's npm package is only a launcher; it lists a SHA-256 for each native build it downloads.
fn freebuff_dist(meta: &Value, version: &str, target: &str) -> Result<(String, Checksum)> {
    let sum = meta["binaryChecksums"][target].as_str().with_context(|| format!("no checksum published for freebuff {version} ({target})"))?;
    Ok((format!("https://codebuff.com/api/releases/download/{version}/freebuff-{target}.tar.gz"), Checksum::sha256(sum)?))
}

/// Install `claude`, `opencode` or `freebuff` (optionally `name@version`) as a native binary in `dir`.
pub fn cli(spec: &str, dir: &Path) -> Result<()> {
    let (name, want) = spec.split_once('@').unwrap_or((spec, "latest"));
    let main_pkg = match name {
        "claude" => "@anthropic-ai/claude-code",
        "opencode" => "opencode-ai",
        "freebuff" => "freebuff",
        _ => bail!("unknown CLI {name:?} (claude, opencode or freebuff)"),
    };
    if want != "latest" {
        check_version(want)?;
    }
    let meta = npm(main_pkg, want)?;
    let ver = check_version(meta["version"].as_str().unwrap_or(""))?.to_string();
    let bin = dir.join(name);
    let version_file = dir.join(format!(".{name}.version"));
    if read_version(&version_file) == ver && bin.exists() {
        println!("  ✓ {name} {ver} (already installed)");
        return Ok(());
    }
    let avx2 = has_avx2();
    let (url, sum, wanted) = match name {
        "claude" => {
            let (u, s) = npm_dist(&npm(&format!("{main_pkg}-{}", target(true)?), &ver)?)?;
            (u, s, vec![("package/claude".to_string(), bin.clone())])
        }
        "opencode" => {
            let (u, s) = npm_dist(&npm(&format!("opencode-{}", target(avx2)?), &ver)?)?;
            (u, s, vec![("package/bin/opencode".to_string(), bin.clone())])
        }
        _ => {
            let (u, s) = freebuff_dist(&meta, &ver, target(avx2)?)?;
            (u, s, vec![("freebuff".to_string(), bin.clone()), ("tree-sitter.wasm".to_string(), dir.join("tree-sitter.wasm"))])
        }
    };
    let file = cache_dir("CLI_CACHE", "/cache/cli")?.join(format!("{name}-{ver}-{}", url.rsplit('/').next().unwrap_or("archive")));
    fetch_verified(&url, &file, &sum)?;
    fs::create_dir_all(dir)?;
    extract_from_tar_gz(&file, &wanted)?;
    make_executable(&bin)?;
    fs::write(version_file, format!("{ver}\n"))?;
    println!("  ✓ {name} {ver}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn release_list() {
        let apps = parse_releases("# app version web\nwordcraft  0.19.1  yes\nanicraft 0.3.0 no\n../x 1 yes\nshort 1\n\n");
        assert_eq!(apps, [AppLine { id: "wordcraft".into(), web: true }, AppLine { id: "anicraft".into(), web: false }]);
        assert_eq!(parse_releases(include_str!("../../../artcraft/releases.txt")).len(), 12);
    }

    #[test]
    fn release_tags() {
        assert_eq!(version_from_release_path("/storytold/x/releases/tag/v0.19.1").unwrap(), "0.19.1");
        for bad in ["/storytold/x/releases", "/x/releases/tag/nightly", "/x/releases/tag/v1..2"] {
            assert!(version_from_release_path(bad).is_err(), "{bad}");
        }
        assert!(check_version("1.0/../../x").is_err());
    }

    #[test]
    fn newest_stable_blender() {
        let idx = r#"<a href="Blender2.93/"> <a href="Blender4.10/"> <a href="Blender5.3/"> <a href="Blender4.5/"> <a href="BlenderBenchmark/">"#;
        assert_eq!(blender_dirs(idx), ["Blender5.3", "Blender4.10", "Blender4.5"]);
        let page = r#"<a href="blender-5.3.9-linux-x64.tar.xz"> <a href="blender-5.3.10-linux-x64.tar.xz"> <a href="blender-5.3.11-beta-linux-x64.tar.xz"> <a href="blender-5.3.12-windows-x64.zip">"#;
        assert_eq!(blender_build(page).unwrap().1, "5.3.10");
        assert!(blender_build("").is_none());
    }

    #[test]
    fn cli_sources_need_a_checksum() {
        let sum = "a".repeat(64);
        let meta = json!({ "binaryChecksums": { "linux-x64": sum } });
        let (url, s) = freebuff_dist(&meta, "0.2.39", "linux-x64").unwrap();
        assert_eq!(url, "https://codebuff.com/api/releases/download/0.2.39/freebuff-linux-x64.tar.gz");
        assert_eq!(s, Checksum::Sha256(sum));
        assert!(freebuff_dist(&meta, "0.2.39", "linux-arm64").is_err());
        assert!(npm_dist(&json!({ "dist": { "tarball": "https://registry.npmjs.org/a.tgz" } })).is_err());
        assert!(npm_dist(&json!({ "dist": { "tarball": "https://evil.example/a.tgz", "integrity": "sha512-x" } })).is_err());
    }
}
