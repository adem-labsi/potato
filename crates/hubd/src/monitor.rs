//! What the agents' programs are doing: renders and encodes (ffmpeg, Blender, ImageMagick…) found among the
//! processes an agent started, with their progress when it can be told, and the progress written in the output
//! of commands that run in the background.
//!
//! Progress comes from, in order: the program's own log (its output going to a file, as for a background
//! command, or the copy that blender-mcp writes to the progress folder), then how far it has read its input
//! (ffmpeg). Otherwise only its time and CPU use are known.
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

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

/// Progress read from a program's log: (0…1 when known, a short description).
pub fn parse_progress(log: &str, args: &[String]) -> Option<(Option<f64>, String)> {
    re!(FF_TIME, r"(?:^|\s)time=\s*(\d+):(\d+):(\d+(?:\.\d+)?)");
    re!(FF_DUR, r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)");
    re!(FF_FRAME, r"frame=\s*(\d+)");
    re!(FF_SPEED, r"speed=\s*([\d.]+)x");
    re!(FF_OUT_US, r"out_time_(?:us|ms)=(\d+)");
    re!(BL_FRA, r"Fra:\s*(\d+)");
    re!(BL_SAMPLE, r"(?:Sample|Rendering|Path Tracing Sample)\s+(\d+)\s*/\s*(\d+)");
    re!(BL_RANGE, r"(?:Rendering|Render)\s+frames?\s+(\d+)\s*(?:-|to|\.\.)\s*(\d+)");
    re!(PCT, r"(\d{1,3}(?:\.\d+)?)\s?%");
    let mut from = log.len().saturating_sub(4000);
    while !log.is_char_boundary(from) {
        from += 1;
    }
    let tail = &log[from..];
    // ffmpeg: the time it got to, of the input's length (or of -t)
    let at = FF_TIME.captures_iter(tail).last().map(|c| clock(&c[1], &c[2], &c[3])).or_else(|| {
        FF_OUT_US.captures_iter(tail).last().and_then(|c| c[1].parse::<f64>().ok()).map(|us| us / 1e6)
    });
    if let Some(at) = at {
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

/// The renders and encodes running under the process `root` (the agent's CLI), with what is known of their
/// progress.
pub fn scan(root: u32) -> Vec<Value> {
    static CPU: LazyLock<Mutex<HashMap<u32, (u64, Instant)>>> = LazyLock::new(Default::default);
    if root <= 1 {
        return vec![];
    }
    let procs = all_procs();
    let mut kids: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, p) in procs.iter().enumerate() {
        kids.entry(p.ppid).or_default().push(i);
    }
    let mut under = vec![];
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        for &i in kids.get(&pid).map(Vec::as_slice).unwrap_or(&[]) {
            under.push(i);
            stack.push(procs[i].pid);
        }
    }
    let tck = ticks();
    let mut cpu = crate::js::lock(&CPU);
    let now = Instant::now();
    let mut out = vec![];
    for i in under {
        let p = &procs[i];
        let args = cmdline(p.pid);
        let exe = args.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
        let name = if RENDERERS.contains(&p.name.as_str()) { p.name.clone() } else if RENDERERS.contains(&exe.as_str()) { exe } else { continue };
        let started = boot_ms() + (p.start as f64 / tck * 1000.0) as i64;
        // CPU use since the last look, 100 = one core
        let load = cpu.get(&p.pid).map(|(c, at)| {
            let secs = now.duration_since(*at).as_secs_f64();
            if secs > 0.0 { (p.cpu.saturating_sub(*c) as f64 / tck / secs * 100.0).round() } else { 0.0 }
        });
        cpu.insert(p.pid, (p.cpu, now));
        let log = log_of(p.pid);
        let from_log = log.as_ref().and_then(|l| {
            let t = tail(l, 6000)?;
            parse_progress(&format!("{}\n{t}", head(l, 8000)), &args)
        });
        let (value, text) = match from_log {
            Some(x) => x,
            None => match read_position(p.pid, &args) {
                Some(r) => (Some(r), format!("{:.0}% of the input read", r * 100.0)),
                None => (None, String::new()),
            },
        };
        let shown: Vec<String> = args.iter().take(40).cloned().collect();
        out.push(json!({
            "pid": p.pid,
            "name": name,
            "command": crate::steps::clip(&shown.join(" "), 400, 0),
            "startedAt": started,
            "cpu": load,
            "progress": value,
            "text": text,
        }));
    }
    cpu.retain(|pid, _| procs.iter().any(|p| p.pid == *pid));
    out.sort_by_key(|v| v["startedAt"].as_i64());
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
        assert!(scan(std::process::id()).is_empty());
        let _ = c.kill();
        let _ = c.wait();
    }
}
