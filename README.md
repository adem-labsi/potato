# Agent Hub

A self-hosted web app (SvelteKit SSR, adapter-node) that drives coding-agent CLIs (Claude Code, OpenCode
and Freebuff) from one chat box, bundled with the ArtCraft apps for documents, video and design, plus a
shared headless Blender MCP server. It runs in podman.

## Features

- **Agents:** Claude Code (master) and OpenCode · DeepSeek (free), plus Freebuff (slave, default model
  `deepseek/deepseek-v4-flash-fast`). An admin connects them (**Log in with Claude**, **Test connection**,
  **Log in with Freebuff**) before they can be enabled.
- **Projects:** each project is a private git sandbox in the user's folder (`users/<name>/projects/<slug>`)
  with files, branches, commits, diffs, pull, and a project-scoped file browser. Every project sandbox gets
  the **same single hub connection**: the `agent-hub` CLI and per-run token for the agent-to-agent relay,
  the shared MCP servers and the shared skills. Create a new git repository or clone an existing repo.
- **Shared MCP servers** (same for every agent, in every sandbox): **Blender** (headless `blender-mcp.mjs`
  with `blender_run_python`, `blender_run_script`, `blender_render`, `blender_version`), every installed
  **ArtCraft** app, and connected online services (OpenArt, Magnific). All 12 ArtCraft apps are enabled by
  default.
- **Shared skills** (same for every agent and project sandbox): `tenex-collage-edit`,
  `tenex-liquid-glass-edit`, `tenex-retro-desktop-edit`, `caveman`, `claude-motion-prompts` and
  `blender-learning` (with `bx.py` helpers, notes and scripts).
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
- **Agent ↔ agent:** agents run `agent-hub send <id> "msg"` / `agent-hub list` to work together. A
  per-run token limits this to the user they work for.
- **ArtCraft apps & Blender** (latest stable releases, resolved on every build/update and
  checksum-verified; only downloaded assets are cached, version resolution is never skipped):
  - Agents use each app's headless MCP server, limited to the user's folder (plus `/shared` for apps
    that allow two roots).
  - People open the WebAssembly builds under **Apps**. Word, Grid, Deck, Pdf, Film and Fig open from
    and save to the hub's folders.
  - Blender is resolved from `https://download.blender.org/release/` (latest stable Linux x64 release,
    SHA-256 verified) and served to all agents through the shared Blender MCP server.
- **Online services:** OpenArt and Magnific remote MCP servers. An admin connects them with OAuth; the hub
  registers itself as the client and refreshes tokens.

| Page | URL |
|---|---|
| Chats | `/` |
| Projects | `/projects`, `/projects/<id>` |
| Files | `/files` |
| Apps & services | `/apps`, `/apps/<id>?root=me&file=<path>` |
| Users (admin) | `/admin/users` |
| Account | `/account` |

## Run locally

    ./run.sh          # build and start Agent Hub on http://localhost:4628

`run.sh` uses the first runtime it finds that works: **podman**, then **docker**, then **nerdctl**. Without
any of them it offers to run **natively** with Node.js 22+ and pnpm. In that case the agents run directly on
your machine with no sandbox, so it asks first (`ALLOW_NATIVE=1` skips the question). Every build/update
resolves the latest stable ArtCraft releases and latest stable Blender; `ARTCRAFT=0` / `BLENDER=0` skip
them, and `ARTCRAFT_OFFLINE=1` uses the locally cached ArtCraft binaries. Force a runtime with
`RUNTIME=podman|docker|nerdctl|native ./run.sh`.

| Runtime | How files you share with the container stay yours |
|---|---|
| podman | `--userns=keep-id` maps the container user to you |
| docker / nerdctl | the container runs as your uid, or as root in rootless mode (that root is you on the host) |
| native | runs as you; data in `./.data` |

Sign in as **admin / admin** the first time (or set `ADMIN_PASSWORD` before the first start), then
change the password under your name → Account.

`run.sh` reads optional local settings from `.hub.env` (never committed). Variables you set on the command line
override the file:

    BIND=0.0.0.0                     # listen on the LAN instead of 127.0.0.1 only
    PORT=4628
    ORIGIN=http://192.0.2.10:4628    # the URL people use (OAuth callbacks, cookies)
    ADMIN_PASSWORD=change-me         # first account, used only while no accounts exist

| Host (default) | Container | Purpose |
|---|---|---|
| `./users` | `/users` | private folders |
| `./shared` | `/shared` | shared space |
| `./scratchpad` | `/scratchpad` | agents' temp files |
| `./workspace` | `/workspace` | fallback working directory |

State, accounts, chats, OAuth tokens and CLI logins live in podman volumes (`agent-hub-*`, including
`agent-hub-manicode` for Freebuff and `agent-hub-agents` for shared skill links). Project sandboxes live
under `users/<name>/projects/<slug>` and are ordinary git repositories.

## Deploy on Ubuntu

See [DEPLOY.md](DEPLOY.md): `./deploy/install-ubuntu.sh` sets up rootless podman, a systemd (Quadlet)
service and optional Caddy HTTPS.

## Development

    pnpm install
    pnpm dev        # agents/ArtCraft need the container; the UI runs without them
    pnpm check

The UI follows `design-system/agent-hub/MASTER.md` (generated with the UI/UX Pro Max skill), restyled to
match the ArtCraft apps. Tokens live in `src/app.css`. The shared agent skills live in `skills/` and are
linked into every agent/sandbox by the hub. The Claude Code skills used while designing the UI aren't part
of the shared bundle; install them into `.claude/skills/` if you want them:

- UI/UX Pro Max: <https://github.com/nextlevelbuilder/ui-ux-pro-max-skill> (`.claude/skills/ui-ux-pro-max`)
- Hallmark, Design Critique, Design Engineering: <https://github.com/nexu-io/open-design>

## Security notes

- Agents run without permission prompts inside the container, which is their sandbox. The hub enforces
  private chats and folders, but all agents share one system user, so treat users as trusted, or run one
  hub per team.
- Passwords are hashed with scrypt. Sessions are signed, HTTP-only cookies that end when a password changes.
- Freebuff login credentials live in the `agent-hub-manicode` volume; OpenArt/Magnific tokens live in the
  data volume. Keep the hub behind HTTPS (Caddy) or a VPN or SSH tunnel; don't expose port 4628 directly to the internet.
