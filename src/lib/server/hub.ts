import { EventEmitter } from 'node:events';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { stat } from 'node:fs/promises';
import { join } from 'node:path';
import { randomBytes, randomUUID } from 'node:crypto';
import type { Activity, AgentState, ChatMessage, FileRef, HubEvent, HubState, Project, Question, Step } from '#lib/types.ts';
import { checkClaude, checkFreebuff, checkOpencode, runClaude, runFreebuff, runOpencode, type RunResult, type ToolHook } from './runners.ts';
import { clip, describeCall, isQuestionTool, parseQuestions } from './steps.ts';
import { connectorStatus, tokensFor } from './connectors.ts';
import { CONNECTORS } from '#lib/connectors.ts';
import { DIRS, generatedFiles, safePath, scratchFor, userDir, watchRoots, type Viewer } from './files.ts';
import { installedApps, mcpConfigFor } from './artcraft.ts';
import { ARTCRAFT_APPS, DEFAULT_APPS } from '#lib/artcraft.ts';
import { getUser } from './users.ts';
import { PERSONAL_ID, activeProject, activeProjectId, deleteProject, getProject, listProjects, onPersonalChats, prepareSandbox, projectDir, projectScope, setActiveProject, viewer, type SandboxLink } from './projects.ts';
import { linkSkillsIntoSandbox, skillNames, skillsPreamble, syncGlobalSkills, SKILLS_DIR } from './skills.ts';
import { blenderMcp } from './mcp.ts';

const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');
const STATE_FILE = join(DATA_DIR, 'state.json');
const CHATS_DIR = join(DATA_DIR, 'chats');
const SECRETS_FILE = join(DATA_DIR, 'secrets.json');
/** Cool-down applied when an agent reports a limit without telling us when it resets. */
const LIMIT_COOLDOWN_MS = Number(process.env.LIMIT_COOLDOWN_MIN || 60) * 60_000;
const MAX_MESSAGES = 500;
/** Commands' parameters and output are kept for this many recent messages per chat; older ones keep their labels. */
const DETAILED_MESSAGES = 20;

/** Global agent setup (admin-managed). Chats live per user. */
type AgentConfig = Omit<AgentState, 'messages' | 'sessionId' | 'busy' | 'activity'>;
interface Conversation {
	messages: ChatMessage[];
	sessionId: string | null;
}
/** By agent id for the personal chats (as before projects), by `<project id>/<agent id>` for a project's. */
type Chats = Record<string, Conversation>;
const chatKey = (project: string, agentId: string) => (project === PERSONAL_ID ? agentId : `${project}/${agentId}`);
interface Persisted {
	agents: Record<string, AgentConfig>;
	order: string[];
	/** every request is led by the first agent, which splits it among all available agents */
	teamMode: boolean;
	/** shared MCP servers available to every agent (ArtCraft app ids + connector ids) */
	apps: string[];
	connectors: string[];
}
/** How an agent takes part in a turn. */
type Role = 'lead' | 'member';
interface Secrets {
	CLAUDE_CODE_OAUTH_TOKEN?: string;
	ANTHROPIC_API_KEY?: string;
}
/** Context of a running turn, looked up from the agent's per-run token. */
export interface RunContext {
	user: string;
	agentId: string;
	projectId: string;
	role: Role;
	/** the message being written, where questions to the user appear */
	reply: ChatMessage;
}
/** Event fan-out: `user` set → only that user's streams; unset → everyone (they rebuild their own view). */
export interface Envelope {
	user?: string;
	ev: HubEvent | { type: 'changed' };
}

function defaults(): Persisted {
	const base = { enabled: false, connected: false, connectInfo: 'Not checked yet', lastCheck: null, limitedUntil: null };
	const allApps = ARTCRAFT_APPS.map((a) => a.id);
	const allConnectors = CONNECTORS.map((c) => c.id);
	return {
		agents: {
			claude: { ...base, id: 'claude', kind: 'claude', name: 'Claude Code', model: '', apps: allApps, connectors: allConnectors },
			deepseek: {
				...base,
				id: 'deepseek',
				kind: 'opencode',
				name: 'OpenCode · DeepSeek (free)',
				model: process.env.OPENCODE_MODEL || 'opencode/deepseek-v4.1-flash-free',
				apps: allApps,
				connectors: allConnectors
			},
			freebuff: {
				...base,
				id: 'freebuff',
				kind: 'freebuff',
				name: 'Freebuff',
				model: process.env.FREEBUFF_MODEL || 'deepseek/deepseek-v4-flash-fast',
				apps: allApps,
				connectors: allConnectors
			}
		},
		order: ['claude', 'deepseek', 'freebuff'],
		teamMode: true,
		apps: allApps,
		connectors: allConnectors
	};
}

function readJson<T>(file: string, fallback: T): T {
	try {
		return existsSync(file) ? (JSON.parse(readFileSync(file, 'utf8')) as T) : fallback;
	} catch {
		return fallback;
	}
}
function writeAtomic(file: string, data: unknown, mode?: number) {
	const tmp = `${file}.tmp`;
	writeFileSync(tmp, JSON.stringify(data, null, 2), mode ? { mode } : undefined);
	renameSync(tmp, file);
}
const key = (user: string, project: string, agentId: string) => `${user}\u0000${project}\u0000${agentId}`;

class Hub {
	events = new EventEmitter();
	data: Persisted;
	secrets: Secrets;
	private chats = new Map<string, Chats>();
	private dirtyUsers = new Set<string>();
	private stateDirty = false;
	private saveTimer: ReturnType<typeof setTimeout> | null = null;
	// per (user, project, agent) runtime: an agent can work in several projects at once
	private busy = new Set<string>();
	private activity = new Map<string, Activity>();
	private controllers = new Map<string, AbortController>();
	/** per-run tokens handed to agents for `agent-hub send/list` */
	private runTokens = new Map<string, RunContext>();
	private jobs = new Map<string, { user: string; done: boolean; reply?: string; error?: string; at: number }>();

	constructor() {
		mkdirSync(CHATS_DIR, { recursive: true });
		const def = defaults();
		const saved = readJson<Persisted & { agents: Record<string, Partial<AgentState>> }>(STATE_FILE, def);
		const agents: Record<string, AgentConfig> = {};
		const legacy: Chats = {};
		for (const [id, d] of Object.entries(def.agents)) {
			const s = saved.agents?.[id] ?? {};
			// chats from the single-user version move to the admin account
			if (Array.isArray(s.messages) && s.messages.length) legacy[id] = { messages: s.messages, sessionId: s.sessionId ?? null };
			const { messages: _m, sessionId: _s, busy: _b, activity: _a, ...cfg } = s as Partial<AgentState>;
			agents[id] = { ...d, ...cfg, id, kind: d.kind } as AgentConfig;
			if (!Array.isArray(agents[id].apps)) agents[id].apps = d.apps;
			if (!Array.isArray(agents[id].connectors)) agents[id].connectors = d.connectors;
		}
		const order = (saved.order ?? []).filter((id) => agents[id]);
		for (const id of Object.keys(agents)) if (!order.includes(id)) order.push(id);
		const apps = Array.isArray(saved.apps) ? saved.apps.filter((x) => ARTCRAFT_APPS.some((a) => a.id === x)) : def.apps;
		const connectors = Array.isArray(saved.connectors) ? saved.connectors.filter((x) => CONNECTORS.some((c) => c.id === x)) : def.connectors;
		for (const a of Object.values(agents)) {
			a.apps = [...apps];
			a.connectors = [...connectors];
		}
		this.data = { agents, order, teamMode: saved.teamMode ?? true, apps, connectors };
		syncGlobalSkills();
		onPersonalChats((user) => Object.entries(this.chatsOf(user)).some(([k, c]) => !k.includes('/') && c.messages.length > 0));
		if (Object.keys(legacy).length && !existsSync(join(CHATS_DIR, 'admin.json'))) {
			this.chats.set('admin', legacy);
			this.dirtyUsers.add('admin');
			this.stateDirty = true;
			this.saveNow();
		}
		this.secrets = readJson<Secrets>(SECRETS_FILE, {});
		this.events.setMaxListeners(200);

		const shutdown = () => {
			for (const c of this.controllers.values()) c.abort();
			try {
				this.saveNow();
			} catch (e) {
				console.error('state save failed on shutdown', e);
			}
			setTimeout(() => process.exit(0), 1500).unref();
		};
		process.once('SIGTERM', shutdown);
		process.once('SIGINT', shutdown);
		watchRoots(() => this.broadcast({ type: 'files' }));
		setInterval(() => {
			let changed = false;
			for (const a of Object.values(this.data.agents))
				if (a.limitedUntil && a.limitedUntil <= Date.now()) {
					a.limitedUntil = null;
					changed = true;
				}
			if (changed) this.changed();
		}, 15_000);
	}

	// ------------------------------------------------------------ persistence
	private chatsOf(user: string): Chats {
		let c = this.chats.get(user);
		if (!c) {
			c = readJson<Chats>(join(CHATS_DIR, `${user}.json`), {});
			for (const conv of Object.values(c))
				for (const m of conv.messages) {
					if (m.pending) Object.assign(m, { pending: false, text: m.text || '(interrupted)' });
					for (const st of m.steps ?? []) if (st.status === 'running') st.status = 'error';
				}
			this.chats.set(user, c);
		}
		return c;
	}
	conv(user: string, project: string, agentId: string): Conversation {
		const c = this.chatsOf(user);
		return (c[chatKey(project, agentId)] ??= { messages: [], sessionId: null });
	}

	saveNow() {
		if (this.stateDirty) writeAtomic(STATE_FILE, this.data);
		for (const u of this.dirtyUsers) writeAtomic(join(CHATS_DIR, `${u}.json`), this.chats.get(u) ?? {});
		this.stateDirty = false;
		this.dirtyUsers.clear();
	}
	private scheduleSave() {
		if (this.saveTimer) clearTimeout(this.saveTimer);
		this.saveTimer = setTimeout(() => this.saveNow(), 300);
	}

	/** Global change (agent setup): every user's view is rebuilt. */
	changed() {
		this.stateDirty = true;
		this.broadcast({ type: 'changed' });
		this.scheduleSave();
	}
	/** One user's chats changed. */
	userChanged(user: string) {
		this.dirtyUsers.add(user);
		this.events.emit('event', { user, ev: { type: 'changed' } } satisfies Envelope);
		this.scheduleSave();
	}
	private broadcast(ev: Envelope['ev']) {
		this.events.emit('event', { ev } satisfies Envelope);
	}
	/** Live progress of a run: only shown while its project is the selected one. */
	private send_(user: string, project: string, ev: HubEvent) {
		if (activeProjectId(user) !== project) return;
		this.events.emit('event', { user, ev } satisfies Envelope);
	}

	env(): Record<string, string | undefined> {
		return { ...this.secrets };
	}

	// ------------------------------------------------------------ views
	snapshot(user: string): HubState {
		const u = getUser(user);
		const project = activeProjectId(user);
		const agents: Record<string, AgentState> = {};
		for (const [id, cfg] of Object.entries(this.data.agents)) {
			// no project selected: no chats
			const c = project ? this.conv(user, project, id) : null;
			agents[id] = {
				...cfg,
				messages: c?.messages ?? [],
				sessionId: c?.sessionId ?? null,
				busy: !!project && this.isBusy(user, project, id),
				activity: (project && this.activity.get(key(user, project, id))) || null
			};
		}
		return {
			agents,
			order: this.data.order,
			activeId: this.activeId(),
			hasClaudeToken: !!(this.secrets.CLAUDE_CODE_OAUTH_TOKEN || this.secrets.ANTHROPIC_API_KEY),
			connectors: connectorStatus(),
			teamMode: this.data.teamMode,
			me: { username: user, role: u?.role ?? 'user' },
			projects: listProjects(user),
			activeProjectId: project,
			skills: skillNames(),
			shared: { apps: [...this.data.apps], connectors: [...this.data.connectors], blender: !!blenderMcp() }
		};
	}

	isAvailable(a: AgentConfig) {
		return a.enabled && a.connected && !(a.limitedUntil && a.limitedUntil > Date.now());
	}

	activeId(exclude: Set<string> = new Set()): string | null {
		for (const id of this.data.order) {
			const a = this.data.agents[id];
			if (a && !exclude.has(id) && this.isAvailable(a)) return id;
		}
		return null;
	}

	agent(id: string) {
		const a = this.data.agents[id];
		if (!a) throw new Error(`Unknown agent ${id}`);
		return a;
	}
	isBusy(user: string, project: string, agentId: string) {
		return this.busy.has(key(user, project, agentId));
	}
	/** The selected project; chats are only reachable through it. */
	private selected(user: string): Project {
		const p = activeProject(user);
		if (!p) throw new Error('Select a project first');
		return p;
	}

	// ------------------------------------------------------------ admin: agent setup
	saveSecrets(s: Secrets) {
		for (const k of ['CLAUDE_CODE_OAUTH_TOKEN', 'ANTHROPIC_API_KEY'] as const) {
			if (s[k] !== undefined) {
				const v = s[k]!.trim();
				if (v) this.secrets[k] = v;
				else delete this.secrets[k];
			}
		}
		writeFileSync(SECRETS_FILE, JSON.stringify(this.secrets, null, 2), { mode: 0o600 });
		this.agent('claude').connected = false;
		this.agent('claude').connectInfo = 'Credentials changed, test the connection again';
		this.changed();
	}

	async connect(id: string) {
		const a = this.agent(id);
		a.connectInfo = 'Testing…';
		this.changed();
		syncGlobalSkills();
		const r =
			a.kind === 'claude'
				? await checkClaude(this.env())
				: a.kind === 'freebuff'
					? await checkFreebuff(a.model, this.env())
					: await checkOpencode(a.model, this.env());
		a.connected = r.ok;
		a.connectInfo = r.info;
		a.lastCheck = Date.now();
		if (!r.ok) a.enabled = false;
		this.changed();
		return r;
	}

	setEnabled(id: string, enabled: boolean) {
		const a = this.agent(id);
		if (enabled && !a.connected) throw new Error('Connect the agent first (follow the guide).');
		a.enabled = enabled;
		this.changed();
	}

	setModel(id: string, model: string) {
		const a = this.agent(id);
		a.model = model.trim();
		// a different model can't resume another model's session
		for (const f of readdirSync(CHATS_DIR)) if (f.endsWith('.json')) this.chatsOf(f.slice(0, -5));
		for (const [user, chats] of this.chats)
			for (const [k, c] of Object.entries(chats)) if (k.split('/').pop() === id && c.sessionId) (c.sessionId = null), this.dirtyUsers.add(user);
		if (a.kind === 'opencode') {
			a.connected = false;
			a.enabled = false;
			a.connectInfo = 'Model changed, test the connection again';
		}
		this.changed();
	}

	setTeamMode(on: boolean) {
		this.data.teamMode = on;
		this.changed();
	}

	setOrder(order: string[]) {
		const valid = order.filter((id) => this.data.agents[id]);
		for (const id of Object.keys(this.data.agents)) if (!valid.includes(id)) valid.push(id);
		this.data.order = valid;
		this.changed();
	}

	clearLimit(id: string) {
		this.agent(id).limitedUntil = null;
		this.changed();
	}

	/** Shared across every agent: changing the list applies to all of them. */
	setConnectors(ids: string[]) {
		const list = [...new Set(ids.map(String))].filter((x) => CONNECTORS.some((c) => c.id === x));
		this.data.connectors = list;
		for (const a of Object.values(this.data.agents)) a.connectors = [...list];
		this.changed();
	}

	/** Shared across every agent: changing the list applies to all of them. */
	setApps(apps: string[]) {
		const list = [...new Set(apps.map(String))].filter((x) => ARTCRAFT_APPS.some((a) => a.id === x));
		this.data.apps = list;
		for (const a of Object.values(this.data.agents)) a.apps = [...list];
		this.changed();
	}

	// ------------------------------------------------------------ project sandboxes
	projectLink(user: string, project?: { id: string; name: string } | null): SandboxLink {
		return {
			url: process.env.ORIGIN || `http://127.0.0.1:${process.env.PORT || 3000}`,
			user,
			project: project ?? null
		};
	}

	setActiveProject(user: string, id: string | null) {
		if (id) getProject(user, id);
		setActiveProject(user, id);
		this.userChanged(user);
	}

	/** Delete a project with its folder, its chats and its agents' temp files. */
	async deleteProject(user: string, id: string) {
		if (Object.keys(this.data.agents).some((a) => this.isBusy(user, id, a))) throw new Error('Agents are still working in this project: stop them first.');
		await deleteProject(user, id);
		const chats = this.chatsOf(user);
		for (const k of Object.keys(chats)) if (k.startsWith(`${id}/`)) delete chats[k];
		// the MCP configs of its runs hold service tokens
		const mcp = join(DATA_DIR, 'mcp');
		if (existsSync(mcp)) for (const f of readdirSync(mcp)) if (f.startsWith(`${user}-${id}-`)) rmSync(join(mcp, f), { force: true });
		this.userChanged(user);
	}

	refreshProjects(user: string) {
		this.events.emit('event', { user, ev: { type: 'changed' } } satisfies Envelope);
	}

	// ------------------------------------------------------------ per-user chat
	/** Stop this user's running turn on the agent (kills its CLI and everything it started). */
	stop(user: string, id: string) {
		const c = this.controllers.get(key(user, this.selected(user).id, id));
		if (!c) throw new Error(`${this.agent(id).name} is not running anything for you.`);
		c.abort();
	}

	resetChat(user: string, id: string) {
		this.agent(id);
		const project = this.selected(user).id;
		if (this.isBusy(user, project, id)) throw new Error('Agent is busy');
		const c = this.conv(user, project, id);
		c.messages = [];
		c.sessionId = null;
		this.userChanged(user);
	}

	private push(user: string, project: string, agentId: string, role: ChatMessage['role'], text: string, pending = false) {
		const c = this.conv(user, project, agentId);
		const m: ChatMessage = { id: randomUUID(), role, text, at: Date.now(), pending };
		c.messages.push(m);
		if (c.messages.length > MAX_MESSAGES) c.messages.splice(0, c.messages.length - MAX_MESSAGES);
		for (const old of c.messages.slice(0, -DETAILED_MESSAGES))
			for (const st of old.steps ?? []) if (st.kind !== 'thought') delete st.input, delete st.output;
		return m;
	}

	/** Check attachments are in the project's folder and exist. */
	async attachments(user: string, refs: unknown, projectId?: string | null): Promise<FileRef[]> {
		if (!Array.isArray(refs)) return [];
		const who: Viewer = viewer({ username: user, role: 'user' }, projectId);
		const out: FileRef[] = [];
		for (const r of refs.slice(0, 20)) {
			const root = 'me';
			const full = safePath(root, String(r?.path ?? ''), who);
			const s = await stat(full).catch(() => null);
			if (!s?.isFile()) throw new Error(`Attachment not found: ${r?.path}`);
			out.push({ root, path: String(r.path), name: String(r.path).split('/').pop()!, size: s.size, mtime: s.mtimeMs });
		}
		return out;
	}

	/** Send to the active agent (or `to`); on a limit, hand the same message to the next one in order. */
	async send(user: string, text: string, files: FileRef[] = [], projectId?: string | null, to?: string) {
		const project = projectId ? getProject(user, projectId) : this.selected(user);
		const pid = project.id;
		const tried = new Set<string>();
		let id = to ?? this.activeId();
		if (!id) throw new Error('No available agent: an admin must enable and connect one, or wait for limits to reset.');
		if (this.isBusy(user, pid, id)) throw new Error(`${this.data.agents[id].name} is still answering you.`);
		const prompt = files.length
			? `${text}\n\nAttached files:\n${files.map((f) => `- ${userDir(user)}/${f.path}`).join('\n')}`
			: text;

		while (id) {
			tried.add(id);
			const a = this.agent(id);
			const k = key(user, pid, id);
			this.busy.add(k);
			const um = this.push(user, pid, id, 'user', text);
			if (files.length) um.files = files;
			const reply = this.push(user, pid, id, 'assistant', '', true);
			this.userChanged(user);

			const r = await this.execute(user, a, prompt, reply, 'lead', project);
			this.busy.delete(k);
			// the files the user attached aren't output of the run
			if (files.length) reply.files = reply.files?.filter((f) => !files.some((x) => x.root === f.root && x.path === f.path));
			this.finish(user, pid, id, reply, r);

			if (r.ok || r.killed || !r.limited) {
				this.userChanged(user);
				return { agentId: a.id, error: r.ok ? undefined : r.error };
			}
			// rate limit: park this agent, hand the message to the next one
			a.limitedUntil = r.resetAt && r.resetAt > Date.now() ? r.resetAt : Date.now() + LIMIT_COOLDOWN_MS;
			const next = this.activeId(tried);
			reply.role = 'system';
			reply.text =
				`Limit reached (until ${new Date(a.limitedUntil).toLocaleString()}).` +
				(next ? ` Handing off to ${this.data.agents[next].name}.` : ' No other agent available.') +
				(r.error ? `\n\n${r.error}` : '');
			this.changed();
			this.userChanged(user);
			id = next;
			if (id && this.isBusy(user, pid, id)) throw new Error(`${this.data.agents[id].name} is busy; resend in a moment.`);
		}
		throw new Error('Every agent in the order has hit its limit.');
	}

	/** The user's answers to the questions on a message: sent to the agent that asked, as their next message. */
	answer(user: string, agentId: string, messageId: string, answers: unknown) {
		const a = this.agent(agentId);
		const project = this.selected(user).id;
		const m = this.conv(user, project, agentId).messages.find((x) => x.id === messageId);
		if (!m?.questions?.length) throw new Error('That question is no longer in the chat.');
		if (m.answered) throw new Error('You already answered this.');
		if (!this.isAvailable(a)) throw new Error(`${a.name} is not available right now.`);
		if (this.isBusy(user, project, agentId)) throw new Error(`${a.name} is still answering you.`);
		const given = Array.isArray(answers) ? answers.map((x) => String(x ?? '').trim().slice(0, 4000)) : [];
		if (!given.some(Boolean)) throw new Error('Pick or type an answer first.');
		const text = m.questions.map((q, i) => `${q.question}\n→ ${given[i] || '(no answer, use your judgement)'}`).join('\n\n');
		m.answered = true;
		return this.send(user, text, [], project, agentId);
	}

	/** An agent asks the user something: shown as a card on the message it's writing. */
	ask(ctx: RunContext, input: unknown) {
		if (ctx.role === 'member') throw new Error("You're working for the lead agent, not the user: put the question in your reply instead.");
		const qs = parseQuestions(input);
		if (!qs.length) throw new Error('Empty question');
		this.addQuestions(ctx.user, ctx.reply, qs);
		return { ok: true };
	}
	private addQuestions(user: string, reply: ChatMessage, qs: Question[]) {
		const have = new Set((reply.questions ?? []).map((q) => q.question));
		const fresh = qs.filter((q) => !have.has(q.question));
		if (!fresh.length) return;
		reply.questions = [...(reply.questions ?? []), ...fresh];
		this.userChanged(user);
	}

	/** Write the outcome of a run onto its reply message. */
	private finish(user: string, project: string, agentId: string, reply: ChatMessage, r: RunResult) {
		reply.pending = false;
		if (r.sessionId) this.conv(user, project, agentId).sessionId = r.sessionId;
		if (r.killed) {
			reply.role = r.text ? 'assistant' : 'system';
			reply.text = r.text || '(no reply)';
			reply.note = r.error;
		} else if (r.ok) reply.text = r.text || (reply.questions?.length ? '' : '(empty reply)');
		else if (!r.limited) {
			reply.role = 'error';
			reply.text = (r.text ? r.text + '\n\n' : '') + (r.error || 'Unknown error');
		}
	}

	/** Runs one agent turn for a user, tracking tool calls as steps and live activity. */
	private async execute(
		user: string,
		a: AgentConfig,
		prompt: string,
		reply: ChatMessage,
		role: Role,
		project: Project
	): Promise<RunResult> {
		const k = key(user, project.id, a.id);
		const t0 = Date.now();
		const steps: Step[] = (reply.steps = []);
		const running = new Map<string, Step>();
		let act: Activity = { messageId: reply.id, startedAt: t0, phase: 'starting', label: 'Starting…', kind: null, stepStartedAt: t0 };
		const setAct = (next: Activity) => {
			act = next;
			this.activity.set(k, act);
		};
		setAct(act);
		this.userChanged(user);

		const refresh = () => {
			const live = [...running.values()].at(-1);
			setAct(
				live
					? { ...act, phase: 'working', label: live.label, kind: live.kind, stepStartedAt: live.startedAt }
					: { ...act, phase: 'thinking', label: 'Thinking…', kind: null, stepStartedAt: Date.now() }
			);
		};
		const emitStep = (step: Step) => this.send_(user, project.id, { type: 'step', agentId: a.id, messageId: reply.id, step: { ...step }, activity: act });
		const add = (step: Step) => {
			steps.push(step);
			if (steps.length > 400) steps.splice(0, steps.length - 400);
		};
		const onTool: ToolHook = (ev) => {
			if (ev.phase === 'thought') {
				const input = clip(ev.text, 6000, 0);
				let step = steps.find((s) => s.id === ev.id);
				if (step) step.input = input;
				else {
					const now = Date.now();
					step = { id: ev.id, label: 'Thought', kind: 'thought', status: 'done', startedAt: now, endedAt: now, offset: ev.offset ?? reply.text.length, input };
					add(step);
				}
				emitStep(step);
			} else if (ev.phase === 'start') {
				const step: Step = {
					id: ev.id,
					...describeCall(ev.name, ev.input),
					status: 'running',
					startedAt: ev.at ?? Date.now(),
					offset: ev.offset ?? reply.text.length
				};
				add(step);
				if (role === 'lead' && isQuestionTool(ev.name)) this.addQuestions(user, reply, parseQuestions(ev.input));
				running.set(ev.id, step);
				refresh();
				emitStep(step);
			} else {
				const step = running.get(ev.id);
				if (!step) return;
				// a question that made it into the chat isn't a failure, even if the CLI's own form can't open
				const asked = step.kind === 'ask' && !!reply.questions?.length;
				step.status = ev.error && !asked ? 'error' : 'done';
				step.endedAt = Date.now();
				if (asked) delete step.input;
				else if (ev.output) step.output = clip(ev.output);
				running.delete(ev.id);
				refresh();
				emitStep(step);
			}
		};
		const onText = (chunk: string) => {
			reply.text += chunk;
			if (!running.size && act.phase !== 'writing') setAct({ ...act, phase: 'writing', label: 'Writing the reply…', kind: null, stepStartedAt: Date.now() });
			this.send_(user, project.id, { type: 'delta', agentId: a.id, messageId: reply.id, text: chunk });
		};

		const runner = a.kind === 'claude' ? runClaude : a.kind === 'freebuff' ? runFreebuff : runOpencode;
		const token = randomBytes(24).toString('hex');
		this.runTokens.set(token, { user, agentId: a.id, projectId: project.id, role, reply });
		const conv = this.conv(user, project.id, a.id);
		let r: RunResult;
		try {
			const env = await this.agentEnv(user, a, token, project);
			setAct({ ...act, phase: 'thinking', label: 'Thinking…', stepStartedAt: Date.now() });
			this.userChanged(user);
			const ctl = new AbortController();
			this.controllers.set(k, ctl);
			try {
				r = await runner({ ...a, sessionId: conv.sessionId } as AgentState, prompt, env, onText, this.preamble(user, a, role, project), onTool, ctl.signal);
			} finally {
				this.controllers.delete(k);
			}
		} catch (e) {
			r = { ok: false, text: '', sessionId: conv.sessionId, limited: false, resetAt: null, error: String(e) };
		} finally {
			this.runTokens.delete(token);
		}
		for (const st of running.values()) {
			st.status = r.ok ? 'done' : 'error';
			st.endedAt = Date.now();
		}
		reply.endedAt = Date.now();
		reply.files = await generatedFiles(user, projectScope(project), t0, r.text ?? '').catch(() => []);
		this.activity.delete(k);
		return r;
	}

	async agentEnv(user: string, a: AgentConfig, token: string, project: Project) {
		const scratch = scratchFor(user, a.id, projectScope(project));
		// the agent works in the project's folder and its apps only reach that
		const cwd = projectDir(user, project);
		// every sandbox gets the same hub link: shared skills, shared MCP servers, git identity, relay CLI.
		try {
			linkSkillsIntoSandbox(cwd);
			prepareSandbox(user, cwd, this.projectLink(user, project.personal ? null : { id: project.id, name: project.name }));
		} catch (e) {
			console.warn('sandbox setup failed:', cwd, e);
		}
		const tokens = await tokensFor(this.data.connectors);
		const remote = CONNECTORS.filter((c) => tokens[c.id]).map((c) => ({ id: c.id, url: c.url, token: tokens[c.id] }));
		const mcp = mcpConfigFor(`${user}-${project.id}-${a.id}`, a.kind, this.data.apps, { private: cwd, shared: cwd, cwd }, remote);
		return {
			...this.env(),
			...(a.kind === 'opencode' ? { OPENCODE_CONFIG: mcp.file } : { AGENT_HUB_MCP_CONFIG: mcp.file }),
			AGENT_HUB_SELF: a.id,
			AGENT_HUB_USER: user,
			AGENT_HUB_TOKEN: token,
			AGENT_HUB_URL: `http://127.0.0.1:${process.env.PORT || 3000}`,
			AGENT_HUB_HOME: cwd,
			AGENT_HUB_SCRATCHPAD: scratch,
			AGENT_HUB_SKILLS: SKILLS_DIR,
			AGENT_HUB_PROJECT: project.personal ? '' : project.id,
			AGENT_HUB_PROJECT_DIR: project.personal ? '' : cwd,
			AGENT_HUB_CWD: cwd,
			BLENDER_LEARNING_HOME: join(SKILLS_DIR, 'blender-learning'),
			TMPDIR: scratch,
			TMP: scratch,
			TEMP: scratch
		};
	}

	/** What an agent is told about the hub, the user and the folders it may use. */
	preamble(user: string, a: AgentConfig, role: Role, project: Project) {
		const home = projectDir(user, project);
		return [
			`You are "${a.name}" (id: ${a.id}) inside Agent Hub, working for the user "${user}".`,
			...this.teamPreamble(user, a, role, project),
			...(!project.personal
				? [
						``,
						`Project sandbox: "${project.name}" (id ${project.id}) at ${home}.`,
						`Your working directory is ${home}: this is a git repository for this project (files, branches, commits, remotes). Work on the project inside it unless the user says otherwise. It also has the same hub link as every sandbox: the \`agent-hub\` CLI and token for messaging the other agents, shared MCP servers and shared skills.`
					]
				: []),
			``,
			`Files:`,
			`- ${home} — ${project.personal ? `${user}'s private folder` : "the project's folder, private to " + user}, and your working directory. Save everything you make here (organise it in sub-folders). Files attached to messages are under ${home}/${project.personal ? 'uploads' : '.agent-hub/uploads'}.`,
			`- ${scratchFor(user, a.id, projectScope(project))} (also $TMPDIR) — persistent scratchpad for temporary files. Never write to /tmp.`,
			`- Other users' folders under ${DIRS.users} are private: never read, list or change them.`,
			`- ${user}'s ${project.personal ? `projects under ${join(home, 'projects')}` : `other projects and folders outside ${home}`} are off limits in this chat: don't read, list or change them.`,
			...(role === 'lead'
				? [
						`Asking ${user}: when you can't go on without a decision that is ${user}'s to make, run \`agent-hub ask "<question>" --option "<choice>" --option "<choice>: <what it means>"\` (add --multi if several can apply; run it once per question; options are optional). It shows a form in the chat. Then end your turn right away: the answer arrives as the next message. Don't use a built-in question tool, and don't ask about things you can decide yourself.`
					]
				: []),
			`Replies are shown as Markdown.`,
			`When you create or change files, give their full paths in your reply: the hub turns them into view/download links.`,
			...this.appsPreamble(a, home),
			...this.connectorsPreamble(a, home),
			...this.blenderPreamble(),
			...skillsPreamble()
		].join('\n');
	}

	/** Agents (other than `self`) that can take work for this user right now. */
	teammates(user: string, project: string, self: string) {
		return this.data.order
			.filter((id) => id !== self)
			.map((id) => this.data.agents[id])
			.filter((o) => o && this.isAvailable(o) && !this.isBusy(user, project, o.id));
	}

	/** How this agent works with the others: team lead, team member, or on request only. */
	teamPreamble(user: string, a: AgentConfig, role: Role, project: Project) {
		const home = projectDir(user, project);
		const describe = (o: AgentConfig) => {
			const apps = installedApps(this.data.apps).map((x) => x.id);
			const svc = connectorStatus().filter((c) => c.connected && this.data.connectors.includes(c.id)).map((c) => c.id);
			return `- ${o.id}: ${o.name}${apps.length ? ` · apps: ${apps.join(', ')}` : ''}${svc.length ? ` · services: ${svc.join(', ')}` : ''}`;
		};
		if (role === 'member')
			return [
				`You are a member of a team: the lead agent gave you one part of the user's request.`,
				`Do your part completely and well, save what you make under ${home}, and reply with a short summary, the full paths of your files and anything the lead must know. Don't hand work back or to others.`
			];
		const team = this.data.teamMode ? this.teammates(user, project.id, a.id) : [];
		if (!team.length) {
			const others = this.data.order.filter((id) => id !== a.id).map((id) => this.data.agents[id]);
			return [
				`To ask another agent something, run \`agent-hub send <agent-id> "<message>"\` (waits for the reply). Other agents:`,
				...(others.length ? others.map((o) => `${describe(o)}${this.isAvailable(o) ? '' : ' (currently unavailable)'}`) : ['- (none)']),
				`Only message another agent when the user asks you to or it clearly helps the task.`
			];
		}
		return [
			``,
			`TEAM MODE — a standing rule from ${user}: every request is done by the whole team, without them asking.`,
			`You lead this request. Your teammates, free right now:`,
			...team.map(describe),
			`How to work:`,
			`1. Make a short plan that splits the request into parts that can run in parallel. Give EVERY teammate at least one meaningful, self-contained part (a sub-task, a section, research, a draft, data, or an independent check of the result), matching what each is good at. Keep the hardest or most central part yourself.`,
			`2. Hand each part off without waiting:  agent-hub send --no-wait <agent-id> "<brief>"   (prints a job id)`,
			`   A brief must stand alone: the goal, inputs with absolute paths, exactly what to produce, where to save it (under ${home}) and what to put in the reply.`,
			`3. Do your own part while they work, then collect their results:  agent-hub wait <job-id> [<job-id> …]`,
			`4. Check their work (open the files), fix or redo what's wrong, combine everything, and answer ${user} once, saying briefly who did what.`,
			`Small requests still involve the team: give teammates a quick part such as a second opinion or a check, with a short brief. If a teammate fails or isn't available, do its part yourself.`
		];
	}

	appsPreamble(_a: AgentConfig, home: string) {
		const apps = installedApps(this.data.apps);
		if (!apps.length) return [];
		return [
			``,
			`ArtCraft apps (shared MCP servers named after each app; prefer them over hand-written scripts for these jobs):`,
			...apps.map((x) => `- ${x.id}: ${x.purpose}`),
			`They run headless and only reach ${home}. Always pass absolute paths. Check your work with the app's inspect/render tools before you report it done.`
		];
	}

	connectorsPreamble(_a: AgentConfig, home: string) {
		const live = connectorStatus().filter((c) => c.connected && this.data.connectors.includes(c.id));
		if (!live.length) return [];
		return [
			``,
			`Online services (MCP servers on the hub owner's accounts; they spend real credits, so check prices first when a tool offers it and say what you spent):`,
			...live.map((c) => `- ${c.id}: ${c.purpose}`),
			`Download what they generate into ${home} so the user and the ArtCraft apps can use it.`
		];
	}

	blenderPreamble() {
		if (!blenderMcp()) return [];
		return [
			``,
			`Blender (MCP server named blender; shared by every agent): use its blender_run_python / blender_run_script / blender_render tools for 3D scenes, models, animation and rendering. Blender runs headless with --factory-startup; use absolute paths inside your allowed folders and the blender-learning skill's helpers when useful.`
		];
	}

	// ------------------------------------------------------------ agent-to-agent relay
	runContext(token: string | null) {
		return token ? (this.runTokens.get(token) ?? null) : null;
	}

	listForAgents(ctx: RunContext) {
		return this.data.order.map((id) => {
			const a = this.data.agents[id];
			return { id, name: a.name, available: this.isAvailable(a), busy: this.isBusy(ctx.user, ctx.projectId, id) };
		});
	}

	/** Deliver a message from one agent to another, inside the same user's chats. */
	relay(ctx: RunContext, to: string, text: string) {
		const { user, agentId: from, projectId: pid } = ctx;
		const project = getProject(user, pid);
		const src = this.agent(from);
		const dst = this.data.agents[to];
		if (!dst) throw new Error(`Unknown agent "${to}". Known: ${this.data.order.join(', ')}`);
		if (to === from) throw new Error('An agent cannot message itself.');
		if (!this.isAvailable(dst)) throw new Error(`${dst.name} is not available (disabled, not connected or rate-limited).`);
		const k = key(user, pid, to);
		if (this.busy.has(k)) throw new Error(`${dst.name} is busy right now (if it messaged you, just reply in your normal answer instead).`);
		const job = randomUUID();
		this.jobs.set(job, { user, done: false, at: Date.now() });
		for (const [j, v] of this.jobs) if (Date.now() - v.at > 2 * 3_600_000) this.jobs.delete(j);

		this.busy.add(k); // claim it now so a second relay in the same tick is refused
		(async () => {
			const inbound = this.push(user, pid, to, 'user', text);
			inbound.from = src.name;
			const reply = this.push(user, pid, to, 'assistant', '', true);
			this.userChanged(user);
			const prompt = `[Message from agent "${src.name}" (id: ${src.id}) via Agent Hub. Just answer in your normal response: it is returned to ${src.name} automatically. Do NOT run \`agent-hub send\` to reply; ${src.name} is waiting on you and can't receive messages right now.]\n\n${text}`;
			try {
				const r = await this.execute(user, dst, prompt, reply, 'member', project);
				this.busy.delete(k);
				if (r.limited) {
					dst.limitedUntil = r.resetAt && r.resetAt > Date.now() ? r.resetAt : Date.now() + LIMIT_COOLDOWN_MS;
					reply.role = 'system';
					reply.text = (r.text ? r.text + '\n\n' : '') + 'Limit reached. ' + (r.error ?? '');
					this.changed();
				}
				this.finish(user, pid, to, reply, r);
				this.jobs.set(job, {
					user,
					done: true,
					at: Date.now(),
					...(r.ok ? { reply: reply.text } : r.killed && r.text ? { reply: `${r.text}\n\n[${r.error}]` } : { error: reply.text })
				});
			} catch (e) {
				this.busy.delete(k);
				const msg = e instanceof Error ? e.message : String(e);
				reply.pending = false;
				reply.role = 'error';
				reply.text = msg;
				this.jobs.set(job, { user, done: true, at: Date.now(), error: msg });
			}
			this.userChanged(user);
		})();
		return { job };
	}

	relayResult(ctx: RunContext, job: string) {
		const j = this.jobs.get(job);
		if (!j || j.user !== ctx.user) throw new Error('Unknown or expired job');
		const { user: _u, ...rest } = j;
		return rest;
	}

	/** Message count across a user's chats (for the Users page). */
	chatStats(user: string) {
		const c = this.chatsOf(user);
		return Object.values(c).reduce((n, conv) => n + conv.messages.length, 0);
	}

	/** Drop a deleted user's in-memory chats (files on disk are kept for the admin). */
	forgetUser(user: string) {
		for (const [k, c] of this.controllers) if (k.startsWith(`${user}\u0000`)) c.abort();
		this.chats.delete(user);
	}
}

const g = globalThis as unknown as { __agentHub?: Hub };
export const hub = (g.__agentHub ??= new Hub());
