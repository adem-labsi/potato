//! Reading release archives without trusting the paths inside them.
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

/// Copy just the `wanted` entries (archive path → destination) out of a .tar.gz.
pub fn extract_from_tar_gz(tgz: &Path, wanted: &[(String, PathBuf)]) -> Result<()> {
    let mut left: HashMap<&str, &PathBuf> = wanted.iter().map(|(n, d)| (n.as_str(), d)).collect();
    let mut tar = tar::Archive::new(GzDecoder::new(BufReader::new(File::open(tgz)?)));
    for entry in tar.entries()? {
        let mut entry = entry?;
        // links are never followed or created: only plain files count
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let name = entry.path()?.to_string_lossy().trim_start_matches("./").to_string();
        let Some(dest) = left.remove(name.as_str()) else { continue };
        if let Some(d) = dest.parent() {
            fs::create_dir_all(d)?;
        }
        // a running binary can't be overwritten in place
        let _ = fs::remove_file(dest);
        let size = entry.size();
        if io::copy(&mut entry, &mut File::create(dest)?)? != size {
            bail!("{name} is truncated in {}", tgz.display());
        }
        if left.is_empty() {
            return Ok(());
        }
    }
    let mut missing: Vec<_> = left.into_keys().collect();
    missing.sort_unstable();
    bail!("not found in {}: {}", tgz.display(), missing.join(", "))
}

/// A path that stays below the folder it is joined to.
fn safe_relative(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    (!rel.is_empty() && !rel.contains('\\') && p.components().all(|c| matches!(c, Component::Normal(_)))).then(|| p.to_path_buf())
}

/// Extract every file under `prefix/` of a zip into `dest`. Any path that would leave `dest` fails the whole archive.
pub fn extract_zip(file: &Path, prefix: &str, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(file)?)).with_context(|| format!("{}: not a zip", file.display()))?;
    let prefix = format!("{prefix}/");
    // check every name before writing anything
    for name in zip.file_names() {
        if let Some(rel) = name.strip_prefix(&prefix).filter(|r| !r.is_empty() && !r.ends_with('/')) {
            safe_relative(rel).with_context(|| format!("{}: unsafe path {name}", file.display()))?;
        }
    }
    let mut n = 0;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i)?;
        let Some(rel) = e.name().strip_prefix(&prefix).filter(|r| !r.ends_with('/')).and_then(safe_relative) else { continue };
        let out = dest.join(rel);
        fs::create_dir_all(out.parent().unwrap())?;
        io::copy(&mut e, &mut File::create(out)?)?;
        n += 1;
    }
    if n == 0 {
        bail!("{}: nothing under {prefix}", file.display());
    }
    Ok(())
}

/// Unpack a .tar.xz into `dest` and return its single top folder. The tar crate refuses entries outside `dest`.
pub fn unpack_tar_xz(txz: &Path, dest: &Path) -> Result<PathBuf> {
    let mut tar = tar::Archive::new(xz2::read::XzDecoder::new_multi_decoder(BufReader::new(File::open(txz)?)));
    tar.set_preserve_permissions(true);
    tar.unpack(dest)?;
    let tops: Vec<_> = fs::read_dir(dest)?.collect::<io::Result<_>>()?;
    match &tops[..] {
        [one] if one.file_type()?.is_dir() => Ok(one.path()),
        _ => bail!("{}: expected one top folder", txz.display()),
    }
}

/// Write .br/.gz next to the larger text and wasm files, for the hub's Content-Encoding.
pub fn precompress(dir: &Path) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            precompress(&p)?;
            continue;
        }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if !matches!(ext, "wasm" | "js" | "html" | "ttf") || e.metadata()?.len() < 1024 {
            continue;
        }
        let mut data = vec![];
        File::open(&p)?.read_to_end(&mut data)?;
        let mut br = brotli::CompressorWriter::new(File::create(p.with_extension(format!("{ext}.br")))?, 65536, 5, 22);
        br.write_all(&data)?;
        br.into_inner().flush()?;
        let mut gz = GzEncoder::new(File::create(p.with_extension(format!("{ext}.gz")))?, flate2::Compression::new(6));
        gz.write_all(&data)?;
        gz.finish()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn tgz(path: &Path, entries: &[(&str, &[u8])]) {
        let mut t = tar::Builder::new(GzEncoder::new(File::create(path).unwrap(), flate2::Compression::fast()));
        for (name, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            t.append_data(&mut h, name, *data).unwrap();
        }
        t.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn tar_takes_only_wanted_files() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.tgz");
        let long = format!("app/{}/tool", "x".repeat(150));
        tgz(&a, &[("app/other", b"no"), (&long, b"yes")]);
        let out = d.path().join("out/tool");
        extract_from_tar_gz(&a, &[(long, out.clone())]).unwrap();
        assert_eq!(fs::read(out).unwrap(), b"yes");
        assert!(!d.path().join("app").exists());
        let e = extract_from_tar_gz(&a, &[("app/missing".into(), d.path().join("m"))]).unwrap_err();
        assert!(e.to_string().contains("app/missing"));
    }

    #[test]
    fn tar_links_are_not_files() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.tgz");
        let mut t = tar::Builder::new(GzEncoder::new(File::create(&a).unwrap(), flate2::Compression::fast()));
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        t.append_link(&mut h, "app/tool", "/etc/passwd").unwrap();
        t.into_inner().unwrap().finish().unwrap();
        let out = d.path().join("tool");
        assert!(extract_from_tar_gz(&a, &[("app/tool".into(), out.clone())]).is_err());
        assert!(fs::symlink_metadata(out).is_err());
    }

    fn zip_of(path: &Path, names: &[&str]) {
        let mut z = zip::ZipWriter::new(File::create(path).unwrap());
        for n in names {
            z.start_file(*n, SimpleFileOptions::default()).unwrap();
            z.write_all(n.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn zip_strips_the_prefix() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("a.zip");
        zip_of(&z, &["web-1/index.html", "web-1/app/x.js", "other/y"]);
        let out = d.path().join("out");
        extract_zip(&z, "web-1", &out).unwrap();
        assert_eq!(fs::read_to_string(out.join("app/x.js")).unwrap(), "web-1/app/x.js");
        assert!(!out.join("y").exists());
        assert!(extract_zip(&z, "nope", &out).is_err());
    }

    #[test]
    fn zip_slip_is_refused_before_writing() {
        for bad in ["web/../../evil", "web//etc/evil", "web/a\\..\\evil"] {
            let d = tempfile::tempdir().unwrap();
            let z = d.path().join("a.zip");
            zip_of(&z, &["web/good", bad]);
            let out = d.path().join("in/out");
            assert!(extract_zip(&z, "web", &out).unwrap_err().to_string().contains("unsafe path"), "{bad}");
            assert!(!out.exists() && !d.path().join("evil").exists());
        }
    }

    #[test]
    fn precompressed_copies_decode() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("s")).unwrap();
        let text = "hello ".repeat(1000);
        fs::write(d.path().join("s/a.js"), &text).unwrap();
        fs::write(d.path().join("small.js"), "x").unwrap();
        precompress(d.path()).unwrap();
        let (mut br, mut gz) = (String::new(), String::new());
        brotli::Decompressor::new(File::open(d.path().join("s/a.js.br")).unwrap(), 4096).read_to_string(&mut br).unwrap();
        GzDecoder::new(File::open(d.path().join("s/a.js.gz")).unwrap()).read_to_string(&mut gz).unwrap();
        assert!(br == text && gz == text);
        assert!(!d.path().join("small.js.br").exists());
    }
}
