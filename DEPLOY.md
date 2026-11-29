# Deploying Agent Hub on Ubuntu

Tested target: **Ubuntu 24.04 LTS (x86_64)**, rootless podman 4.9+, systemd Quadlet, optional Caddy for HTTPS.

## Requirements

- Ubuntu 24.04 or newer, **x86_64** (the ArtCraft release binaries are x86_64).
- A normal user with `sudo` (the hub runs rootless as that user, not as root).
- ~8 GB free disk (image ≈ 3 GB, plus the ArtCraft download cache and your files), 4 GB+ RAM.
- Outbound internet: GitHub (ArtCraft releases), npm, Debian mirrors, Anthropic, OpenCode, OpenArt, Magnific.
- For HTTPS: a DNS name pointing at the server and ports 80/443 open.

## 1. Copy the project to the server

On your machine:

```sh
./deploy/pack.sh                       # → agent-hub.tar.gz (no node_modules or data)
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
# then from your machine:  ssh -L 4628:localhost:4628 user@server  →  http://localhost:4628
```

The installer uses **podman** when it's installed, otherwise a working **docker** that's already there, otherwise
it installs podman. Force one with `RUNTIME=podman|docker`. With docker the container restarts at boot through
docker's own restart policy, so keep the docker service enabled (`sudo systemctl enable docker`).

The script:

1. installs podman (and Caddy when `DOMAIN` is set) and enables lingering so the hub runs without you being logged in;
2. asks for the password of the first account, `admin` (or generates one), and writes `~/.config/agent-hub/agent-hub.env` (mode 600);
3. builds the image (first build ≈ 5–10 min; ArtCraft downloads are checksum-verified and cached in `~/.cache/agent-hub/artcraft`);
4. installs the systemd Quadlet unit `~/.config/containers/systemd/agent-hub.container` (starts at boot, restarts on failure, health-checked);
5. with `DOMAIN`, writes `/etc/caddy/Caddyfile` and opens 80/443 in ufw if it's active.

## 3. First sign-in

1. Open the URL and sign in as **admin**. Add people under **Users** (each gets private chats and a private folder); change your own password under your name → Account.
2. **Chats → Claude Code → Connect → Log in with Claude**, approve, paste the code, **Test connection**, enable.
3. **OpenCode · DeepSeek → Connect → Test connection**, enable.
4. Optional: **Apps → Online services → Connect OpenArt / Magnific**. The OAuth callback uses `ORIGIN`, so it must be the URL you actually use (it's set automatically from `DOMAIN`).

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
| `~/agent-hub-data/users/<name>` | each user's private folder (their agents' outputs, chat attachments in `uploads/`) |
| `~/agent-hub-data/shared` | shared space, visible to every user |
| `~/agent-hub-data/workspace` | agents' working directory |
| `~/agent-hub-data/scratchpad` | per-user, per-agent temp files |
| podman volume `agent-hub-data` | accounts (`users.json`), per-user chats (`chats/`), agent setup, OAuth tokens, session secret |
| podman volume `agent-hub-claude` | Claude login |
| podman volumes `agent-hub-opencode-*` | OpenCode data/config |

Back up with `podman volume export agent-hub-data > hub-data.tar` plus `~/agent-hub-data`.

## Security notes

- The agents run **without permission prompts** inside the container (that's what lets them work unattended). The container is their sandbox: it sees only the three data folders and its own volumes.
- The hub listens on `127.0.0.1` only; Caddy (HTTPS) or an SSH tunnel is the way in. Don't publish port 4628 directly.
- Accounts: passwords are hashed with scrypt; sign-in uses a signed, HTTP-only cookie (`Secure` over HTTPS) that ends when the password changes. Only admins can change agent setup, apps and online services.
- Private folders and chats are enforced by the hub (UI and API). All agents still run as one system user in one container, so an agent *could* be asked to read another user's folder; for hard isolation between untrusted users, run one hub per user or team.
- Agents call back into the hub with a per-run token that only allows agent-to-agent messaging for the user they work for.
- OpenArt / Magnific tokens are stored in the `agent-hub-data` volume (mode 600) and can spend your credits; disconnect them in **Apps** when not needed.

## Troubleshooting

- **`rootless podman can't run containers`** on 24.04: AppArmor may block unprivileged user namespaces. Check `sudo sysctl kernel.apparmor_restrict_unprivileged_userns`; the Ubuntu podman package normally ships a profile that allows it. Updating podman/apparmor usually fixes it.
- **Service doesn't start after a reboot**: `loginctl show-user $USER | grep Linger` must say `Linger=yes`.
- **OpenArt/Magnific sign-in fails with a redirect error**: `ORIGIN` doesn't match the URL in your browser; fix it in `agent-hub.env` and restart.
- **Live updates stall behind another proxy**: disable response buffering for `text/event-stream` (Caddy does this with the generated config).
