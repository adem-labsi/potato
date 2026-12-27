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
| `DELETE /api/files?path=[&project=]` | deletes a file, or a folder with its content; the project's own folder is refused |
| `GET/PUT /api/files/raw?root=me&path=[&project=][&download]` | unchanged, plus HTTP Range on GET (video) |
| `GET /api/preview?pid=` | a small JPEG of what that program of one of your agents is rendering or encoding now (`procs[].preview`); 404 when there is none |
| `POST /api/account/password` `{current,next,confirm}` | `{ok:"message"}` and a fresh cookie |
| `GET /api/files?search=text` | `{files:[{path,size,mtime}]}`: up to 20 files of the project whose path contains the text, best first |
| `GET /api/users` (admin) | `{users:[{username,role,createdAt,lastLogin,messages,storage:{bytes,files}}]}` |
| `POST /api/users` (admin) `{op:"create"\|"password"\|"role"\|"delete",username,password?,role?}` | `{ok:"message"}` |
| `GET /api/connectors/start?id=`, `/api/connectors/callback` | unchanged (admin) |
| `GET /artcraft/<app>/<path>`, `/artcraft-icon/<app>` | unchanged |
| `POST /api/browser/pair` `{username,password}` | no session; any origin (the extension): `{ok,user,key}`. 401 + 800 ms delay when wrong. The key lasts until the password changes |
| `GET /api/browser/connect?key=…&name=zen` | WebSocket for the extension. Hub → browser `{id,method,params}`, browser → hub `{id,result}` or `{id,error}`; anything without `id` is ignored |
| `POST /api/browser/call` `{browser?,method,params?,timeoutSec?}` | agents (`x-agent-hub-token`) or the signed-in user, for their own browsers: `{browser,result}`; 502 `{error}` when no browser is connected or it fails. `method: "browsers"` lists them |

Programs in the image: `hubd`, `agent-hub` (agents' CLI), `blender-mcp` (stdio MCP server; hubd writes its
path into MCP configs, found with `BLENDER_MCP_BIN`, then next to hubd, then on PATH), `hub-fetch artcraft|blender`, `browser-mcp` (stdio MCP server for the user's own browsers through
`browser-extension/`; found with `BROWSER_MCP_BIN`, then next to hubd, then on PATH; it uses the run's
`AGENT_HUB_URL` / `AGENT_HUB_TOKEN`).

## Chat actions (`POST /api/action`)

Agents in the state have `options {model,effort,mode}` and `queue [{id,text,files}]`. Background tasks of the selected
project are in `agents` too, as `<agent>~<task>` with `task` (title) and `failed`; their ids work wherever an agent id does.
Replies may have `mode: "plan"` and `run {model,context,window,output}` (tokens).

| action | |
|---|---|
| `send {text,files,projectId,agentId?}` | to the active agent, or to `agentId`. Busy: refused (409), or with `queue:true` it waits, with `force:true` it interrupts and sends the waiting messages with this draft. `background:true` starts a task with a copy of the session. Reply `{agentId,queued}` |
| `queueSend` / `queueRemove {id,item}` | send the waiting messages now (interrupts) / take one back: `{text,files}`. Waiting messages always go out together, as one message in the order written. A message queued while tools run goes in as soon as those tool calls finish. After Stop or an error they stay until sent |

A run that hits a rate limit is handed to the next free agent. When no other agent is free, the run stays on its agent and resumes by itself when the limit resets (also after a restart). The same user message, session and files are kept.
| `background {id}` | move the running turn out of the chat into a task: `{agentId}`. Not for Freebuff |
| `taskClose` / `taskOpen {id}` | finished task → past chats / → the agent's current chat |
| `chatOptions {id,model?,effort?,mode?}` | for this chat only; model and effort are for Claude, `mode` is `"plan"` or `""` |
| `commands {id}` | `{commands:[{name,description,hint,skill}]}`: slash commands and skills the agent knows in this project |
| `history {id}`, `historyOpen` / `historyDelete {id,chat}` | past chats `[{id,title,at,count}]`. `reset` and `historyOpen` keep the current chat there |

Claude runs as one session per chat (stream-json on stdin). A message sent or queued while it works goes into that
session at once and Claude reads it at its next step, as its own message (queue items then have `sent: true`).
`force` / `queueSend` move what the turn waits on to the background instead of ending it. `background {id}` on a busy
Claude chat works like Ctrl+B in Claude Code: the reply is `{agentId: id}`, the same chat goes on and the result of what
was moved comes back to it. Stop ends the turn only; messages the session had not read wait again.

| action | |
|---|---|
| `stopAll {id}` | end the turn and everything the session runs in the background |
| `stopStep {id,step}` | stop one background command or sub-agent |

Agents also have `todos [{content,status,activeForm}]` (the agent's to-do list), `procs [{pid,name,command,startedAt,cpu,progress?{value,text},preview?{v,name}}]`
(programs its work started, also detached ones such as `job start`; `progress {value 0..1,text}` for ffmpeg, Blender and anything printing a percentage;
`preview {v,name}` when the hub has a picture of the frame it is at: get it from `/api/preview?pid=`, again when `v` changes) and
`session {background}` or null. Event `{type:"procs",agentId,procs}` updates `procs` live. Background steps carry
`outputFile` and, while running, `progress`. Programs can report progress by writing to `$AGENT_HUB_PROGRESS/<pid>.log`.
