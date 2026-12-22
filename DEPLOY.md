# Deploying Agent Hub on Ubuntu

Tested target: **Ubuntu 24.04 LTS (x86_64)**, rootless podman 4.9+, systemd Quadlet, optional Caddy for HTTPS.

## Requirements

- Ubuntu 24.04 or newer, **x86_64** (the ArtCraft release binaries are x86_64).
- A normal user with `sudo` (the hub runs rootless as that user, not as root).
- ~10 GB free disk (image ≈ 4 GB including Blender, plus ArtCraft/Blender caches and your files), 4 GB+ RAM.
- Outbound internet: GitHub (ArtCraft releases), download.blender.org (Blender releases), crates.io and Docker Hub (building the server), registry.npmjs.org and codebuff.com (the agent CLIs), Debian mirrors, Anthropic, OpenCode, Freebuff, OpenArt, Magnific.
- Builds and `update` always resolve the latest stable ArtCraft releases and latest stable Blender and agent CLIs (checked against their published SHA-256 or SHA-512; downloaded assets are cached, version resolution is never skipped).
- On your own computer: the Agent Hub desktop app (`./desktop/install.sh`, see [README.md](README.md#desktop-app)). It is the client; the server has no pages for a browser.
- For HTTPS: a DNS name pointing at the server and ports 80/443 open.

## 1. Copy the project to the server

On your machine:

```sh
./deploy/pack.sh                       # → agent-hub.tar.gz (no data or build output)
scp agent-hub.tar.gz user@server:
```

On the server:

```sh
tar xzf agent-hub.tar.gz && cd agent-hub
```

## 2. Install

With a domain (HTTPS through Caddy and Let's Encrypt):

```sh
DOMAIN=hub.example.com ./deploy/install-ubuntu.sh
```

Without a domain (the hub only listens on the server's localhost; reach it through an SSH tunnel):

```sh
./deploy/install-ubuntu.sh
# then from your machine:  ssh -L 4628:localhost:4628 user@server
# and use http://localhost:4628 as the server in the desktop app
```

The installer uses **podman** when it's installed, otherwise a working **docker** that's already there, otherwise
it installs podman. Force one with `RUNTIME=podman|docker`. With docker the container restarts at boot through
docker's own restart policy, so keep the docker service enabled (`sudo systemctl enable docker`).

The script:

1. installs podman (and Caddy when `DOMAIN` is set) and enables lingering so the hub runs without you being logged in;
2. asks for the password of the first account, `admin` (or generates one), and writes `~/.config/agent-hub/agent-hub.env` (mode 600);
3. builds the image (the first build compiles the server and downloads ArtCraft, Blender and the agent CLIs; the downloads are checksum-verified and kept in the build cache);
4. installs the systemd Quadlet unit `~/.config/containers/systemd/agent-hub.container` (starts at boot, restarts on failure, health-checked through `/api/health`);
5. with `DOMAIN`, writes `/etc/caddy/Caddyfile` and opens 80/443 in ufw if it's active.

## 3. First sign-in

1. Start the desktop app, enter the hub's address (`https://hub.example.com`, or `http://localhost:4628` through the tunnel) in the server field and sign in as **admin**. `AGENT_HUB_SERVER=<address>` in the app's environment does the same. Add people under **Users** (each gets private chats and a private folder); change your own password under your name → Account.
2. **Chats → Claude Code → Connect → Log in with Claude**, approve, paste the code, **Test connection**, enable.
3. **OpenCode · DeepSeek → Connect → Test connection**, enable.
4. **Freebuff → Connect → Log in with Freebuff**, approve in the browser, **Test connection**, enable. Its default model is DeepSeek V4 Flash; the hub writes the chosen free model to Freebuff's settings before each run.
5. Optional: **Apps → Online services → Connect OpenArt / Magnific**. The OAuth callback uses `ORIGIN`, so it must be the URL you actually use (it's set automatically from `DOMAIN`).
6. Every agent gets the same shared MCP servers (Blender, all ArtCraft apps, connected online services) and shared skills (Tenex, Caveman, motion prompts, Blender learning). Chats, files and apps belong to a project and open only once one is selected (top bar or **Projects**); chats and files from before projects stay available as **Personal (earlier work)**. Use **Projects** to create or clone a git sandbox for a project; all project sandboxes share the same hub connection (`agent-hub` CLI + per-run token) so agents can coordinate across projects.

## Day to day

| Task | Command |
|---|---|
| Status | `./deploy/install-ubuntu.sh status` |
| Logs | `./deploy/install-ubuntu.sh logs` (or `journalctl --user -u agent-hub -f`) |
| Restart | `systemctl --user restart agent-hub` |
| Update (after copying a new version) | `./deploy/install-ubuntu.sh update` |
| Change settings | edit `~/.config/agent-hub/agent-hub.env`, then restart |
| Uninstall (keeps data) | `./deploy/install-ubuntu.sh uninstall` |

Settings (`agent-hub.env`):

| Variable | Default | Meaning |
|---|---|---|
| `ADMIN_PASSWORD` | (asked) | password of the first account `admin`, used only while no accounts exist; afterwards manage accounts in **Users** |
| `ORIGIN` | `https://$DOMAIN` or `http://localhost:4628` | public URL (OAuth callbacks, secure cookies) |
| `AGENT_TIMEOUT_MIN` | 60 | max minutes per agent turn |
| `LIMIT_COOLDOWN_MIN` | 60 | how long to park an agent after a rate limit without a reset time |
| `SESSION_DAYS` | 30 | how long a sign-in lasts |

Keep `ADMIN_PASSWORD` to letters, digits and `-_.+/=` (it's read by systemd's `EnvironmentFile`).

## Where things live

| Path | What |
|---|---|
| `~/agent-hub-data/users/<name>` | each user's private folder (their agents' outputs, chat attachments in `uploads/`, project sandboxes in `projects/<slug>/` with git) |
| `~/agent-hub-data/shared` | no longer shown in the hub: files belong to projects |
| `~/agent-hub-data/workspace` | agents' working directory |
| `~/agent-hub-data/scratchpad` | per-user, per-agent temp files |
| podman volume `agent-hub-data` | accounts (`users.json`), per-user chats (`chats/`), agent setup, OAuth tokens, session secret |
| podman volume `agent-hub-claude` | Claude login |
| podman volumes `agent-hub-opencode-*` | OpenCode data/config |
| podman volume `agent-hub-manicode` | Freebuff login, settings and chat logs |
| podman volume `agent-hub-agents` | shared agent skill links (`.agents/skills`, MCP config) |
| podman volume `agent-hub-cache` | downloads shared by every project: pip/uv/npm packages, Whisper and other models, programs agents fetched, the GPU lock (safe to delete: it refills) |

Back up with `podman volume export agent-hub-data > hub-data.tar` plus `~/agent-hub-data`.

## Security notes

- The agents run **without permission prompts** inside the container (that's what lets them work unattended). The container is their sandbox: it sees only the three data folders and its own volumes.
- The hub listens on `127.0.0.1` only; Caddy (HTTPS) or an SSH tunnel is the way in. Don't publish port 4628 directly.
- Accounts: passwords are hashed with scrypt; sign-in uses a signed, HTTP-only cookie (`Secure` over HTTPS) that ends when the password changes. Only admins can change agent setup, apps and online services.
- Private folders and chats are enforced by the hub (in its API). All agents still run as one system user in one container, so an agent *could* be asked to read another user's folder; for hard isolation between untrusted users, run one hub per user or team.
- Agents call back into the hub with a per-run token that only allows agent-to-agent messaging for the user they work for.
- OpenArt / Magnific tokens are stored in the `agent-hub-data` volume (mode 600) and can spend your credits; disconnect them in **Apps** when not needed.

## Troubleshooting

- **`rootless podman can't run containers`** on 24.04: AppArmor may block unprivileged user namespaces. Check `sudo sysctl kernel.apparmor_restrict_unprivileged_userns`; the Ubuntu podman package normally ships a profile that allows it. Updating podman/apparmor usually fixes it.
- **Service doesn't start after a reboot**: `loginctl show-user $USER | grep Linger` must say `Linger=yes`.
- **OpenArt/Magnific sign-in fails with a redirect error**: `ORIGIN` doesn't match the address the desktop app uses; fix it in `agent-hub.env` and restart.
- **Freebuff says it's not signed in after a rebuild**: sign in again under **Chats → Freebuff → Connect → Log in with Freebuff**; the login lives in the `agent-hub-manicode` volume.
- **Blender MCP tools say Blender is missing**: rebuild/update so the Blender stage resolves a current Linux x64 release; the hub logs the downloaded version during the build.
- **The app can't reach the hub**: on the server, `curl http://127.0.0.1:4628/api/health` must answer `{"ok":true}`.
- **Live updates stall behind another proxy**: disable response buffering for `text/event-stream` (Caddy does this with the generated config).
