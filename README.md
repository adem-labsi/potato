# Agent Hub

A self-hosted hub that drives coding-agent CLIs (Claude Code, OpenCode and Freebuff) from one chat box,
bundled with the ArtCraft apps for documents, video and design, plus a shared headless Blender MCP server.
The server is written in Rust and runs in podman; you use it through a Qt desktop app.

## Features

- **Agents:** Claude Code (master) and OpenCode · DeepSeek (free), plus Freebuff (slave, default model
  `deepseek/deepseek-v4-flash-fast`). An admin connects them (**Log in with Claude**, **Test connection**,
  **Log in with Freebuff**) before they can be enabled.
- **More Claude accounts:** **Add a Claude account** (under the agent list) adds another Claude Code agent
  signed in to an account of its own (its login lives in `~/.claude/accounts/<id>` in the Claude volume).
  Each has its own limits: in team mode the leader shares work out among all of them, and when one reaches
  its limit the next takes over the chat.
- **Renders you can watch:** the activity panel shows every render or encode an agent started (also ones
  detached with `job start`) with its progress and a picture of the frame it is at.
- **Work you can edit by hand:** agents keep every piece of work in the file of the app made for it (`.blend`,
  FilmCraft `.fcproj`, EffectCraft `.ecproj`, SoundCraft `.scraft`, `.psd`, `.svg`, `.docx`…), change those
  files instead of rebuilding them from scripts, and keep the same folders in every project: `sources/` (those
  files, with every image, clip and sound they use in `sources/media/` by relative path, so the folder opens
  complete after a download), `out/` (deliverables), `scripts/` (code), `work/` (frames and tests) and
  `backups/`. `bx.save_scene()` gathers a scene's media; `skills/project-workflow/scripts/sources_check.py`
  finds missing or outside media in any sources folder and `--fix` copies it in.
- **Jobs that report back:** when a `job start` job ends and its agent hasn't looked, the hub tells the agent
  in its chat, so it carries on without being asked to check.
- **Projects:** each project is a private git sandbox in the user's folder (`users/<name>/projects/<slug>`)
  with files, branches, commits, diffs, pull, and a project-scoped file browser. Every project sandbox gets
  the **same single hub connection**: the `agent-hub` CLI and per-run token for the agent-to-agent relay,
  the shared MCP servers and the shared skills. Create a new git repository or clone an existing repo. A new
  repository starts with an `AGENTS.md` (and a `CLAUDE.md` that includes it) from the project-workflow
  template, so every agent keeps the same notes from the first message.
- **Shared MCP servers** (same for every agent, in every sandbox): **Blender** (headless `blender-mcp`
  with `blender_run_python`, `blender_run_script`, `blender_render`, `blender_version`), every installed
  **ArtCraft** app, and connected online services (OpenArt, Magnific). All 12 ArtCraft apps are enabled by
  default.
- **Shared skills** (same for every agent and project sandbox):
  - `project-workflow`: how the best productions were run (notes every agent reads, brief checklist, the
    user's corrections as dated rules, versions and backups, test before long runs, QA before "done", team
    split), with templates and `brief_text.py` for docx/pptx/pdf/xlsx briefs.
  - `film-pipeline`: tested scripts for video work: beat grid, voice-over alignment (Whisper), mix to -14 LUFS,
    restartable GPU frame renders, HTML titles rendered in Chromium, NVENC encodes, frame and film QA.
  - `arabic-text`: correct Arabic in titles, images and Blender (shaping, fonts, coverage checks).
  - `toolbox`: what is installed and how to add more without downloading it twice.
  - `tenex-collage-edit`, `tenex-liquid-glass-edit`, `tenex-retro-desktop-edit`, `caveman`,
    `claude-motion-prompts` and `blender-learning` (with `bx.py` helpers, notes and scripts).
- **Toolbox in every sandbox** (nothing to download per project): Python 3.13 with numpy, scipy, Pillow
  (Arabic shaping), OpenCV, librosa, faster-whisper, document and font libraries, yt-dlp; uv; Node.js with
  puppeteer-core and Chromium; ffmpeg/ffprobe with NVENC, ImageMagick, sox, poppler; Arabic and display
  fonts (`fonts/`). Downloads agents still need (pip/uv/npm packages, Whisper and other models, extra
  programs) go to a cache volume shared by every project (`/cache`). `job` runs long commands detached with a
  log and exit code; `gpu-run` lets one heavy GPU job run at a time across all projects.
- **Order and failover:** the agent order sets priority (Master, 2nd, …). A message goes to the first agent
  that is enabled, connected and not rate-limited. If that agent hits a limit, the message moves to the next one.
- **Team mode** (on by default, admin switch in the Agents panel): every message is led by the first
  agent in the order. It splits the work, hands a part to every other available agent in parallel
  (`agent-hub send --no-wait` / `agent-hub wait`), checks and combines the results, and says who did what.
  Nobody has to ask the agents to work together.
- **Live progress:** each reply shows its steps (tool calls, renders, messages between agents) with timings.
  There's a **Stop** button, and the status bar shows what every agent is doing.
- **Accounts:** an admin manages users. Each user has their own chats and a private folder.
  Only admins change agent setup, apps and online services.
- **Files:**
  - `/users/<name>`: private to that user. Agents save their work here, and chat attachments go to `uploads/`.
  - `/shared`: visible to every user.
  - `/scratchpad/<name>/<agent>`: each agent's temporary files (its `TMPDIR`).
  - Files the agents create appear in the chat with view, download and open-in-app links.
  - The Files page downloads single files or whole folders (with everything in them) to Downloads.
- **Agent ↔ agent:** agents run `agent-hub send <id> "msg"` / `agent-hub list` to work together. A
  per-run token limits this to the user they work for.
- **ArtCraft apps & Blender** (latest stable releases, checksum-verified; fetched by the first build and
  by `UPDATE=1`, kept as they are by every other rebuild):
  - Agents use each app's headless MCP server, limited to the user's folder (plus `/shared` for apps
    that allow two roots).
  - People open the WebAssembly builds under **Apps**. Word, Grid, Deck, Pdf, Film and Fig open from
    and save to the hub's folders.
  - Blender is resolved from `https://download.blender.org/release/` (latest stable Linux x64 release,
    SHA-256 verified) and served to all agents through the shared Blender MCP server.
- **Your own browsers:** agents can use Zen, Brave or any Firefox/Chromium browser you have open (tabs,
  reading pages, clicking, typing, screenshots) through the shared `browser` MCP server. No debug port
  or socat: install `browser-extension/` and pair it with your hub account (see its README).
- **Online services:** OpenArt and Magnific remote MCP servers. An admin connects them with OAuth; the hub
  registers itself as the client and refreshes tokens.

## Desktop app

The Qt app is the hub's client. The hub itself serves no pages to open in a browser.

    ./desktop/install.sh      # adds Agent Hub to the desktop and the app menu

The app connects to the hub on this computer unless you tell it otherwise. For another hub (or another port),
enter its address in the server field of the sign-in screen, or start the app with `AGENT_HUB_SERVER`:

    AGENT_HUB_SERVER=https://hub.example.com

## Run locally

    ./run.sh          # build and start the hub on http://localhost:4628

`run.sh` uses the first runtime it finds that works: **podman**, then **docker**, then **nerdctl**. Without
any of them it offers to run **natively**, built with Cargo (needs the Rust toolchain). In that case the agents run directly on
your machine with no sandbox, so it asks first (`ALLOW_NATIVE=1` skips the question). The first build
fetches the latest stable ArtCraft releases and latest stable Blender. A native run can skip them with
`ARTCRAFT=0` / `BLENDER=0`. A rebuild keeps the ArtCraft apps, Blender, agent CLIs and the agents' toolbox it
already has (no downloads; `scripts/keep-versions.sh`); `UPDATE=1` fetches the latest of all four,
`UPDATE=artcraft,blender,cli,tools` only some. Changing `toolbox/requirements.txt` or `toolbox/npm.txt` fetches the
toolbox again on the next build. Force a runtime with
`RUNTIME=podman|docker|nerdctl|native ./run.sh`.

| Runtime | How files you share with the container stay yours |
|---|---|
| podman | `--userns=keep-id` maps the container user to you |
| docker / nerdctl | the container runs as your uid, or as root in rootless mode (that root is you on the host) |
| native | runs as you; data in `./.data` |

Open the desktop app, set its server to that address and sign in as **admin / admin** the first time (or set `ADMIN_PASSWORD` before the first start), then
change the password under your name → Account.

`run.sh` reads optional local settings from `.hub.env` (never committed). Variables you set on the command line
override the file:

    BIND=0.0.0.0                     # listen on the LAN instead of 127.0.0.1 only
    PORT=4628
    ORIGIN=http://192.0.2.10:4628    # the address the app connects to (OAuth callbacks, cookies)
    ADMIN_PASSWORD=change-me         # first account, used only while no accounts exist

| Host (default) | Container | Purpose |
|---|---|---|
| `./users` | `/users` | private folders |
| `./shared` | `/shared` | shared space |
| `./scratchpad` | `/scratchpad` | agents' temp files |
| `./workspace` | `/workspace` | fallback working directory |

State, accounts, chats, OAuth tokens and CLI logins live in podman volumes (`agent-hub-*`, including
`agent-hub-manicode` for Freebuff, `agent-hub-agents` for shared skill links and `agent-hub-cache` for the
downloads every project shares: packages, models, programs, the GPU lock). Project sandboxes live
under `users/<name>/projects/<slug>` and are ordinary git repositories.

## Deploy on Ubuntu

See [DEPLOY.md](DEPLOY.md): `./deploy/install-ubuntu.sh` sets up rootless podman, a systemd (Quadlet)
service and optional Caddy HTTPS.

## Development

| Crate | What |
|---|---|
| `crates/hubd` | the server |
| `crates/tools` | `agent-hub` (the agents' command line), `blender-mcp` (Blender MCP server), `hub-fetch` (verified downloads of ArtCraft, Blender and the agent CLIs) |
| `crates/app` | the Qt desktop app |

    cargo test                      # hubd and tools
    cargo build --release -p hubd -p hub-tools

The server and the app talk over the HTTP API described in [crates/API.md](crates/API.md). The shared agent
skills live in `skills/` and are linked into every agent and sandbox by the hub. The agents' toolbox is
`toolbox/` (Python and npm package lists, `fetch.sh`, the `job` and `gpu-run` commands) and `fonts/`.

## Security notes

- Agents run without permission prompts inside the container, which is their sandbox. The hub enforces
  private chats and folders, but all agents share one system user, so treat users as trusted, or run one
  hub per team.
- Passwords are hashed with scrypt. Sessions are signed, HTTP-only cookies that end when a password changes.
- Freebuff login credentials live in the `agent-hub-manicode` volume; OpenArt/Magnific tokens live in the
  data volume. Keep the hub behind HTTPS (Caddy) or a VPN or SSH tunnel; don't expose port 4628 directly to the internet.
