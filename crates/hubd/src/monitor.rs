//! What the agents' programs are doing: renders and encodes (ffmpeg, Blender, ImageMagick…) found among the
//! processes an agent started, with their progress when it can be told, and the progress written in the output
//! of commands that run in the background.
//!
//! Progress comes from, in order: the program's own log (its output going to a file, as for a background
//! command, or the copy that blender-mcp writes to the progress folder), then how far it has read its input
//! (ffmpeg). Otherwise only its time and CPU use are known.
//!
//! A program belongs to a chat when it runs under the chat's CLI, or, once it is detached from it (`job start`,
//! nohup, setsid), by the AGENT_HUB_* settings it inherited.
//!
//! Each one also gets a picture of what it is making, for the app: the last frame it saved (Blender and
//! anything that writes pictures), or for an encode its input at the time it got to. The hub keeps a small
//! JPEG of it in the progress folder.
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The chat a program works for: (user, project, agent).
pub type Owner = (String, String, String);

/// Programs that render, encode or convert, by process name.
const RENDERERS: &[&str] = &[
    "ffmpeg", "blender", "magick", "convert", "gifski", "HandBrakeCLI", "melt", "vips", "soffice.bin", "inkscape",
    "gs", "rsvg-convert", "x264", "x265", "SvtAv1EncApp", "rav1e", "realesrgan-ncnn-vulkan", "whisper", "sox", "lame",
];

/// The folder where programs write logs the hub reads for progress (`<pid>.log`); agents and their MCP
/// servers get it as AGENT_HUB_PROGRESS.
pub fn progress_dir() -> PathBuf {
    let d = std::env::temp_dir().join("agent-hub-progress");
    let _ = std::fs::create_dir_all(&d);
    d
}

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}

fn clock(h: &str, m: &str, s: &str) -> f64 {
    h.parse::<f64>().unwrap_or(0.0) * 3600.0 + m.parse::<f64>().unwrap_or(0.0) * 60.0 + s.parse::<f64>().unwrap_or(0.0)
}
fn hms(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

re!(FF_TIME, r"(?:^|\s)time=\s*(\d+):(\d+):(\d+(?:\.\d+)?)");
re!(FF_DUR, r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)");
re!(FF_FRAME, r"frame=\s*(\d+)");
re!(FF_SPEED, r"speed=\s*([\d.]+)x");
re!(FF_OUT_US, r"out_time_(?:us|ms)=(\d+)");
re!(BL_FRA, r"Fra:\s*(\d+)");
re!(BL_SAMPLE, r"(?:Sample|Rendering|Path Tracing Sample)\s+(\d+)\s*/\s*(\d+)");
re!(BL_RANGE, r"(?:Rendering|Render)\s+frames?\s+(\d+)\s*(?:-|to|\.\.)\s*(\d+)");
re!(PCT, r"(\d{1,3}(?:\.\d+)?)\s?%");
re!(SAVED, r"Saved:? '([^'\n]+)'");

/// The end of a log, where the latest progress is.
fn recent(log: &str) -> &str {
    let mut from = log.len().saturating_sub(4000);
    while !log.is_char_boundary(from) {
        from += 1;
    }
    &log[from..]
}
/// ffmpeg: the time it got to.
fn ffmpeg_at(tail: &str) -> Option<f64> {
    FF_TIME.captures_iter(tail).last().map(|c| clock(&c[1], &c[2], &c[3])).or_else(|| {
        FF_OUT_US.captures_iter(tail).last().and_then(|c| c[1].parse::<f64>().ok()).map(|us| us / 1e6)
    })
}

/// Progress read from a program's log: (0…1 when known, a short description).
pub fn parse_progress(log: &str, args: &[String]) -> Option<(Option<f64>, String)> {
    let tail = recent(log);
    // ffmpeg: the time it got to, of the input's length (or of -t)
    if let Some(at) = ffmpeg_at(tail) {
        let limit = arg_after(args, "-t").and_then(|t| duration_arg(&t));
        let total = limit.or_else(|| FF_DUR.captures(log).map(|c| clock(&c[1], &c[2], &c[3])));
        let frame = FF_FRAME.captures_iter(tail).last().map(|c| c[1].to_string());
        let speed = FF_SPEED.captures_iter(tail).last().map(|c| format!(" · {}x", &c[1])).unwrap_or_default();
        let p = total.filter(|t| *t > 0.0).map(|t| (at / t).clamp(0.0, 1.0));
        let of = total.map(|t| format!(" of {}", hms(t))).unwrap_or_default();
        let fr = frame.map(|f| format!("frame {f} · ")).unwrap_or_default();
        return Some((p, format!("{fr}{}{of}{speed}", hms(at))));
    }
    // Blender: the frame of the range, and the samples of that frame
    if let Some(c) = BL_FRA.captures_iter(tail).last() {
        let frame: i64 = c[1].parse().unwrap_or(0);
        let sample = BL_SAMPLE.captures_iter(tail).last().and_then(|c| Some((c[1].parse::<f64>().ok()?, c[2].parse::<f64>().ok()?)));
        let range = blender_range(args).or_else(|| BL_RANGE.captures(log).and_then(|c| Some((c[1].parse().ok()?, c[2].parse().ok()?))));
        let within = sample.map_or(0.0, |(a, b)| if b > 0.0 { a / b } else { 0.0 });
        let p = match range {
            Some((s, e)) if e >= s => Some((((frame - s) as f64 + within) / (e - s + 1) as f64).clamp(0.0, 1.0)),
            _ => sample.map(|_| within),
        };
        let of = range.map(|(_, e)| format!(" of {e}")).unwrap_or_default();
        let smp = sample.map(|(a, b)| format!(" · sample {a}/{b}")).unwrap_or_default();
        return Some((p, format!("frame {frame}{of}{smp}")));
    }
    // anything that prints a percentage
    let pct = PCT.captures_iter(tail).last().and_then(|c| c[1].parse::<f64>().ok()).filter(|p| *p <= 100.0)?;
    Some((Some(pct / 100.0), format!("{pct:.0}%")))
}

fn arg_after(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}
fn duration_arg(t: &str) -> Option<f64> {
    let p: Vec<&str> = t.split(':').collect();
    match p.as_slice() {
        [s] => s.parse().ok(),
        [m, s] => Some(clock("0", m, s)),
        [h, m, s] => Some(clock(h, m, s)),
        _ => None,
    }
}
/// The frames a Blender command line renders: -s/-e with -a, or -f.
fn blender_range(args: &[String]) -> Option<(i64, i64)> {
    let num = |f: &str| arg_after(args, f).and_then(|x| x.parse::<i64>().ok());
    if let Some(f) = num("-f").or_else(|| num("--render-frame")) {
        return Some((f, f));
    }
    match (num("-s").or_else(|| num("--frame-start")), num("-e").or_else(|| num("--frame-end"))) {
        (Some(s), Some(e)) => Some((s, e)),
        _ => None,
    }
}

/// The last part of a file (at most `n` bytes), from a whole line on.
pub fn tail(path: &Path, n: u64) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(n))).ok()?;
    let mut b = vec![];
    f.take(n).read_to_end(&mut b).ok()?;
    let t = String::from_utf8_lossy(&b).replace('\r', "\n");
    let t = if len > n { t.split_once('\n').map_or(t.as_str(), |x| x.1).to_string() } else { t };
    Some(t)
}
fn head(path: &Path, n: u64) -> String {
    let mut b = vec![];
    if let Ok(f) = fs::File::open(path) {
        let _ = f.take(n).read_to_end(&mut b);
    }
    String::from_utf8_lossy(&b).into_owned()
}

/// Progress of a background command from its output file: (the end of the output, progress).
pub fn output_progress(path: &Path) -> Option<(String, Option<Value>)> {
    let t = tail(path, 6000)?;
    let all = format!("{}\n{t}", head(path, 6000));
    let p = parse_progress(&all, &[]).map(|(p, text)| json!({ "value": p, "text": text }));
    Some((crate::steps::clip(&t, 0, 3000), p))
}

struct Proc {
    pid: u32,
    ppid: u32,
    name: String,
    /// clock ticks since boot
    start: u64,
    cpu: u64,
}

fn read_proc(pid: u32) -> Option<Proc> {
    let s = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (l, r) = (s.find('(')?, s.rfind(')')?);
    let name = s[l + 1..r].to_string();
    let f: Vec<&str> = s[r + 2..].split(' ').collect();
    let n = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    // after the name: state(0) ppid(1) … utime(11) stime(12) … starttime(19)
    Some(Proc { pid, ppid: n(1) as u32, name, start: n(19), cpu: n(11) + n(12) })
}
fn all_procs() -> Vec<Proc> {
    fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()).filter_map(read_proc).collect()
}
fn cmdline(pid: u32) -> Vec<String> {
    fs::read(format!("/proc/{pid}/cmdline"))
        .map(|b| b.split(|c| *c == 0).filter(|x| !x.is_empty()).map(|x| String::from_utf8_lossy(x).into_owned()).collect())
        .unwrap_or_default()
}
fn ticks() -> f64 {
    // SAFETY: plain libc query
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if t > 0 { t as f64 } else { 100.0 }
}
fn boot_ms() -> i64 {
    static BOOT: LazyLock<i64> = LazyLock::new(|| {
        fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|s| s.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse::<i64>().ok()))
            .unwrap_or(0)
            * 1000
    });
    *BOOT
}

/// A log the program writes to: its output or errors going to a file, or its copy in the progress folder.
fn log_of(pid: u32) -> Option<PathBuf> {
    let own = progress_dir().join(format!("{pid}.log"));
    if own.is_file() {
        return Some(own);
    }
    [2, 1].into_iter().find_map(|fd| {
        let p = fs::read_link(format!("/proc/{pid}/fd/{fd}")).ok()?;
        (p.is_absolute() && p.is_file()).then_some(p)
    })
}

/// ffmpeg reading files given with -i: how far into them it got.
fn read_position(pid: u32, args: &[String]) -> Option<f64> {
    let inputs: Vec<PathBuf> = args.windows(2).filter(|w| w[0] == "-i").filter_map(|w| fs::canonicalize(&w[1]).ok()).collect();
    if inputs.is_empty() {
        return None;
    }
    let mut best: Option<f64> = None;
    for e in fs::read_dir(format!("/proc/{pid}/fd")).ok()?.flatten() {
        let Ok(target) = fs::read_link(e.path()) else { continue };
        if !inputs.contains(&target) {
            continue;
        }
        let size = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        let info = fs::read_to_string(format!("/proc/{pid}/fdinfo/{}", e.file_name().to_string_lossy())).unwrap_or_default();
        let pos = info.lines().find_map(|l| l.strip_prefix("pos:")?.trim().parse::<u64>().ok()).unwrap_or(0);
        if size > 0 {
            let p = pos as f64 / size as f64;
            best = Some(best.map_or(p, |b: f64| b.min(p)));
        }
    }
    best
}

// ---------------------------------------------------------------- pictures of what is being made
const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "exr", "tif", "tiff", "bmp", "tga"];
const VIDEOS: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v", "mxf", "ts", "mpg", "gif"];
/// A new picture is made at most this often per program.
const SHOT_EVERY: Duration = Duration::from_millis(2500);

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
fn is_picture(p: &Path) -> bool {
    PICTURES.contains(&ext(p).as_str())
}
fn modified(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).ok().filter(|m| m.is_file() && m.len() > 0)?.modified().ok()
}
fn ms(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// What a picture is made from.
#[derive(Debug, PartialEq)]
enum Source {
    Picture(PathBuf),
    /// a video, and the time in it (seconds)
    Video(PathBuf, f64),
}

/// `frames/%04d.png` or `frames/####.png` with the number filled in.
fn numbered(pattern: &str, n: i64) -> Option<String> {
    static PRINTF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"%(0?)(\d*)d").unwrap());
    static HASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#+").unwrap());
    if let Some(c) = PRINTF.captures(pattern) {
        let width: usize = c[2].parse().unwrap_or(0);
        let num = if c[1].is_empty() { n.to_string() } else { format!("{n:0width$}") };
        return Some(pattern.replacen(&c[0], &num, 1));
    }
    let m = HASHES.find_iter(pattern).last()?;
    Some(format!("{}{n:0w$}{}", &pattern[..m.start()], &pattern[m.end()..], w = m.len()))
}

/// The newest finished picture in the folders a command line names (and the program's own), written since
/// the program started.
fn newest_picture(dirs: &[PathBuf], since: SystemTime) -> Option<PathBuf> {
    let settled = SystemTime::now() - Duration::from_millis(700);
    let mut best: Option<(SystemTime, PathBuf)> = None;
    let mut left = 4000;
    let mut look = |dir: &Path, deeper: bool, left: &mut i32| {
        let mut subs = vec![];
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            *left -= 1;
            if *left < 0 {
                break;
            }
            let p = e.path();
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            match e.file_type() {
                Ok(t) if t.is_dir() && deeper && !hidden && e.file_name() != "node_modules" => subs.push(p),
                Ok(t) if t.is_file() && is_picture(&p) => {
                    if let Some(m) = modified(&p).filter(|m| *m >= since && *m <= settled) {
                        if best.as_ref().is_none_or(|b| m > b.0) {
                            best = Some((m, p));
                        }
                    }
                }
                _ => {}
            }
        }
        subs
    };
    for d in dirs {
        for sub in look(d, true, &mut left) {
            look(&sub, false, &mut left);
        }
    }
    best.map(|b| b.1)
}

/// What shows the work of the program `pid` best right now.
fn source_of(pid: u32, name: &str, args: &[String], log: Option<&str>, started: SystemTime) -> Option<Source> {
    let cwd = fs::read_link(format!("/proc/{pid}/cwd")).unwrap_or_default();
    let abs = |p: &str| if Path::new(p).is_absolute() { PathBuf::from(p) } else { cwd.join(p) };
    let tail = log.map(recent).unwrap_or("");
    // the last picture it says it saved (Blender)
    if let Some(p) = SAVED.captures_iter(tail).last().map(|c| abs(&c[1])).filter(|p| is_picture(p) && modified(p).is_some()) {
        return Some(Source::Picture(p));
    }
    if name == "ffmpeg" {
        let inputs: Vec<&String> = args.windows(2).filter(|w| w[0] == "-i").map(|w| &w[1]).collect();
        let frame = FF_FRAME.captures_iter(tail).last().and_then(|c| c[1].parse::<i64>().ok());
        for i in inputs {
            let p = abs(i);
            // frames going into a film: the one it is at
            if let (true, Some(f)) = (is_picture(&p) && (i.contains('%') || i.contains('#')), frame) {
                let first = arg_after(args, "-start_number").and_then(|n| n.parse::<i64>().ok());
                let found = first.map_or(vec![f, f + 1], |s| vec![s + f - 1, s + f]).into_iter().rev().find_map(|n| {
                    numbered(&p.to_string_lossy(), n.max(0)).map(PathBuf::from).filter(|p| modified(p).is_some())
                });
                if let Some(p) = found {
                    return Some(Source::Picture(p));
                }
            } else if VIDEOS.contains(&ext(&p).as_str()) && p.is_file() {
                if let Some(at) = ffmpeg_at(tail) {
                    let from = arg_after(args, "-ss").and_then(|t| duration_arg(&t)).unwrap_or(0.0);
                    return Some(Source::Video(p, from + at));
                }
            }
        }
    }
    // otherwise the newest picture where it works
    let mut dirs: Vec<PathBuf> = vec![];
    let mut add = |d: PathBuf| {
        if d.is_dir() && !dirs.contains(&d) && d != Path::new("/") {
            dirs.push(d);
        }
    };
    for a in args.iter().skip(1).filter(|a| !a.starts_with('-') && a.contains('/')) {
        let p = abs(a);
        if p.is_dir() {
            add(p);
        } else if let Some(parent) = p.parent().filter(|_| is_picture(&p) || a.contains('#') || a.contains('%')) {
            add(parent.to_path_buf());
        }
    }
    add(cwd.clone());
    newest_picture(&dirs, started).map(Source::Picture)
}

struct Shot {
    owner: Owner,
    /// what the picture was made from, to tell when a new one is due
    made_from: String,
    at: Instant,
    /// the file the app gets, and its version
    file: Option<(PathBuf, i64)>,
    name: String,
}
static SHOTS: LazyLock<Mutex<HashMap<u32, Shot>>> = LazyLock::new(Default::default);

fn shot_path(pid: u32) -> PathBuf {
    progress_dir().join(format!("preview-{pid}.jpg"))
}

/// Makes a small JPEG of the source with ffmpeg; false when that didn't work (no ffmpeg, a half-written file).
fn make_shot(src: &Source, out: &Path) -> bool {
    let tmp = out.with_extension("part.jpg");
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-nostdin", "-y"]);
    match src {
        Source::Video(p, at) => c.args(["-ss", &format!("{at:.2}")]).arg("-i").arg(p),
        // EXR is linear light: show it as the eye expects
        Source::Picture(p) if ext(p) == "exr" => c.args(["-apply_trc", "iec61966_2_1"]).arg("-i").arg(p),
        Source::Picture(p) => c.arg("-i").arg(p),
    };
    c.args(["-frames:v", "1", "-vf", "scale='min(960,iw)':-2", "-q:v", "4", "-f", "image2", "-update", "1"]).arg(&tmp);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // not one of the agents' programs
    for k in ["AGENT_HUB_USER", "AGENT_HUB_SELF", "AGENT_HUB_PROJECT"] {
        c.env_remove(k);
    }
    let Ok(mut child) = c.spawn() else { return false };
    let t0 = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.success(),
            Ok(None) if t0.elapsed() < Duration::from_secs(8) => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let ok = ok && fs::metadata(&tmp).is_ok_and(|m| m.len() > 0) && fs::rename(&tmp, out).is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
    }
    ok
}

/// The picture of the program `pid` for the app: {v, name}. A new one is made when what it shows changed.
fn shot(pid: u32, owner: &Owner, src: Option<Source>) -> Option<Value> {
    let mut shots = crate::js::lock(&SHOTS);
    let now = Instant::now();
    if let Some(src) = src {
        let (made_from, name) = match &src {
            Source::Picture(p) => (format!("{}|{}", p.display(), modified(p).map_or(0, ms)), p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            // a new picture every two seconds of film
            Source::Video(p, at) => (format!("{}|{}", p.display(), (at / 2.0) as i64), format!("{} at {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), hms(*at))),
        };
        let old = shots.get(&pid);
        let due = old.is_none_or(|s| s.made_from != made_from && now.duration_since(s.at) >= SHOT_EVERY);
        if due {
            let out = shot_path(pid);
            let file = if make_shot(&src, &out) {
                Some((out.clone(), modified(&out).map_or(0, ms)))
            } else {
                // without ffmpeg the app gets the picture itself, when it can show it
                match &src {
                    Source::Picture(p) if ["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext(p).as_str()) && fs::metadata(p).is_ok_and(|m| m.len() < 40 << 20) && !on_path("ffmpeg") => {
                        Some((p.clone(), modified(p).map_or(0, ms)))
                    }
                    _ => old.and_then(|s| s.file.clone()),
                }
            };
            let name = if file.is_some() { name } else { old.map(|s| s.name.clone()).unwrap_or_default() };
            shots.insert(pid, Shot { owner: owner.clone(), made_from, at: now, file, name });
        }
    }
    let s = shots.get(&pid)?;
    let (_, v) = s.file.as_ref()?;
    Some(json!({ "v": v, "name": s.name }))
}

fn on_path(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// The picture of what the program `pid` is making, when it works for `user`.
pub fn preview_file(pid: u32, user: &str) -> Option<PathBuf> {
    let shots = crate::js::lock(&SHOTS);
    let s = shots.get(&pid).filter(|s| s.owner.0 == user)?;
    s.file.as_ref().map(|f| f.0.clone())
}

/// The chat a detached program works for, from the settings every agent's programs inherit.
fn owner_of(pid: u32) -> Option<Owner> {
    let env = fs::read(format!("/proc/{pid}/environ")).ok()?;
    let get = |k: &str| {
        env.split(|c| *c == 0).find_map(|kv| std::str::from_utf8(kv).ok()?.strip_prefix(k)?.strip_prefix('=').map(String::from)).filter(|v| !v.is_empty())
    };
    let project = get("AGENT_HUB_PROJECT").unwrap_or_else(|| crate::projects::PERSONAL_ID.into());
    Some((get("AGENT_HUB_USER")?, project, get("AGENT_HUB_SELF")?))
}

/// The renders and encodes of every chat, with what is known of their progress: those running under a chat's
/// CLI (`roots`), and those detached from it. Every chat in `roots` is in the result, also with nothing running.
pub fn scan(roots: &[(Owner, u32)]) -> Vec<(Owner, Vec<Value>)> {
    static CPU: LazyLock<Mutex<HashMap<u32, (u64, Instant)>>> = LazyLock::new(Default::default);
    let procs = all_procs();
    let mut kids: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, p) in procs.iter().enumerate() {
        kids.entry(p.ppid).or_default().push(i);
    }
    // pid → the chat whose CLI it runs under
    let mut under: HashMap<u32, usize> = HashMap::new();
    for (ri, (_, root)) in roots.iter().enumerate().filter(|(_, r)| r.1 > 1) {
        let mut stack = vec![*root];
        while let Some(pid) = stack.pop() {
            for &i in kids.get(&pid).map(Vec::as_slice).unwrap_or(&[]) {
                if under.insert(procs[i].pid, ri).is_none() {
                    stack.push(procs[i].pid);
                }
            }
        }
    }
    let mut out: Vec<(Owner, Vec<Value>)> = roots.iter().map(|(k, _)| (k.clone(), vec![])).collect();
    let tck = ticks();
    let mut cpu = crate::js::lock(&CPU);
    let now = Instant::now();
    for p in &procs {
        let args = cmdline(p.pid);
        let exe = args.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
        let name = if RENDERERS.contains(&p.name.as_str()) { p.name.clone() } else if RENDERERS.contains(&exe.as_str()) { exe } else { continue };
        let owner = match under.get(&p.pid) {
            Some(ri) => roots[*ri].0.clone(),
            None => match owner_of(p.pid) {
                Some(o) => o,
                None => continue,
            },
        };
        let started = boot_ms() + (p.start as f64 / tck * 1000.0) as i64;
        // CPU use since the last look, 100 = one core
        let load = cpu.get(&p.pid).map(|(c, at)| {
            let secs = now.duration_since(*at).as_secs_f64();
            if secs > 0.0 { (p.cpu.saturating_sub(*c) as f64 / tck / secs * 100.0).round() } else { 0.0 }
        });
        cpu.insert(p.pid, (p.cpu, now));
        let log = log_of(p.pid).and_then(|l| Some(format!("{}\n{}", head(&l, 8000), tail(&l, 6000)?)));
        let progress = match log.as_deref().and_then(|l| parse_progress(l, &args)) {
            Some((value, text)) => json!({ "value": value, "text": text }),
            None => match read_position(p.pid, &args) {
                Some(r) => json!({ "value": r, "text": format!("{:.0}% of the input read", r * 100.0) }),
                None => Value::Null,
            },
        };
        let since = SystemTime::UNIX_EPOCH + Duration::from_millis(started.max(0) as u64);
        let preview = shot(p.pid, &owner, source_of(p.pid, &name, &args, log.as_deref(), since));
        let shown: Vec<String> = args.iter().take(40).cloned().collect();
        let v = json!({
            "pid": p.pid,
            "name": name,
            "command": crate::steps::clip(&shown.join(" "), 400, 0),
            "startedAt": started,
            "cpu": load,
            "progress": progress,
            "preview": preview,
        });
        match out.iter_mut().find(|o| o.0 == owner) {
            Some(o) => o.1.push(v),
            None => out.push((owner, vec![v])),
        }
    }
    cpu.retain(|pid, _| procs.iter().any(|p| p.pid == *pid));
    // pictures of programs that ended go away with them
    crate::js::lock(&SHOTS).retain(|pid, _| {
        let alive = procs.iter().any(|p| p.pid == *pid);
        if !alive {
            let _ = fs::remove_file(shot_path(*pid));
        }
        alive
    });
    for o in &mut out {
        o.1.sort_by_key(|v| v["startedAt"].as_i64());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    #[test]
    fn ffmpeg_progress() {
        let log = "  Duration: 00:01:40.00, start: 0\nframe=  250 fps= 50 q=28.0 size=1024kB time=00:00:10.00 bitrate=1 speed=2.0x\rframe=  500 fps=50 time=00:00:20.00 speed=2.1x";
        let (p, t) = parse_progress(log, &[]).unwrap();
        assert_eq!(p, Some(0.2));
        assert_eq!(t, "frame 500 · 0:20 of 1:40 · 2.1x");
        let (p, _) = parse_progress("time=00:00:05.00", &a("ffmpeg -i x -t 10 y")).unwrap();
        assert_eq!(p, Some(0.5));
    }

    #[test]
    fn blender_progress() {
        let log = "Fra:3 Mem:10M | Time:00:01.00 | Rendering 32 / 64 samples";
        let (p, t) = parse_progress(log, &a("blender -b x.blend -s 1 -e 4 -a")).unwrap();
        assert_eq!(p, Some((2.0 + 0.5) / 4.0));
        assert_eq!(t, "frame 3 of 4 · sample 32/64");
        assert!(parse_progress("nothing here", &[]).is_none());
        assert_eq!(parse_progress("done 45%", &[]).unwrap().0, Some(0.45));
    }

    #[test]
    fn scans_own_children() {
        let mut c = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        // sleep is no renderer: nothing to show, and no error
        let me = ("ann".to_string(), "p".to_string(), "claude".to_string());
        let found = scan(&[(me.clone(), std::process::id())]);
        // the chat is there; (another test's ffmpeg may run under this process too)
        assert!(found.iter().any(|o| o.0 == me && o.1.iter().all(|p| p["name"] != "sleep")));
        let _ = c.kill();
        let _ = c.wait();
    }

    #[test]
    fn detached_encode_gets_a_picture() {
        if !on_path("ffmpeg") {
            return;
        }
        let d = std::env::temp_dir().join(format!("hub-encode-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        // a real encode, started as `job start` would: not under any chat's CLI, with the agent's settings
        let mut c = Command::new("setsid")
            .args(["ffmpeg", "-v", "error", "-nostdin", "-y", "-re", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25", "-t", "20"])
            .arg(d.join("out.mp4"))
            .env("AGENT_HUB_USER", "ann")
            .env("AGENT_HUB_PROJECT", "p9")
            .env("AGENT_HUB_SELF", "claude")
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        let found = scan(&[]);
        let _ = c.kill();
        let _ = c.wait();
        let _ = fs::remove_dir_all(&d);
        let mine = found.iter().find(|o| o.0 == ("ann".into(), "p9".into(), "claude".into())).expect("the encode, by its settings");
        assert_eq!(mine.1[0]["name"], "ffmpeg");
    }

    #[test]
    fn makes_small_jpegs() {
        if !on_path("ffmpeg") {
            return;
        }
        let d = std::env::temp_dir().join(format!("hub-shot-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        let (png, mp4) = (d.join("f.png"), d.join("v.mp4"));
        let make = |args: &[&str]| assert!(Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi"]).args(args).status().unwrap().success());
        make(&["-i", "testsrc2=size=1920x1080", "-frames:v", "1", png.to_str().unwrap()]);
        make(&["-i", "testsrc2=size=640x360:rate=25", "-t", "3", mp4.to_str().unwrap()]);
        for (src, out) in [(Source::Picture(png), d.join("a.jpg")), (Source::Video(mp4, 1.5), d.join("b.jpg"))] {
            assert!(make_shot(&src, &out), "{src:?}");
            let b = fs::read(&out).unwrap();
            assert_eq!(&b[..2], &[0xFF, 0xD8]);
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn numbered_frames() {
        assert_eq!(numbered("out/f_%04d.png", 12).unwrap(), "out/f_0012.png");
        assert_eq!(numbered("out/f_%d.png", 12).unwrap(), "out/f_12.png");
        assert_eq!(numbered("out/####.png", 7).unwrap(), "out/0007.png");
        assert!(numbered("out/a.png", 7).is_none());
    }

    #[test]
    fn picture_of_a_render() {
        let d = std::env::temp_dir().join(format!("hub-monitor-{}", std::process::id()));
        let _ = fs::create_dir_all(d.join("frames"));
        let old = SystemTime::now() - Duration::from_secs(5);
        let frame = |n: &str| {
            let p = d.join("frames").join(n);
            fs::write(&p, b"x").unwrap();
            fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(old).unwrap();
            p
        };
        let (one, two) = (frame("0001.png"), frame("0002.png"));
        let since = old - Duration::from_secs(60);
        // what Blender says it saved wins
        let log = format!("Fra:1 Mem:1M\nSaved: '{}'\nFra:2 Mem:1M", one.display());
        let args = a(&format!("blender -b x.blend -o {}/frames/#### -a", d.display()));
        assert_eq!(source_of(std::process::id(), "blender", &args, Some(&log), since), Some(Source::Picture(one)));
        // without a log: the newest picture in the folder it writes to
        fs::OpenOptions::new().write(true).open(&two).unwrap().set_modified(old + Duration::from_secs(1)).unwrap();
        assert_eq!(source_of(std::process::id(), "blender", &args, None, since), Some(Source::Picture(two.clone())));
        // frames going into a film: the one ffmpeg is at
        let args = a(&format!("ffmpeg -i {}/frames/%04d.png out.mp4", d.display()));
        assert_eq!(source_of(std::process::id(), "ffmpeg", &args, Some("frame=    2 fps=1 time=00:00:00.04"), since), Some(Source::Picture(two)));
        let _ = fs::remove_dir_all(&d);
    }
}
