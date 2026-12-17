import { ARTCRAFT_APPS } from '#lib/artcraft.ts';
import { CONNECTORS } from '#lib/connectors.ts';
import type { Question, StepKind } from '#lib/types.ts';

const SERVER_NAMES: Record<string, string> = Object.fromEntries([
	...ARTCRAFT_APPS.map((a) => [a.id, a.name]),
	...CONNECTORS.map((c) => [c.id, c.name])
]);
const RENDER_RE = /render|export|bounce|encode|transcode|upscale|generate_video|video_generate|images_generate|generate_image|\bwait\b/i;

const short = (s: unknown, n = 90) => {
	const t = String(s ?? '').replace(/\s+/g, ' ').trim();
	return t.length > n ? t.slice(0, n - 1) + '…' : t;
};
const humanize = (s: string) => s.replace(/[_.]+/g, ' ').replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase().trim();
const base = (p: unknown) => String(p ?? '').split('/').pop() || String(p ?? '');

/** Split an MCP tool name into server + tool (Claude: mcp__srv__tool, OpenCode: srv_tool). */
function mcpParts(name: string): [string, string] | null {
	const m = name.match(/^mcp__([^_]+(?:_[^_]+)*?)__(.+)$/);
	if (m) return [m[1], m[2]];
	for (const id of Object.keys(SERVER_NAMES)) if (name.startsWith(`${id}_`)) return [id, name.slice(id.length + 1)];
	return null;
}

const INPUT_MAX = 2000;
const OUTPUT_HEAD = 1000;
const OUTPUT_TAIL = 3000;
const ANSI_RE = /\x1b\[[0-9;?]*[A-Za-z]/g;

/** Keep the start and the end of a long text. */
export function clip(s: string, head = OUTPUT_HEAD, tail = OUTPUT_TAIL) {
	const t = s.replace(ANSI_RE, '').trim();
	return t.length > head + tail + 60 ? `${t.slice(0, head)}\n… ${t.length - head - tail} characters left out …\n${tail ? t.slice(-tail) : ''}`.trim() : t;
}

/** Plain text of a tool result: a string, MCP content blocks, or any JSON. */
export function outputText(out: any): string {
	if (out === undefined || out === null) return '';
	if (typeof out === 'string') return out;
	if (Array.isArray(out)) return out.map(outputText).filter(Boolean).join('\n');
	if (out.type === 'text' && typeof out.text === 'string') return out.text;
	if (out.type === 'image') return '[image]';
	// Freebuff wraps results as { type: 'json', value }
	if (out.type === 'json' && 'value' in out) return outputText(out.value);
	if (typeof out.stdout === 'string' || typeof out.stderr === 'string')
		return [out.stdout, out.stderr, out.exitCode ? `Exit code ${out.exitCode}` : ''].filter(Boolean).join('\n');
	return JSON.stringify(out, null, 2);
}

/** The readable part of a provider error object. */
export function errorMessage(err: any): string {
	const m = err?.message ?? err?.data?.message ?? err?.error?.message;
	return typeof m === 'string' && m ? m : typeof err === 'string' ? err : JSON.stringify(err);
}

/** The tools agents have for asking the user something (Claude Code, OpenCode, Freebuff). */
export const isQuestionTool = (name: string) => /^(askuserquestion|question|ask_user)$/i.test(name);

/** Questions from a tool call or `agent-hub ask`, cleaned up; invalid ones are dropped. */
export function parseQuestions(input: any): Question[] {
	const list = Array.isArray(input?.questions) ? input.questions : input?.question ? [input] : [];
	return list
		.slice(0, 8)
		.map((q: any): Question => ({
			question: String(q?.question ?? '').trim().slice(0, 2000),
			header: q?.header ? short(q.header, 40) : undefined,
			options: (Array.isArray(q?.options) ? q.options : [])
				.slice(0, 12)
				.map((o: any) =>
					typeof o === 'string'
						? { label: o.trim().slice(0, 200) }
						: { label: String(o?.label ?? '').trim().slice(0, 200), description: o?.description ? String(o.description).slice(0, 500) : undefined }
				)
				.filter((o: { label: string }) => o.label),
			multi: !!(q?.multi ?? q?.multiSelect ?? q?.multiple)
		}))
		.filter((q: Question) => q.question);
}

export interface StepInfo {
	label: string;
	detail?: string;
	kind: StepKind;
	input?: string;
}

/** Label plus the command line or parameters, for the chat's step list. */
export function describeCall(name: string, input: any = {}): StepInfo {
	const info = describe(name, input);
	const full = typeof input?.command === 'string' ? input.command : input && Object.keys(input).length ? JSON.stringify(input, null, 2) : '';
	return full ? { ...info, input: clip(full, INPUT_MAX, 0) } : info;
}

/** A human-readable label for a tool call. */
export function describe(name: string, input: any = {}): StepInfo {
	const lower = name.toLowerCase();
	if (isQuestionTool(name)) return { label: 'Asking you', detail: short(parseQuestions(input)[0]?.question), kind: 'ask' };
	const file = input?.file_path ?? input?.filePath ?? input?.path;
	const mcp = mcpParts(name);
	if (mcp) {
		const [srv, tool] = mcp;
		const app = SERVER_NAMES[srv] ?? srv;
		// generic command runners carry the real action in their params
		const cmd = input?.id ?? input?.command ?? input?.commands?.[0]?.id ?? input?.commands?.[0]?.command ?? input?.tool;
		const what = typeof cmd === 'string' ? cmd : tool;
		const detail = input?.path ?? input?.out ?? input?.output ?? input?.file ?? input?.params?.path ?? input?.params?.out;
		const render = RENDER_RE.test(what) || RENDER_RE.test(tool);
		const n = Array.isArray(input?.commands) ? input.commands.length : 0;
		return {
			label: `${app} · ${humanize(what)}${n > 1 ? ` (+${n - 1} more)` : ''}${render ? ' — rendering' : ''}`,
			detail: detail ? short(detail) : undefined,
			kind: render ? 'render' : 'tool'
		};
	}
	switch (lower) {
		case 'bash':
		case 'shell':
		case 'run_terminal_command': {
			const c = String(input?.command ?? '');
			if (/agent-hub\s+ask\b/.test(c)) return { label: 'Asking you', kind: 'ask' };
			const relay = c.match(/agent-hub\s+send\s+(--no-wait\s+)?([\w-]+)/);
			if (relay)
				return relay[1]
					? { label: `Handing a part to ${relay[2]}`, detail: short(c.replace(/^.*?--no-wait\s+[\w-]+\s*/, ''), 80), kind: 'relay' }
					: { label: `Messaging ${relay[2]}`, detail: 'waiting for its reply', kind: 'relay' };
			if (/agent-hub\s+wait\b/.test(c)) return { label: 'Waiting for teammates', detail: 'collecting their results', kind: 'relay' };
			return { label: input?.description ? short(input.description, 70) : 'Running a command', detail: short(c), kind: RENDER_RE.test(c) ? 'render' : 'command' };
		}
		case 'read':
			return { label: `Reading ${base(file) || 'a file'}`, detail: file ? short(file) : undefined, kind: 'tool' };
		case 'read_files':
			return { label: 'Reading files', detail: short((input?.paths ?? []).join?.(', ')), kind: 'tool' };
		case 'write':
		case 'write_file':
			return { label: `Writing ${base(file)}`, detail: short(file), kind: 'write' };
		case 'edit':
		case 'multiedit':
		case 'str_replace':
			return { label: `Editing ${base(file)}`, detail: short(file), kind: 'write' };
		case 'glob':
		case 'grep':
		case 'code_search':
			return { label: `Searching files`, detail: short(input?.pattern), kind: 'tool' };
		case 'todowrite':
		case 'write_todos':
			return { label: 'Updating its plan', kind: 'think' };
		case 'webfetch':
			return { label: 'Reading a web page', detail: short(input?.url), kind: 'tool' };
		case 'websearch':
		case 'web_search':
			return { label: 'Searching the web', detail: short(input?.query), kind: 'tool' };
		case 'task':
		case 'agent':
		case 'subagent':
		case 'spawn_agents':
			return { label: 'Running a sub-agent', detail: short(input?.description), kind: 'tool' };
		case 'skill':
			return { label: 'Using a skill', detail: short(input?.skill ?? input?.name ?? input?.id), kind: 'think' };
		case 'toolsearch':
			return { label: 'Loading tools', detail: short(input?.query), kind: 'think' };
		default:
			return { label: humanize(name), kind: 'tool' };
	}
}
