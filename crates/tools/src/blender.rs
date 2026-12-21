//! Running Blender headless, confined to the folders an agent may use.
use std::fs;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

/// Output kept per stream.
const MAX: usize = 400_000;

pub struct Blender {
    bin: PathBuf,
    /// the blender-learning skill: its `lib` is importable and its scripts are readable
    skill: PathBuf,
    roots: Vec<PathBuf>,
    base: PathBuf,
    gpu: bool,
}

pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl Output {
    pub fn failed(&self) -> bool {
        self.code != 0 || self.timed_out
    }
    pub fn json(&self, output: Option<&Path>) -> String {
        let mut j = json!({ "ok": !self.failed(), "exit_code": self.code });
        if let Some(p) = output {
            j["output"] = json!(p);
        }
        if self.timed_out {
            j["killed"] = json!("timeout");
        }
        j["stdout"] = json!(self.stdout);
        j["stderr"] = json!(self.stderr);
        j.to_string()
    }
}

/// Resolve `.` and `..` without touching the disk.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// The real location of a path that may not exist yet: its nearest existing parent, links resolved.
fn real(p: &Path) -> Option<PathBuf> {
    p.ancestors().find(|a| a.symlink_metadata().is_ok())?.canonicalize().ok()
}

fn seconds(v: &Value, default: f64) -> Duration {
    let n = v.as_f64().or_else(|| v.as_str()?.parse().ok()).filter(|n| *n > 0.0).unwrap_or(default);
    Duration::from_secs_f64(n.clamp(10.0, 3600.0))
}

/// A Python literal (JSON strings are valid Python strings).
fn py(s: &str) -> String {
    json!(s).to_string()
}

impl Blender {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
        let hub_cwd = var("AGENT_HUB_CWD");
        let roots = var("BLENDER_MCP_ROOTS").or_else(|| hub_cwd.clone()).map(|r| r.split(':').filter(|s| !s.is_empty()).map(PathBuf::from).collect()).unwrap_or_else(|| vec![cwd.clone()]);
        Self::new(
            var("BLENDER_BIN").unwrap_or_else(|| "blender".into()).into(),
            var("BLENDER_LEARNING_HOME").unwrap_or_else(|| "/opt/agent-hub/skills/blender-learning".into()).into(),
            roots.iter().map(|r| cwd.join(r)).collect(),
            hub_cwd.map(|c| cwd.join(c)),
            var("BLENDER_MCP_GPU").as_deref() == Some("1"),
        )
    }

    fn new(bin: PathBuf, skill: PathBuf, roots: Vec<PathBuf>, base: Option<PathBuf>, gpu: bool) -> Self {
        let roots: Vec<_> = roots.iter().map(|r| normalize(r)).collect();
        let base = base.map(|b| normalize(&b)).or_else(|| roots.first().cloned()).unwrap_or_else(|| "/".into());
        Self { bin, skill, roots, base, gpu }
    }

    /// Absolute form of `p` if it is inside the allowed folders, also after following links.
    fn path(&self, p: &str, write: bool) -> Result<PathBuf> {
        if p.is_empty() {
            bail!("Missing path");
        }
        let full = normalize(&self.base.join(p));
        // the shared skills are linked into projects: their scripts may be read, not written
        let allowed: Vec<&PathBuf> = self.roots.iter().chain((!write).then_some(&self.skill)).collect();
        let under = |p: &Path, real_roots: bool| {
            allowed.iter().any(|r| if real_roots { r.canonicalize().is_ok_and(|r| p.starts_with(r)) } else { p.starts_with(r) })
        };
        if !under(&full, false) || !real(&full).is_some_and(|r| under(&r, true)) {
            let roots: Vec<_> = self.roots.iter().map(|r| r.display().to_string()).collect();
            bail!("Path outside allowed roots ({}): {p}", roots.join(", "));
        }
        if !write && !full.exists() {
            bail!("Path not found: {p}");
        }
        Ok(full)
    }

    fn run(&self, args: &[String], timeout: Duration) -> Output {
        let child = Command::new(&self.bin)
            .args(args)
            .current_dir(&self.base)
            .env("BLENDER_LEARNING_HOME", &self.skill)
            .env("AGENT_HUB_CWD", &self.base)
            .env("PYTHONUNBUFFERED", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return Output { code: -1, stdout: String::new(), stderr: format!("{}: {e}", self.bin.display()), timed_out: false },
        };
        let pid = child.id() as i32;
        // the hub reads how far a render got from here while it runs ("Fra:", "Sample a/b")
        let log_path = std::env::var_os("AGENT_HUB_PROGRESS").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join(format!("{pid}.log")));
        let log = log_path.as_ref().and_then(|p| std::fs::File::create(p).ok()).map(|f| Arc::new(Mutex::new(f)));
        fn drain(mut r: impl Read + Send + 'static, log: Option<Arc<Mutex<std::fs::File>>>) -> std::thread::JoinHandle<String> {
            std::thread::spawn(move || {
                let mut kept = vec![];
                let mut buf = [0u8; 16384];
                while let Ok(n @ 1..) = r.read(&mut buf) {
                    // keep reading past the limit so Blender never blocks on a full pipe
                    kept.extend_from_slice(&buf[..n.min(MAX - kept.len())]);
                    if let Some(f) = &log {
                        let _ = f.lock().map(|mut f| f.write_all(&buf[..n]));
                    }
                }
                String::from_utf8_lossy(&kept).into_owned()
            })
        }
        let (out, err) = (drain(child.stdout.take().unwrap(), log.clone()), drain(child.stderr.take().unwrap(), log));
        let (done, waiting) = mpsc::channel::<()>();
        let killer = std::thread::spawn(move || {
            let expired = waiting.recv_timeout(timeout) == Err(mpsc::RecvTimeoutError::Timeout);
            if expired {
                // the whole group: Blender may have started helpers
                unsafe { libc::kill(-pid, libc::SIGKILL) };
            }
            expired
        });
        // the pipes close once Blender and its helpers are gone; only then is the pid released
        let (stdout, stderr) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        unsafe { libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT) };
        let _ = done.send(());
        let timed_out = killer.join().unwrap_or(false);
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        if let Some(p) = log_path {
            let _ = std::fs::remove_file(p);
        }
        Output { code, stdout, stderr, timed_out }
    }

    fn scratch(&self, name: &str, code: &str) -> Result<(tempfile::TempDir, String)> {
        let dir = tempfile::Builder::new().prefix("blender-mcp-").tempdir().context("no temp folder")?;
        let file = dir.path().join(name);
        fs::write(&file, code)?;
        Ok((dir, file.to_string_lossy().into_owned()))
    }

    fn argv(&self, blend: &Value, script: String) -> Result<Vec<String>> {
        let mut a = vec!["-b".to_string()];
        if let Some(b) = blend.as_str().filter(|b| !b.is_empty()) {
            a.push(self.path(b, false)?.to_string_lossy().into_owned());
        }
        a.extend(["--factory-startup", "--python-exit-code", "1", "--python"].map(String::from));
        a.push(script);
        Ok(a)
    }

    fn lib_prelude(&self) -> String {
        format!("import sys, os\n_lib = {}\nif _lib not in sys.path: sys.path.insert(0, _lib)\n", py(&self.skill.join("lib").to_string_lossy()))
    }

    pub fn version(&self) -> Output {
        self.run(&["--version".into()], Duration::from_secs(30))
    }

    pub fn run_python(&self, args: &Value) -> Result<Output> {
        let code = args["code"].as_str().filter(|c| !c.is_empty()).context("code is required")?;
        let mut script = self.lib_prelude();
        if self.gpu {
            script += "try:\n    import bx; bx.enable_gpu()\nexcept Exception as _e: print(\"GPU enable failed:\", _e, file=sys.stderr)\n";
        }
        let (_dir, file) = self.scratch("script.py", &(script + code))?;
        Ok(self.run(&self.argv(&args["blend"], file)?, seconds(&args["timeout_sec"], 600.0)))
    }

    pub fn run_script(&self, args: &Value) -> Result<Output> {
        let file = self.path(args["path"].as_str().context("path is required")?, false)?;
        let mut argv = self.argv(&args["blend"], file.to_string_lossy().into_owned())?;
        if let Some(extra) = args["args"].as_array().filter(|a| !a.is_empty()) {
            argv.push("--".into());
            argv.extend(extra.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())));
        }
        Ok(self.run(&argv, seconds(&args["timeout_sec"], 600.0)))
    }

    /// Renders to `output`; returns the run and the path.
    pub fn render(&self, args: &Value) -> Result<(Output, PathBuf)> {
        let out = self.path(args["output"].as_str().context("output is required")?, true)?;
        let dir = out.parent().context("bad output path")?.to_path_buf();
        fs::create_dir_all(&dir)?;
        let animation = args["animation"] == true;
        let code = match args["setup_code"].as_str() {
            Some(s) => format!("{s}\n{}", self.render_code(args, &out, animation)),
            None => self.render_code(args, &out, animation),
        };
        let (_dir, file) = self.scratch("render.py", &code)?;
        let r = self.run(&self.argv(&args["blend"], file)?, seconds(&args["timeout_sec"], 900.0));
        // Blender adds the frame range to video names (anim0001-0002.mp4): move it to the requested name
        if !r.failed() && is_mp4_animation(&out, animation) && !out.exists() {
            let stem = out.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let made = fs::read_dir(&dir)?
                .flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.starts_with(&stem) && n.to_lowercase().ends_with(".mp4")
                })
                .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
            if let Some(m) = made {
                let _ = fs::rename(m.path(), &out);
            }
        }
        Ok((r, out))
    }

    fn render_code(&self, args: &Value, out: &Path, animation: bool) -> String {
        let path = out.to_string_lossy();
        let target = if is_mp4_animation(out, animation) { &path[..path.len() - 4] } else { &path };
        let ext = out.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let number = |k: &str| args[k].as_f64().map(|n| n as i64).filter(|n| *n > 0);
        let mut s = format!("\nimport bpy\n{}_out = {}\n_sc = bpy.context.scene\n", self.lib_prelude(), py(&path));
        if let Some(e) = args["engine"].as_str().filter(|e| !e.is_empty()) {
            s += &format!("_sc.render.engine = {}\n", py(e));
        }
        if let Some(n) = number("samples") {
            s += &format!("try: _sc.cycles.samples = {n}\nexcept Exception: pass\ntry: _sc.eevee.taa_render_samples = {n}\nexcept Exception: pass\n");
        }
        for (k, prop) in [("width", "x"), ("height", "y")] {
            if let Some(n) = number(k) {
                s += &format!("_sc.render.resolution_{prop} = {n}\n");
            }
        }
        s += &format!("_sc.render.resolution_percentage = 100\n_sc.render.filepath = {}\n", py(target));
        if animation {
            // Blender 5.x: media_type must be set before file_format
            s += "try: _sc.render.image_settings.media_type = 'VIDEO'
except Exception: pass
_sc.render.image_settings.file_format = 'FFMPEG'
_sc.render.ffmpeg.format = 'MPEG4'
_sc.render.ffmpeg.codec = 'H264'
_sc.render.ffmpeg.constant_rate_factor = 'HIGH'
bpy.ops.render.render(animation=True)
";
        } else {
            let format = if ext == "jpg" || ext == "jpeg" { "JPEG" } else { "PNG" };
            s += &format!("_sc.frame_set({})\ntry: _sc.render.image_settings.media_type = 'IMAGE'\nexcept Exception: pass\n_sc.render.image_settings.file_format = '{format}'\n", args["frame"].as_f64().map(|n| n as i64).filter(|n| *n != 0).unwrap_or(1));
            s += "if _sc.render.engine == 'CYCLES':
    try:
        _p = bpy.context.preferences.addons['cycles'].preferences
        for _k in ('OPTIX', 'CUDA', 'HIP', 'ONEAPI', 'METAL'):
            try:
                _p.compute_device_type = _k
                _p.refresh_devices()
                if any(d.type == _k for d in _p.devices):
                    for d in _p.devices: d.use = (d.type == _k)
                    _sc.cycles.device = 'GPU'
                    break
            except Exception: continue
    except Exception: pass
bpy.ops.render.render(write_still=True)
";
        }
        s + "print('RENDERED', _out, flush=True)\n"
    }
}

fn is_mp4_animation(out: &Path, animation: bool) -> bool {
    animation && out.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    /// A stand-in Blender: a shell script that gets Blender's arguments.
    pub(crate) fn fake(dir: &Path, script: &str) -> Blender {
        let bin = dir.join("fake-blender");
        fs::write(&bin, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        let root = dir.join("project");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(dir.join("skill/scripts")).unwrap();
        Blender::new(bin, dir.join("skill"), vec![root.clone()], Some(root), false)
    }

    #[test]
    fn paths_stay_inside_the_roots() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path(), "");
        let root = d.path().join("project");
        fs::write(root.join("a.py"), "").unwrap();
        fs::write(d.path().join("secret.py"), "").unwrap();
        fs::create_dir(d.path().join("project-other")).unwrap();
        assert_eq!(b.path("a.py", false).unwrap(), root.join("a.py"));
        assert_eq!(b.path("new/dir/out.png", true).unwrap(), root.join("new/dir/out.png"));
        assert!(b.path("missing.py", false).unwrap_err().to_string().contains("not found"));
        let sibling = d.path().join("project-other/x");
        for bad in ["../secret.py", "/etc/passwd", "sub/../../secret.py", sibling.to_str().unwrap()] {
            for write in [false, true] {
                assert!(b.path(bad, write).unwrap_err().to_string().contains("outside"), "{bad}");
            }
        }
    }

    #[test]
    fn links_out_of_the_project_are_refused_except_reading_skills() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path(), "");
        let root = d.path().join("project");
        symlink(d.path(), root.join("up")).unwrap();
        symlink(d.path().join("nowhere"), root.join("dangling")).unwrap();
        fs::write(d.path().join("secret.py"), "").unwrap();
        assert!(b.path("up/secret.py", false).is_err());
        assert!(b.path("up/new.png", true).is_err());
        assert!(b.path("dangling", true).is_err());
        symlink(d.path().join("skill"), root.join("linked")).unwrap();
        fs::write(d.path().join("skill/scripts/ex.py"), "").unwrap();
        assert!(b.path("linked/scripts/ex.py", false).is_ok());
        assert!(b.path("linked/scripts/ex.py", true).is_err());
    }

    #[test]
    fn script_arguments_and_exit_code() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path(), "echo \"$@\"; echo oops >&2; exit 3");
        fs::write(d.path().join("project/s.py"), "").unwrap();
        let r = b.run_script(&json!({ "path": "s.py", "args": ["x", 2] })).unwrap();
        assert!(r.stdout.trim().ends_with("s.py -- x 2"), "{}", r.stdout);
        let j: Value = serde_json::from_str(&r.json(None)).unwrap();
        assert_eq!((j["ok"].as_bool(), j["exit_code"].as_i64(), j["stderr"].as_str()), (Some(false), Some(3), Some("oops\n")));
    }

    #[test]
    fn timeout_kills_helpers_too() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path(), "sleep 30 & echo started; wait");
        let t = std::time::Instant::now();
        let r = b.run(&[], Duration::from_millis(400));
        assert!(r.timed_out && r.failed() && t.elapsed() < Duration::from_secs(5));
        assert_eq!(r.stdout, "started\n");
    }

    #[test]
    fn numbered_video_gets_the_requested_name() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path(), "echo video > clip0001-0024.mp4");
        let (r, out) = b.render(&json!({ "output": "clip.mp4", "animation": true })).unwrap();
        assert!(!r.failed() && out.exists());
        assert!(!d.path().join("project/clip0001-0024.mp4").exists());
    }
}
