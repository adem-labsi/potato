# Hub API (hubd ⇄ desktop app and agent CLI)

JSON over HTTP. Session = `hub_session` cookie (same format and signature as before, so old sessions stay valid).
Errors: non-2xx with `{"error": "..."}`. Signed-out requests get 401. State types are the ones in
`crates/hubd/src/types.rs` (camelCase, optional fields omitted).

| Route | Notes |
|---|---|
| `GET /api/health` | 200 `{ok:true}`, no session; used by health checks and the app's start-up wait |
| `POST /api/login` `{username,password}` | sets the cookie, clears the active project; `{ok,me}`; 401 + 800 ms delay when wrong |
| `POST /api/logout` | clears the cookie |
| `POST /api/ticket` | `{ticket}`: single use, 60 s |
| `GET /api/enter?ticket=…&next=/path` | no session needed: sets the cookie for the ticket's user, 302 to `next` (local paths only). Used by the web view and for connector sign-in in the system browser |
| `GET /api/state` | `{state, apps}` (HubState + AppStatus[]) |
| `GET /api/events` | SSE, `data: <HubEvent>`: `state`, `delta`, `step`, `files`; `: ping` every 20 s |
| `POST /api/action` `{action,…}` | unchanged names, arguments and replies; also agents with `x-agent-hub-token` (agents, relay, relayResult, ask) |
| `GET /api/apps` | `{apps}`; AppStatus gains `primary: string[]`, the extensions it's the default app for |
| `GET /api/files?root=me&path=` / `&find=ext,ext` | unchanged |
| `GET/PUT /api/files/raw?root=me&path=[&project=][&download]` | unchanged, plus HTTP Range on GET (video) |
| `POST /api/account/password` `{current,next,confirm}` | `{ok:"message"}` and a fresh cookie |
| `GET /api/users` (admin) | `{users:[{username,role,createdAt,lastLogin,messages,storage:{bytes,files}}]}` |
| `POST /api/users` (admin) `{op:"create"\|"password"\|"role"\|"delete",username,password?,role?}` | `{ok:"message"}` |
| `GET /api/connectors/start?id=`, `/api/connectors/callback` | unchanged (admin) |
| `GET /artcraft/<app>/<path>`, `/artcraft-icon/<app>` | unchanged |

Programs in the image: `hubd`, `agent-hub` (agents' CLI), `blender-mcp` (stdio MCP server; hubd writes its
path into MCP configs, found with `BLENDER_MCP_BIN`, then next to hubd, then on PATH), `hub-fetch artcraft|blender`.
