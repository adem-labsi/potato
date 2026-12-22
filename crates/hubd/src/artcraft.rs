//! The ArtCraft apps bundled in the container, and the MCP configuration handed to agents.
use crate::config::cfg;
use crate::js::*;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub struct ArtApp {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// has a WebAssembly build
    pub web: bool,
    /// the web build speaks the `?host=parent` postMessage bridge
    bridge: bool,
    /// the CLI's MCP takes --automation-read-root / --automation-write-root, and each more than once
    roots: bool,
    multi_root: bool,
    /// extra `mcp` flags after the automation roots
    mcp_extra: &'static [&'static str],
    pub purpose: &'static str,
    /// file extensions it opens, and those it is the default app for
    opens: &'static str,
    primary: &'static str,
}

const DOCS: &str = "Documents";
const AV: &str = "Video & audio";
const DESIGN: &str = "Design & images";

#[rustfmt::skip]
pub const APPS: &[ArtApp] = &[
    ArtApp { id: "wordcraft", name: "WordCraft", group: DOCS, web: true, bridge: true, roots: true, multi_root: false, mcp_extra: &[],
        purpose: "Word processor: write and format documents (.docx, .odt, .rtf, .md), export PDF.",
        opens: "docx doc dotx odt rtf md txt html", primary: "docx doc dotx odt rtf md txt html" },
    ArtApp { id: "gridcraft", name: "GridCraft", group: DOCS, web: true, bridge: true, roots: false, multi_root: false, mcp_extra: &[],
        purpose: "Spreadsheets: tables, formulas, charts (.xlsx, .csv, .ods).",
        opens: "xlsx xlsm xls csv tsv ods", primary: "xlsx xlsm xls csv tsv ods" },
    ArtApp { id: "deckcraft", name: "DeckCraft", group: DOCS, web: true, bridge: true, roots: true, multi_root: true, mcp_extra: &[],
        purpose: "Presentations and slide decks (.pptx), export PDF.",
        opens: "pptx potx ppsx odp deckcraft", primary: "pptx potx ppsx odp deckcraft" },
    ArtApp { id: "pdfcraft", name: "PdfCraft", group: DOCS, web: true, bridge: true, roots: true, multi_root: false, mcp_extra: &["--compact"],
        purpose: "PDF editing: pages, text, forms, comments, OCR, redaction, combine/split.",
        opens: "pdf", primary: "pdf" },
    ArtApp { id: "filmcraft", name: "FilmCraft", group: AV, web: true, bridge: true, roots: false, multi_root: false, mcp_extra: &[],
        purpose: "Video editing: timeline, cuts, color, titles, sound; export MP4 and more.",
        opens: "fcproj mp4 mov mkv webm m4v avi mp3 wav m4a aac flac png jpg jpeg webp", primary: "fcproj mp4 mov mkv webm m4v avi" },
    ArtApp { id: "effectcraft", name: "EffectCraft", group: AV, web: true, bridge: false, roots: true, multi_root: true, mcp_extra: &["--autosave"],
        purpose: "Motion graphics and compositing: animated titles, keyframes, effects; render video.",
        opens: "ecproj mp4 mov webm png jpg jpeg svg", primary: "ecproj" },
    ArtApp { id: "soundcraft", name: "SoundCraft", group: AV, web: true, bridge: false, roots: true, multi_root: true, mcp_extra: &[],
        purpose: "Audio workstation: record, edit and mix tracks, bounce WAV/MP3.",
        opens: "scraft wav mp3 flac ogg m4a aac aif aiff", primary: "scraft wav mp3 flac ogg m4a aac aif aiff" },
    ArtApp { id: "designcraft", name: "DesignCraft", group: DESIGN, web: true, bridge: false, roots: true, multi_root: true, mcp_extra: &[],
        purpose: "Page layout and print design: brochures, posters, magazines; export PDF.",
        opens: "designcraft idml indd pdf", primary: "designcraft idml indd" },
    ArtApp { id: "figcraft", name: "FigCraft", group: DESIGN, web: true, bridge: true, roots: true, multi_root: true, mcp_extra: &[],
        purpose: "Interface design and whiteboards: frames, components, prototypes.",
        opens: "fig figcraft sketch penpot svg", primary: "fig figcraft sketch penpot" },
    ArtApp { id: "photocraft", name: "PhotoCraft", group: DESIGN, web: true, bridge: false, roots: true, multi_root: false, mcp_extra: &[],
        purpose: "Image editing: layers, masks, type, PSD files.",
        opens: "pcraft psd psb png jpg jpeg webp gif bmp tif tiff exr tga", primary: "pcraft psd psb png jpg jpeg webp gif bmp tif tiff exr tga" },
    ArtApp { id: "vectorcraft", name: "VectorCraft", group: DESIGN, web: true, bridge: false, roots: true, multi_root: true, mcp_extra: &[],
        purpose: "Vector illustration: SVG, logos, icons.",
        opens: "svg svgz ai ait eps wmf pdf", primary: "svg svgz ai ait eps wmf" },
    ArtApp { id: "anicraft", name: "AniCraft", group: DESIGN, web: false, bridge: false, roots: true, multi_root: false, mcp_extra: &[],
        purpose: "2D animation: frame-by-frame and tweened animation, export WebP/video. (No browser build: agents only.)",
        opens: "", primary: "" },
];

pub fn by_id(id: &str) -> Option<&'static ArtApp> {
    APPS.iter().find(|a| a.id == id)
}
fn cli_path(id: &str) -> PathBuf {
    cfg().artcraft.join("bin").join(format!("{id}-cli"))
}
pub fn web_dir(id: &str) -> PathBuf {
    cfg().artcraft.join("web").join(id)
}
pub fn icon_path(id: &str) -> PathBuf {
    cfg().artcraft.join("icons").join(format!("{id}.png"))
}

fn icon_for(id: &str) -> Option<String> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<link[^>]*rel="(?:shortcut )?icon"[^>]*>"#).unwrap());
    static HREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)href="([^"]+)""#).unwrap());
    static REMOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z]+:|^//").unwrap());
    if icon_path(id).exists() {
        return Some(format!("/artcraft-icon/{id}"));
    }
    let html = fs::read_to_string(web_dir(id).join("index.html")).ok()?;
    let href = HREF.captures(TAG.find(&html)?.as_str())?.get(1)?.as_str();
    (!REMOTE.is_match(href)).then(|| format!("/artcraft/{id}/{}", href.strip_prefix("./").unwrap_or(href)))
}

pub fn app_status() -> Value {
    let words = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    APPS.iter()
        .map(|a| {
            let mut v = json!({
                "id": a.id, "name": a.name, "group": a.group, "web": a.web, "bridge": a.bridge, "roots": a.roots,
                "purpose": a.purpose, "opens": words(a.opens), "primary": words(a.primary),
                "installed": cli_path(a.id).exists(),
                "webInstalled": a.web && web_dir(a.id).join("index.html").exists(),
                "version": fs::read_to_string(cfg().artcraft.join("bin").join(format!(".{}.version", a.id))).ok().map(|s| s.trim().to_string()),
                "icon": icon_for(a.id),
            });
            if a.multi_root {
                v["multiRoot"] = true.into();
            }
            if !a.mcp_extra.is_empty() {
                v["mcpExtra"] = json!(a.mcp_extra);
            }
            v
        })
        .collect()
}

/// Installed apps among `ids`.
pub fn installed(ids: &[String]) -> Vec<&'static ArtApp> {
    APPS.iter().filter(|a| ids.iter().any(|i| i == a.id) && cli_path(a.id).exists()).collect()
}

pub struct Remote {
    pub id: &'static str,
    pub url: &'static str,
    pub token: String,
}

fn argv(a: &ArtApp, dir: &str) -> Vec<String> {
    let mut v = vec!["mcp".to_string()];
    if a.roots {
        for f in ["--automation-read-root", "--automation-write-root"] {
            v.extend([f.to_string(), dir.to_string()]);
        }
    }
    v.extend(a.mcp_extra.iter().map(|s| s.to_string()));
    v
}

/// Writes the agent's MCP config: the same shared servers for everyone (Blender, every installed ArtCraft
/// app, connected online services), confined to the folder it works in.
pub fn mcp_config_for(key: &str, kind: &str, ids: &[String], cwd: &Path, remote: &[Remote]) -> Res<PathBuf> {
    let io = |e: std::io::Error| format!("Could not write the MCP config: {e}");
    let dir = cfg().data.join("mcp");
    fs::create_dir_all(&dir).map_err(io)?;
    let dir_s = cwd.to_string_lossy().into_owned();
    let path = |p: &Path| p.to_string_lossy().into_owned();
    let blender = cfg().blender_mcp.as_deref().map(|b| {
        let env = json!({
            "BLENDER_MCP_ROOTS": dir_s,
            "AGENT_HUB_CWD": dir_s,
            "BLENDER_LEARNING_HOME": path(&cfg().skills.join("blender-learning")),
            "AGENT_HUB_PROGRESS": path(&crate::monitor::progress_dir()),
        });
        (path(b), env)
    });
    let auth = |r: &Remote| json!({ "Authorization": format!("Bearer {}", r.token) });
    let mut servers = Map::new();
    let opencode = kind == "opencode";
    for a in installed(ids) {
        let cmd = path(&cli_path(a.id));
        let args = argv(a, &dir_s);
        let v = match kind {
            "opencode" => json!({ "type": "local", "command": (std::iter::once(cmd).chain(args).collect::<Vec<_>>()), "enabled": true }),
            "claude" => json!({ "type": "stdio", "command": cmd, "args": args }),
            _ => json!({ "type": "stdio", "command": cmd, "args": args, "env": {} }),
        };
        servers.insert(a.id.into(), v);
    }
    if let Some((cmd, env)) = blender {
        let v = if opencode {
            json!({ "type": "local", "command": [cmd], "environment": env, "enabled": true })
        } else {
            json!({ "type": "stdio", "command": cmd, "args": [], "env": env })
        };
        servers.insert("blender".into(), v);
    }
    if let Some(b) = cfg().browser_mcp.as_deref() {
        // it finds the hub through the run's AGENT_HUB_URL / AGENT_HUB_TOKEN, which it inherits
        let env = json!({ "AGENT_HUB_CWD": dir_s });
        let v = if opencode {
            json!({ "type": "local", "command": [path(b)], "environment": env, "enabled": true })
        } else {
            json!({ "type": "stdio", "command": path(b), "args": [], "env": env })
        };
        servers.insert("browser".into(), v);
    }
    for r in remote {
        let v = match kind {
            "opencode" => json!({ "type": "remote", "url": r.url, "headers": auth(r), "oauth": false, "enabled": true }),
            "claude" => json!({ "type": "http", "url": r.url, "headers": auth(r) }),
            _ => json!({ "type": "http", "url": r.url, "params": {}, "headers": auth(r) }),
        };
        servers.insert(r.id.into(), v);
    }
    let body = if opencode {
        json!({ "$schema": "https://opencode.ai/config.json", "mcp": servers })
    } else {
        json!({ "mcpServers": servers })
    };
    let body = pretty(&body);
    let file = dir.join(format!("{key}.{kind}.json"));
    write_atomic(&file, &body, 0o600).map_err(io)?;
    if kind == "freebuff" {
        // Freebuff reads <project>/.agents/mcp.json with `--trust-agents`
        let agents = cwd.join(".agents");
        let _ = fs::create_dir_all(&agents).and_then(|_| write_atomic(&agents.join("mcp.json"), &body, 0o600));
    }
    Ok(file)
}
