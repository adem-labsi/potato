import { spawn } from 'node:child_process';
import type { AgentState } from '#lib/types.ts';

export const WORKSPACE = process.env.WORKSPACE_DIR || process.cwd();

const LIMIT_RE =
	/usage limit|rate[ _-]?limit|hit your limit|limit reached|quota|too many requests|\b429\b|insufficient[_ ]credit|credit balance|overloaded/i;

/** Tool-call progress reported while an agent runs. */
export type ToolHook = (
	ev: { phase: 'start'; id: string; name: string; input: any } | { phase: 'end'; id: string; error?: boolean }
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
		child.stdout!.on('data', (d: Buffer) => {
			const s = d.toString();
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
		child.stderr!.on('data', (d: Buffer) => {
			const s = d.toString();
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
		prompt,
		'--output-format',
		'stream-json',
		'--verbose',
		'--dangerously-skip-permissions'
	];
	if (agent.model) args.push('--model', agent.model);
	if (agent.sessionId) args.push('--resume', agent.sessionId);
	if (system) args.push('--append-system-prompt', system);
	if (env.AGENT_HUB_MCP_CONFIG) args.push('--mcp-config', env.AGENT_HUB_MCP_CONFIG);

	let text = '';
	let sessionId = agent.sessionId;
	let resultErr = false;
	let resultText = '';

	const out = await run('claude', args, env, (line) => {
		const ev = tryJson(line);
		if (!ev) return;
		if (ev.session_id) sessionId = ev.session_id;
		if (ev.type === 'assistant' && Array.isArray(ev.message?.content)) {
			for (const c of ev.message.content) {
				if (c.type === 'text' && c.text) {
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
				if (c.type === 'tool_result' && c.tool_use_id) onTool({ phase: 'end', id: c.tool_use_id, error: !!c.is_error });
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
	const args = ['run', '--print-logs', '--log-level', 'ERROR', '--format', 'json', '--auto', '-m', agent.model];
	if (agent.sessionId) args.push('-s', agent.sessionId);
	// opencode run has no system-prompt flag: introduce the hub at the start of each new session
	args.push(system && !agent.sessionId ? `${system}\n\n---\n\n${prompt}` : prompt);

	let text = '';
	let sessionId = agent.sessionId;
	const errors: string[] = [];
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
		if (part?.type === 'tool' && (part.callID || part.id)) {
			const id = String(part.callID ?? part.id);
			const st = part.state?.status;
			if (!seenTools.has(id)) {
				seenTools.add(id);
				onTool({ phase: 'start', id, name: String(part.tool ?? 'tool'), input: part.state?.input ?? {} });
			}
			if (st === 'completed' || st === 'error') onTool({ phase: 'end', id, error: st === 'error' });
		}
		if (ev.type === 'text' && ev.part?.text) {
			const chunk = (text ? '\n\n' : '') + ev.part.text;
			text += chunk;
			onText(chunk);
		}
		if (ev.type === 'error' || ev.error) {
			errors.push(JSON.stringify(ev.error ?? ev));
		}
	}, AGENT_TIMEOUT_MS, local.signal, onErrLine);

	if (providerError)
		return { ok: false, text, sessionId, limited: LIMIT_RE.test(providerError), resetAt: null, error: `OpenCode: ${providerError}` };
	if (out.killed) return { ok: false, text, sessionId, limited: false, resetAt: null, killed: out.killed, error: killedNote(out.killed) };
	const errText = `${errors.join('\n')}\n${out.stderr}`;
	if (out.code !== 0 || errors.length || (!text && out.stderr.trim())) {
		return {
			ok: false,
			text,
			sessionId,
			limited: LIMIT_RE.test(errText),
			resetAt: null,
			error: (errors.join('\n') || out.stderr || `exit code ${out.code}`).trim().slice(0, 2000)
		};
	}
	return { ok: true, text, sessionId, limited: false, resetAt: null };
}

export async function checkOpencode(model: string, env: Record<string, string | undefined>) {
	const ctl = new AbortController();
	let providerError = '';
	const out = await run(
		'opencode',
		['run', '--print-logs', '--log-level', 'ERROR', '--format', 'json', '-m', model, 'Reply with just: OK'],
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

export async function listModels(kind: 'claude' | 'opencode', env: Record<string, string | undefined>) {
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
