import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import type { AgentState } from '#lib/types.ts';
import { errorMessage, isQuestionTool, outputText } from './steps.ts';

export const WORKSPACE = process.env.WORKSPACE_DIR || process.cwd();

const LIMIT_RE =
	/usage limit|rate[ _-]?limit|hit your limit|limit reached|quota|too many requests|\b429\b|insufficient[_ ]credit|credit balance|overloaded/i;

/**
 * Progress reported while an agent runs: tool calls and thoughts.
 * `offset` is the length of the reply's text at that point (default: what was streamed so far).
 */
export type ToolHook = (
	ev:
		| { phase: 'start'; id: string; name: string; input: any; at?: number; offset?: number }
		| { phase: 'end'; id: string; error?: boolean; output?: string }
		| { phase: 'thought'; id: string; text: string; offset?: number }
) => void;

export interface RunResult {
	ok: boolean;
	text: string;
	sessionId: string | null;
	limited: boolean;
	resetAt: number | null;
	error?: string;
	/** killed by Stop or by the run timeout */
	killed?: 'timeout' | 'stopped' | null;
}

interface ProcOut {
	code: number | null;
	stdout: string;
	stderr: string;
	/** why the process was killed, if it was */
	killed: 'timeout' | 'stopped' | null;
}

/** Per-run limit for agent turns (minutes); video generation can take a while. */
export const AGENT_TIMEOUT_MS = Math.max(1, Number(process.env.AGENT_TIMEOUT_MIN || 60)) * 60_000;
const MAX_BUFFER = 4 * 1024 * 1024;

/**
 * Spawn a CLI in its own process group so a timeout or Stop also ends everything it started
 * (MCP servers, shell commands). Streams stdout line by line.
 */
function run(
	cmd: string,
	args: string[],
	env: Record<string, string | undefined>,
	onLine?: (line: string) => void,
	timeoutMs = AGENT_TIMEOUT_MS,
	signal?: AbortSignal,
	onErrLine?: (line: string) => void
): Promise<ProcOut> {
	return new Promise((resolve) => {
		let child: import('node:child_process').ChildProcess;
		try {
			child = spawn(cmd, args, {
				cwd: env.AGENT_HUB_CWD || WORKSPACE,
				env: { ...process.env, ...env },
				stdio: ['ignore', 'pipe', 'pipe'],
				detached: true
			});
		} catch (e) {
			resolve({ code: -1, stdout: '', stderr: String(e), killed: null });
			return;
		}
		let stdout = '';
		let stderr = '';
		let buf = '';
		let killed: ProcOut['killed'] = null;
		const killTree = (why: 'timeout' | 'stopped') => {
			if (killed || child.exitCode !== null) return;
			killed = why;
			const group = (sig: NodeJS.Signals) => {
				try {
					if (child.pid) process.kill(-child.pid, sig);
				} catch {
					child.kill(sig);
				}
			};
			group('SIGTERM');
			setTimeout(() => child.exitCode === null && group('SIGKILL'), 5000).unref();
		};
		const timer = setTimeout(() => killTree('timeout'), timeoutMs);
		const onAbort = () => killTree('stopped');
		if (signal?.aborted) onAbort();
		else signal?.addEventListener('abort', onAbort, { once: true });
		const done = (code: number | null, extraErr = '') => {
			clearTimeout(timer);
			signal?.removeEventListener('abort', onAbort);
			if (buf.trim() && onLine) onLine(buf.trim());
			buf = '';
			resolve({ code, stdout, stderr: stderr + extraErr, killed });
		};
		// decode as a stream, so characters split between two chunks stay intact
		child.stdout!.setEncoding('utf8');
		child.stderr!.setEncoding('utf8');
		child.stdout!.on('data', (s: string) => {
			if (stdout.length < MAX_BUFFER) stdout += s;
			buf += s;
			let i;
			while ((i = buf.indexOf('\n')) >= 0) {
				const line = buf.slice(0, i).trim();
				buf = buf.slice(i + 1);
				if (line && onLine) onLine(line);
			}
		});
		let ebuf = '';
		child.stderr!.on('data', (s: string) => {
			if (stderr.length < MAX_BUFFER) stderr += s;
			if (!onErrLine) return;
			ebuf += s;
			let i;
			while ((i = ebuf.indexOf('\n')) >= 0) {
				const line = ebuf.slice(0, i).trim();
				ebuf = ebuf.slice(i + 1);
				if (line) onErrLine(line);
			}
		});
		child.on('error', (e) => done(-1, String(e)));
		child.on('close', (code) => done(code));
	});
}

const killedNote = (k: ProcOut['killed']) =>
	k === 'stopped'
		? 'Stopped by you.'
		: k === 'timeout'
			? `Timed out after ${Math.round(AGENT_TIMEOUT_MS / 60_000)} min (raise AGENT_TIMEOUT_MIN to allow longer runs).`
			: '';

function parseReset(text: string): number | null {
	// Claude style: "Claude AI usage limit reached|1735689600"
	const m = text.match(/\|(\d{10})\b/);
	if (m) return Number(m[1]) * 1000;
	return null;
}

function tryJson(line: string): any {
	try {
		return JSON.parse(line);
	} catch {
		return null;
	}
}

// ---------------------------------------------------------------- Claude Code
export async function runClaude(
	agent: AgentState,
	prompt: string,
	env: Record<string, string | undefined>,
	onText: (chunk: string) => void,
	system?: string,
	onTool: ToolHook = () => {},
	signal?: AbortSignal
): Promise<RunResult> {
	const args = [
		'-p',
		'--output-format',
		'stream-json',
		'--verbose',
		'--dangerously-skip-permissions',
		// without this, thinking blocks arrive empty
		'--settings',
		'{"showThinkingSummaries":true}'
	];
	if (agent.model) args.push('--model', agent.model);
	if (agent.sessionId) args.push('--resume', agent.sessionId);
	if (system) args.push('--append-system-prompt', system);
	if (env.AGENT_HUB_MCP_CONFIG) args.push('--mcp-config', env.AGENT_HUB_MCP_CONFIG);
	// after `--`, so a message starting with "-" isn't read as an option
	args.push('--', prompt);

	let text = '';
	let thoughts = 0;
	let sessionId = agent.sessionId;
	let resultErr = false;
	let resultText = '';

	const out = await run('claude', args, env, (line) => {
		const ev = tryJson(line);
		if (!ev) return;
		if (ev.session_id) sessionId = ev.session_id;
		if (ev.type === 'assistant' && Array.isArray(ev.message?.content)) {
			// a sub-agent's own words aren't part of the reply; its tool calls are shown as steps
			const sub = !!ev.parent_tool_use_id;
			for (const c of ev.message.content) {
				if (c.type === 'thinking' && c.thinking?.trim() && !sub) {
					onTool({ phase: 'thought', id: `thought-${thoughts++}`, text: c.thinking });
				} else if (c.type === 'text' && c.text && !sub) {
					const chunk = (text ? '\n\n' : '') + c.text;
					text += chunk;
					onText(chunk);
				} else if (c.type === 'tool_use' && c.id) {
					onTool({ phase: 'start', id: c.id, name: String(c.name ?? 'tool'), input: c.input ?? {} });
				}
			}
		}
		if (ev.type === 'user' && Array.isArray(ev.message?.content)) {
			for (const c of ev.message.content) {
				if (c.type === 'tool_result' && c.tool_use_id)
					onTool({ phase: 'end', id: c.tool_use_id, error: !!c.is_error, output: outputText(c.content) });
			}
		}
		if (ev.type === 'result') {
			resultErr = !!ev.is_error;
			resultText = String(ev.result ?? '');
		}
	}, AGENT_TIMEOUT_MS, signal);

	if (out.killed) return { ok: false, text, sessionId, limited: false, resetAt: null, killed: out.killed, error: killedNote(out.killed) };
	const all = `${resultText}\n${out.stderr}\n${resultErr ? out.stdout : ''}`;
	const failed = resultErr || out.code !== 0;
	if (failed) {
		const limited = LIMIT_RE.test(all);
		return {
			ok: false,
			text,
			sessionId,
			limited,
			resetAt: parseReset(all),
			error: (resultText || out.stderr || `exit code ${out.code}`).trim().slice(0, 2000)
		};
	}
	if (!text && resultText) {
		text = resultText;
		onText(resultText);
	}
	return { ok: true, text, sessionId, limited: false, resetAt: null };
}

export async function checkClaude(env: Record<string, string | undefined>) {
	if (env.CLAUDE_CODE_OAUTH_TOKEN || env.ANTHROPIC_API_KEY) {
		// A token is configured: verify it with a tiny prompt.
		const out = await run(
			'claude',
			['-p', 'Reply with just: OK', '--output-format', 'json'],
			env,
			undefined,
			120_000
		);
		const j = tryJson(out.stdout.trim());
		if (out.code === 0 && j && !j.is_error) return { ok: true, info: 'Token works' };
		return {
			ok: false,
			info: (j?.result || out.stderr || out.stdout || `exit ${out.code}`).toString().slice(0, 500)
		};
	}
	const out = await run('claude', ['auth', 'status', '--json'], env, undefined, 30_000);
	const j = tryJson(out.stdout.trim());
	if (j?.loggedIn) {
		return { ok: true, info: `Logged in (${j.authMethod ?? 'unknown'}${j.subscriptionType ? ', ' + j.subscriptionType : ''})` };
	}
	if (out.code === -1) return { ok: false, info: 'claude CLI not found: ' + out.stderr.slice(0, 200) };
	return { ok: false, info: 'Not logged in. Follow the guide steps.' };
}

// ------------------------------------------------------------------- OpenCode
let baseFlags: Promise<string[]> | null = null;
/**
 * OpenCode 2 runs turns in a shared background service, which ignores this run's config (MCP servers)
 * and environment (hub token). `--standalone` gives the run its own server; OpenCode 1 always does that
 * and doesn't know the flag. The two also spell the log level differently.
 */
function opencodeFlags(env: Record<string, string | undefined>) {
	return (baseFlags ??= run('opencode', ['run', '--help'], env, undefined, 30_000).then((o) => {
		if (o.code !== 0) baseFlags = null; // ask again next time
		return /--standalone\b/.test(o.stdout + o.stderr) ? ['--standalone', '--print-logs', '--log-level', 'error'] : ['--print-logs', '--log-level', 'ERROR'];
	}));
}

export async function runOpencode(
	agent: AgentState,
	prompt: string,
	env: Record<string, string | undefined>,
	onText: (chunk: string) => void,
	system?: string,
	onTool: ToolHook = () => {},
	signal?: AbortSignal
): Promise<RunResult> {
	// error logs on stderr: OpenCode retries provider errors (e.g. "Free usage limit reached") forever
	// without printing anything, so the hub watches them and ends the run itself
	const args = ['run', ...(await opencodeFlags(env)), '--thinking', '--format', 'json', '--auto', '-m', agent.model];
	if (agent.sessionId) args.push('-s', agent.sessionId);
	// opencode run has no system-prompt flag: introduce the hub at the start of each new session
	args.push('--', system && !agent.sessionId ? `${system}\n\n---\n\n${prompt}` : prompt);

	let text = '';
	let sessionId = agent.sessionId;
	const errors: string[] = [];
	let retryAfter = 0;
	const seenTools = new Set<string>();
	const local = new AbortController();
	signal?.addEventListener('abort', () => local.abort(), { once: true });
	let providerError = '';
	const onErrLine = (line: string) => {
		if (!/level=ERROR/.test(line) || !/stream error|APICallError|provider/i.test(line)) return;
		const msg = line.match(/error(?:\.error)?="([^"]+)"/)?.[1] ?? line.slice(-300);
		// fatal for this turn: limits and auth problems won't fix themselves by retrying
		if (LIMIT_RE.test(msg) || /unauthori[sz]ed|forbidden|invalid api key|401|403/i.test(msg)) {
			providerError = msg;
			local.abort();
		}
	};

	const out = await run('opencode', args, env, (line) => {
		const ev = tryJson(line);
		if (!ev) return;
		if (ev.sessionID) sessionId = ev.sessionID;
		const part = ev.part;
		if (part?.type === 'reasoning' && part.text?.trim()) onTool({ phase: 'thought', id: String(part.id), text: part.text });
		// v1: callID + state.time; v2: partID + time
		if (part?.type === 'tool' && (part.partID || part.callID || part.id)) {
			const id = String(part.partID ?? part.callID ?? part.id);
			const state = part.state ?? {};
			if (!seenTools.has(id)) {
				seenTools.add(id);
				// tools are usually reported once finished, so use the recorded start time
				const at = Number(state.time?.start ?? part.time?.start) || undefined;
				onTool({ phase: 'start', id, name: String(part.tool ?? 'tool'), input: state.input ?? {}, at });
			}
			if (state.status === 'completed' || state.status === 'error') {
				const exit = state.metadata?.exit ?? state.metadata?.metadata?.exit;
				const failed = state.status === 'error' || (typeof exit === 'number' && exit !== 0);
				const output = outputText(state.error ?? state.output);
				onTool({ phase: 'end', id, error: failed, output: typeof exit === 'number' && exit !== 0 ? `${output.trimEnd()}\nExit code ${exit}`.trim() : output });
			}
		}
		if (ev.type === 'text' && ev.part?.text) {
			const chunk = (text ? '\n\n' : '') + ev.part.text;
			text += chunk;
			onText(chunk);
		}
		if (ev.type === 'error' || ev.error) {
			const err = ev.error ?? ev;
			errors.push(errorMessage(err));
			retryAfter = Number(err?.retryAfterMs ?? err?.data?.retryAfterMs) || retryAfter;
		}
	}, AGENT_TIMEOUT_MS, local.signal, onErrLine);

	if (providerError)
		return { ok: false, text, sessionId, limited: LIMIT_RE.test(providerError), resetAt: null, error: `OpenCode: ${providerError}` };
	if (out.killed) return { ok: false, text, sessionId, limited: false, resetAt: null, killed: out.killed, error: killedNote(out.killed) };
	const stderr = out.stderr
		.split('\n')
		.filter((l) => !/level=(INFO|WARN|DEBUG|TRACE)/i.test(l))
		.join('\n')
		.trim();
	const errText = `${errors.join('\n')}\n${stderr}`;
	if (out.code !== 0 || errors.length || (!text && !seenTools.size && stderr)) {
		return {
			ok: false,
			text,
			sessionId,
			limited: LIMIT_RE.test(errText),
			resetAt: retryAfter ? Date.now() + retryAfter : null,
			error: ([...new Set(errors)].join('\n') || stderr || `exit code ${out.code}`).trim().slice(0, 2000)
		};
	}
	return { ok: true, text, sessionId, limited: false, resetAt: null };
}

export async function checkOpencode(model: string, env: Record<string, string | undefined>) {
	const ctl = new AbortController();
	let providerError = '';
	const out = await run(
		'opencode',
		['run', ...(await opencodeFlags(env)), '--format', 'json', '-m', model, 'Reply with just: OK'],
		env,
		undefined,
		120_000,
		ctl.signal,
		(line) => {
			// a provider error means it will only retry forever: report it now
			if (/level=ERROR/.test(line) && /stream error|APICallError/i.test(line)) {
				providerError = line.match(/error(?:\.error)?="([^"]+)"/)?.[1] ?? line.slice(-300);
				ctl.abort();
			}
		}
	);
	if (out.code === -1) return { ok: false, info: 'opencode CLI not found: ' + out.stderr.slice(0, 200) };
	if (providerError) return { ok: false, info: `OpenCode: ${providerError}` };
	if (out.killed === 'timeout') return { ok: false, info: 'No answer within 2 minutes (network or provider problem).' };
	const gotText = out.stdout.split('\n').some((l) => tryJson(l)?.type === 'text');
	if (out.code === 0 && gotText) return { ok: true, info: `Model ${model} answered` };
	return {
		ok: false,
		info: (out.stderr || out.stdout || `exit ${out.code}`).trim().slice(-500)
	};
}

// ------------------------------------------------------------- model lists
export interface ModelOption {
	value: string;
	label: string;
	hint?: string;
}

const FREEBUFF_MODELS: ModelOption[] = [
	{ value: 'deepseek/deepseek-v4-flash-fast', label: 'DeepSeek V4 Flash', hint: 'free · default' },
	{ value: '', label: 'Freebuff default', hint: 'free' },
	{ value: 'z-ai/glm-5.3-flash', label: 'GLM 5.3 Flash', hint: 'free' },
	{ value: 'google/gemini-3.8-flash', label: 'Gemini 3.8 Flash', hint: 'free' },
	{ value: 'openai/gpt-6.1-sol', label: 'GPT 6.1 Sol', hint: 'free' },
	{ value: 'mimo/mimo-v2.6-pro', label: 'MiMo V2.6 Pro', hint: 'free' }
];

const CLAUDE_MODELS: ModelOption[] = [
	{ value: '', label: 'Default', hint: 'Claude Code default' },
	{ value: 'fable', label: 'Fable', hint: 'alias · latest' },
	{ value: 'opus', label: 'Opus', hint: 'alias · latest' },
	{ value: 'sonnet', label: 'Sonnet', hint: 'alias · latest' },
	{ value: 'haiku', label: 'Haiku', hint: 'alias · latest' },
	{ value: 'claude-fable-5-2', label: 'Fable 5.2', hint: 'claude-fable-5-2' },
	{ value: 'claude-opus-5-5', label: 'Opus 5.5', hint: 'claude-opus-5-5' },
	{ value: 'claude-sonnet-5-5', label: 'Sonnet 5.5', hint: 'claude-sonnet-5-5' },
	{ value: 'claude-haiku-5-5', label: 'Haiku 5.5', hint: 'claude-haiku-5-5' }
];

let opencodeCache: { at: number; models: ModelOption[] } | null = null;

export async function listModels(kind: 'claude' | 'opencode' | 'freebuff', env: Record<string, string | undefined>) {
	if (kind === 'freebuff') return FREEBUFF_MODELS;
	if (kind === 'claude') return CLAUDE_MODELS;
	if (opencodeCache && Date.now() - opencodeCache.at < 10 * 60_000) return opencodeCache.models;
	const out = await run('opencode', ['models'], env, undefined, 60_000);
	const ids = out.stdout
		.split('\n')
		.map((l) => l.trim())
		.filter((l) => /^[\w.-]+\/\S+$/.test(l));
	const models = ids
		.map((id) => {
			const [provider, ...rest] = id.split('/');
			const name = rest.join('/');
			const free = /free/i.test(name);
			return {
				value: id,
				label: name.replace(/-free$/i, ''),
				hint: `${provider}${free ? ' · free' : ''}`
			};
		})
		// DeepSeek first, then free models, then alphabetical
		.sort(
			(a, b) =>
				Number(/deepseek/i.test(b.value)) - Number(/deepseek/i.test(a.value)) ||
				Number(/free/i.test(b.hint)) - Number(/free/i.test(a.hint)) ||
				a.value.localeCompare(b.value)
		);
	if (models.length) opencodeCache = { at: Date.now(), models };
	return models;
}


// --------------------------------------------------------------------- Freebuff
function freebuffConfigDir(env: Record<string, string | undefined>) {
	return process.env.MANICODE_CONFIG_DIR || join(env.HOME || process.env.HOME || homedir(), '.config', 'manicode');
}

/** Freebuff needs its tree-sitter WASM beside the native binary or in its config dir. */
function ensureFreebuffAssets(dir: string) {
	const dest = join(dir, 'tree-sitter.wasm');
	if (existsSync(dest)) return;
	for (const src of ['/opt/freebuff/tree-sitter.wasm', join(dirname(process.execPath), 'tree-sitter.wasm')]) {
		try {
			if (!existsSync(src)) continue;
			mkdirSync(dir, { recursive: true });
			copyFileSync(src, dest);
			return;
		} catch {
			/* try the next location */
		}
	}
}

/** Apply the hub's model choice to Freebuff's settings.json (`freebuffModel`). */
function applyFreebuffModel(model: string | undefined, env: Record<string, string | undefined>) {
	const dir = freebuffConfigDir(env);
	try {
		mkdirSync(dir, { recursive: true });
		ensureFreebuffAssets(dir);
		const file = join(dir, 'settings.json');
		let settings: Record<string, unknown> = {};
		try {
			if (existsSync(file)) settings = JSON.parse(readFileSync(file, 'utf8')) ?? {};
		} catch {
			settings = {};
		}
		if (model && model.trim()) settings.freebuffModel = model.trim();
		else delete settings.freebuffModel;
		writeFileSync(file, JSON.stringify(settings, null, 2), { mode: 0o600 });
	} catch (e) {
		console.warn('freebuff settings update failed:', e);
	}
}

interface ChatDir {
	dir: string;
	project: string;
	name: string;
}

function listChatDirs(configDir: string): ChatDir[] {
	const out: ChatDir[] = [];
	const projectsDir = join(configDir, 'projects');
	let projects: string[];
	try {
		projects = readdirSync(projectsDir);
	} catch {
		return out;
	}
	for (const project of projects) {
		let chats: string[];
		try {
			chats = readdirSync(join(projectsDir, project, 'chats'));
		} catch {
			continue;
		}
		for (const name of chats) out.push({ dir: join(projectsDir, project, 'chats', name), project, name });
	}
	return out;
}

interface FreebuffMessage {
	variant?: string;
	content?: string;
	blocks?: { type?: string; content?: string; textType?: string; toolCallId?: string; toolName?: string; input?: unknown; output?: unknown; questions?: unknown }[];
	isComplete?: boolean;
}

function readChatMessages(dir: string): FreebuffMessage[] {
	try {
		const data = JSON.parse(readFileSync(join(dir, 'chat-messages.json'), 'utf8'));
		return Array.isArray(data) ? (data as FreebuffMessage[]) : [];
	} catch {
		return [];
	}
}

function assistantText(messages: FreebuffMessage[]): string {
	const parts: string[] = [];
	for (const m of messages) {
		if (m.variant !== 'ai') continue;
		let t = '';
		if (Array.isArray(m.blocks) && m.blocks.length) {
			t = m.blocks
				.filter((b) => b.type === 'text' && b.textType !== 'reasoning' && typeof b.content === 'string')
				.map((b) => b.content)
				.join('');
		}
		if (!t && typeof m.content === 'string') t = m.content;
		if (t) parts.push(t);
	}
	return parts.join('\n\n');
}

/**
 * Freebuff is an interactive TUI: keep it running in a project folder, feed the prompt through
 * stdin (bracketed paste), and follow its own chat log (~/.config/manicode/projects/.../chat-messages.json)
 * for the reply, tool calls and completion.
 */
export async function runFreebuff(
	agent: AgentState,
	prompt: string,
	env: Record<string, string | undefined>,
	onText: (chunk: string) => void,
	_system?: string,
	onTool: ToolHook = () => {},
	signal?: AbortSignal
): Promise<RunResult> {
	const cwd = env.AGENT_HUB_CWD || WORKSPACE;
	const configDir = freebuffConfigDir(env);
	applyFreebuffModel(agent.model, env);
	const before = new Set(listChatDirs(configDir).map((c) => c.dir));
	// When continuing an existing Freebuff chat, its log already contains earlier turns: only read
	// messages after that baseline so old replies and tool calls are not replayed.
	let initialChat: ChatDir | null = null;
	let initialMessages: FreebuffMessage[] = [];
	if (agent.sessionId) {
		const match = listChatDirs(configDir)
			.filter((c) => c.name === agent.sessionId)
			.sort((a, b) => b.name.localeCompare(a.name));
		if (match.length) {
			initialChat = match[0];
			initialMessages = readChatMessages(initialChat.dir);
		}
	}
	const args = ['--trust-agents', '--cwd', cwd];
	if (agent.sessionId) args.push('--continue', agent.sessionId);

	return new Promise((resolve) => {
		let child: import('node:child_process').ChildProcess;
		try {
			child = spawn('freebuff', args, {
				cwd,
				env: {
					...process.env,
					...(existsSync('/usr/bin/rg') && !process.env.CODEBUFF_RG_PATH && !env.CODEBUFF_RG_PATH ? { CODEBUFF_RG_PATH: '/usr/bin/rg' } : {}),
					...env,
					TERM: 'xterm-256color',
					COLUMNS: '120',
					LINES: '40'
				},
				stdio: ['pipe', 'pipe', 'pipe'],
				detached: true
			});
		} catch (e) {
			resolve({ ok: false, text: '', sessionId: agent.sessionId, limited: false, resetAt: null, error: String(e) });
			return;
		}

		let text = '';
		let sessionId: string | null = agent.sessionId ?? null;
		let stderr = '';
		let stdout = '';
		let finished = false;
		let killed: 'timeout' | 'stopped' | null = null;
		let exitCode: number | null = null;
		let exitedEarly: string | null = null;
		let chatDir: string | null = initialChat?.dir ?? null;
		const baselineCount = initialMessages.length;
		let currentText = '';
		const sentTools = new Map<string, boolean>();
		const sentThoughts = new Map<string, number>();
		let idleAfterComplete = 0;
		let lastStamp = '';

		const killTree = (why: 'timeout' | 'stopped', sig: NodeJS.Signals = 'SIGTERM') => {
			if (why === 'timeout' || why === 'stopped') {
				if (!killed) killed = why;
			}
			try {
				if (child.pid) process.kill(-child.pid, sig);
				else child.kill(sig);
			} catch {
				try {
					child.kill(sig);
				} catch {
					/* gone */
				}
			}
		};

		const finish = (r: RunResult) => {
			if (finished) return;
			finished = true;
			clearTimeout(timer);
			clearInterval(poll);
			clearTimeout(promptTimer);
			clearTimeout(killTimer);
			signal?.removeEventListener('abort', onAbort);
			killTree('stopped', 'SIGTERM');
			killTimer = setTimeout(() => {
				try {
					if (child.pid) process.kill(-child.pid, 'SIGKILL');
				} catch {
					/* gone */
				}
			}, 2000);
			killTimer.unref?.();
			resolve(r);
		};

		const scan = () => {
			if (finished) return;
			if (!chatDir) {
				// the newest chat folder that did not exist before this run
				const fresh = listChatDirs(configDir)
					.filter((c) => c.project === basename(cwd) && !before.has(c.dir) && existsSync(join(c.dir, 'chat-messages.json')))
					.sort((a, b) => b.name.localeCompare(a.name));
				if (fresh.length) chatDir = fresh[0].dir;
			}
			if (!chatDir) return;
			const msgs = readChatMessages(chatDir);
			if (!msgs.length) return;
			sessionId = chatDir.split(/[\\/]/).pop() ?? sessionId;
			const newMsgs = msgs.slice(baselineCount);
			// wait until Freebuff has actually recorded this turn's user message
			const started = baselineCount === 0 ? msgs.length > 0 : newMsgs.some((m) => m.variant === 'user');
			if (!started) return;
			const stamp = `${msgs.length}:${JSON.stringify(msgs[msgs.length - 1] ?? {}).length}:${msgs.reduce((n, m) => n + (m.blocks?.length ?? 0), 0)}:${msgs.reduce((n, m) => n + (m.isComplete ? 1 : 0), 0)}`;
			if (stamp !== lastStamp) {
				lastStamp = stamp;
				idleAfterComplete = 0;
			}

			// tool steps (only from this turn)
			let ti = 0;
			let thought = 0;
			let anyPendingTool = false;
			let asking = false;
			let offset = 0; // where we are in assistantText(newMsgs)
			for (const m of newMsgs) {
				if (m.variant !== 'ai') continue;
				const own = assistantText([m]).length;
				const base = offset && own ? offset + 2 : offset;
				let inMsg = 0;
				for (const b of m.blocks ?? []) {
					const at = base + Math.min(inMsg, own);
					if (b.type === 'text' && typeof b.content === 'string') {
						if (b.textType !== 'reasoning') inMsg += b.content.length;
						else if (b.content.trim()) {
							const id = `thought-${thought++}`;
							if (sentThoughts.get(id) !== b.content.length) {
								sentThoughts.set(id, b.content.length);
								onTool({ phase: 'thought', id, text: b.content, offset: at });
							}
						}
					}
					if (b.type !== 'tool') continue;
					const id = String(b.toolCallId || `fb-tool-${ti}`);
					const done = b.output !== undefined && b.output !== null;
					if (!done) anyPendingTool = true;
					// its question form waits for keys in the terminal: the hub asks the user instead
					if (!done && isQuestionTool(String(b.toolName ?? ''))) asking = true;
					const prev = sentTools.get(id);
					if (prev === undefined) {
						onTool({ phase: 'start', id, name: String(b.toolName || 'tool'), input: b.input ?? {}, offset: at });
						sentTools.set(id, false);
						if (done) {
							onTool({ phase: 'end', id, output: outputText(b.output) });
							sentTools.set(id, true);
						}
					} else if (!prev && done) {
						onTool({ phase: 'end', id, output: outputText(b.output) });
						sentTools.set(id, true);
					}
					ti++;
				}
				offset = base + own;
			}

			const full = assistantText(newMsgs);
			if (full && full !== currentText) {
				if (full.startsWith(currentText)) {
					const chunk = full.slice(currentText.length);
					if (chunk) {
						text += chunk;
						onText(chunk);
					}
				} else {
					// Freebuff rewrote/edited its text: keep the reply in sync and stream the new text
					text = full;
					onText('\n\n' + full);
				}
				currentText = full;
			}

			if (asking) return finish({ ok: true, text, sessionId, limited: false, resetAt: null });

			let lastAiIdx = -1;
			let lastUserIdx = -1;
			for (let i = msgs.length - 1; i >= 0 && (lastAiIdx < 0 || lastUserIdx < 0); i--) {
				if (lastAiIdx < 0 && msgs[i].variant === 'ai') lastAiIdx = i;
				if (lastUserIdx < 0 && msgs[i].variant === 'user') lastUserIdx = i;
			}
			const lastAi = lastAiIdx >= baselineCount ? msgs[lastAiIdx] : null;
			const awaitingAi = lastUserIdx > lastAiIdx;
			if (lastAi?.isComplete && !anyPendingTool && !awaitingAi) {
				idleAfterComplete++;
				if (idleAfterComplete >= 7) {
					// make sure any last chunk is emitted
					const finalText = assistantText(newMsgs);
					if (finalText && finalText !== currentText) {
						if (finalText.startsWith(currentText)) {
							const chunk = finalText.slice(currentText.length);
							text += chunk;
							onText(chunk);
						} else text = finalText;
					}
					finish({ ok: true, text, sessionId, limited: false, resetAt: null });
				}
			}
		};

		let killTimer: ReturnType<typeof setTimeout> | undefined;
		const timer = setTimeout(() => {
			killTree('timeout');
			finish({
				ok: false,
				text,
				sessionId,
				limited: false,
				resetAt: null,
				killed: 'timeout',
				error: `Timed out after ${Math.round(AGENT_TIMEOUT_MS / 60_000)} min (raise AGENT_TIMEOUT_MIN to allow longer runs).`
			});
		}, AGENT_TIMEOUT_MS);
		const onAbort = () => {
			const reason = signal?.reason as { name?: string } | undefined;
			const timedOut = reason?.name === 'TimeoutError';
			const why: 'timeout' | 'stopped' = timedOut ? 'timeout' : 'stopped';
			killTree(why);
			finish({
				ok: false,
				text,
				sessionId,
				limited: false,
				resetAt: null,
				killed: why,
				error: timedOut ? 'Timed out waiting for Freebuff to answer.' : 'Stopped by you.'
			});
		};
		if (signal?.aborted) onAbort();
		else signal?.addEventListener('abort', onAbort, { once: true });

		let promptSent = false;
		const sendPrompt = () => {
			if (promptSent || finished) return;
			promptSent = true;
			try {
				child.stdin?.write(`\x1b[200~${prompt}\x1b[201~\r`);
			} catch (e) {
				stderr += `\n${String(e)}`;
			}
		};
		// give the TUI a moment to start and load its config before pasting
		const promptTimer = setTimeout(sendPrompt, 2500);
		const poll = setInterval(scan, 400);

		child.stdout?.on('data', (d: Buffer) => {
			const s = d.toString();
			if (stdout.length < 200_000) stdout += s;
			// UI is up when it paints; send the prompt a little earlier than the fallback timer
			if (!promptSent && /Enter a coding task|\/model|New chat|Freebuff/i.test(stdout)) setTimeout(sendPrompt, 800);
		});
		child.stderr?.on('data', (d: Buffer) => {
			if (stderr.length < 100_000) stderr += d.toString();
		});
		child.on('error', (e) => {
			finish({ ok: false, text, sessionId, limited: false, resetAt: null, error: `freebuff: ${String(e)}` });
		});
		child.on('close', (code) => {
			exitCode = code;
			if (finished) return;
			if (!killed) {
				// process ended on its own: give the log one last read
				scan();
				if (finished) return;
				exitedEarly =
					stderr.trim() ||
					stdout
						.split(/\r?\n/)
						.map((l) => l.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').trim())
						.filter(Boolean)
						.slice(-4)
						.join(' ') ||
					`freebuff exited with code ${code}`;
				const all = `${stdout}\n${stderr}`;
				finish({
					ok: false,
					text,
					sessionId,
					limited: LIMIT_RE.test(all) || /not logged in|sign in|login/i.test(all),
					resetAt: null,
					error: exitedEarly.slice(0, 2000)
				});
			}
		});
	});
}

export async function checkFreebuff(model: string, env: Record<string, string | undefined>) {
	const configDir = freebuffConfigDir(env);
	const ver = await run('freebuff', ['--version'], { ...env }, undefined, 30_000);
	if (ver.code === -1 || (ver.code !== 0 && !ver.stdout.trim())) {
		return { ok: false, info: 'freebuff CLI not found: ' + (ver.stderr || ver.stdout).slice(0, 200) };
	}
	const version = ver.stdout.trim().split('\n').pop() || 'installed';
	const creds = join(configDir, 'credentials.json');
	if (!existsSync(creds)) {
		return { ok: false, info: `Freebuff ${version} is installed but not signed in. Click “Log in with Freebuff”, approve in the browser, then test again.` };
	}
	applyFreebuffModel(model, env);
	const fallback = env.AGENT_HUB_SCRATCHPAD || env.AGENT_HUB_CWD || join(WORKSPACE, 'freebuff-check');
	try {
		mkdirSync(fallback, { recursive: true });
	} catch {
		/* runFreebuff will report the spawn/cwd error */
	}
	const scratch = env.AGENT_HUB_SCRATCHPAD || env.AGENT_HUB_CWD || fallback;
	const testEnv = { ...env, AGENT_HUB_CWD: scratch };
	const r = await runFreebuff(
		{
			id: 'freebuff-check',
			kind: 'freebuff',
			name: 'Freebuff',
			model,
			enabled: false,
			connected: false,
			connectInfo: '',
			lastCheck: null,
			limitedUntil: null,
			busy: false,
			sessionId: null,
			messages: [],
			apps: [],
			connectors: [],
			activity: null
		},
		'Reply with just: OK',
		testEnv,
		() => {},
		undefined,
		() => {},
		AbortSignal.timeout(120_000)
	);
	if (r.ok) return { ok: true, info: `Freebuff ${version} answered${model ? ` (${model})` : ''}` };
	return { ok: false, info: (r.error || 'No answer').slice(0, 500) };
}

let activeFreebuffLogin: import('node:child_process').ChildProcess | null = null;

/** Start `freebuff login`, return the URL the user opens in a browser; the process keeps waiting for approval. */
export async function startFreebuffLogin(env: Record<string, string | undefined>): Promise<{ url: string }> {
	try {
		activeFreebuffLogin?.kill('SIGTERM');
	} catch {
		/* previous login already finished */
	}
	return new Promise((resolve, reject) => {
		let out = '';
		let done = false;
		const child = spawn('freebuff', ['login'], {
			env: { ...process.env, ...env, NO_COLOR: '1' },
			stdio: ['ignore', 'pipe', 'pipe']
		});
		activeFreebuffLogin = child;
		const fail = (msg: string) => {
			if (done) return;
			done = true;
			clearTimeout(t);
			child.kill('SIGTERM');
			reject(new Error(msg));
		};
		const t = setTimeout(() => {
			const clean = out.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').trim();
			fail(clean.slice(-500) || 'freebuff login did not print a URL');
		}, 60_000);
		const check = (chunk: Buffer) => {
			if (done) return;
			out += chunk.toString();
			const clean = out.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '');
			const m = clean.match(/https?:\/\/[^\s"'<>]+/);
			if (m) {
				done = true;
				clearTimeout(t);
				resolve({ url: m[0] });
			}
		};
		child.stdout?.on('data', check);
		child.stderr?.on('data', check);
		child.on('error', (e) => fail(String(e)));
		child.on('close', () => {
			if (done) return;
			const clean = out.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').trim();
			fail(clean.slice(-500) || 'freebuff login exited before printing a URL');
		});
	});
}

export { freebuffConfigDir };
