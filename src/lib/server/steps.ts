import { ARTCRAFT_APPS } from '#lib/artcraft.ts';
import { CONNECTORS } from '#lib/connectors.ts';
import type { StepKind } from '#lib/types.ts';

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

export interface StepInfo {
	label: string;
	detail?: string;
	kind: StepKind;
}

/** A human-readable label for a tool call. */
export function describe(name: string, input: any = {}): StepInfo {
	const lower = name.toLowerCase();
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
		case 'bash': {
			const c = String(input?.command ?? '');
			const relay = c.match(/agent-hub\s+send\s+(--no-wait\s+)?([\w-]+)/);
			if (relay)
				return relay[1]
					? { label: `Handing a part to ${relay[2]}`, detail: short(c.replace(/^.*?--no-wait\s+[\w-]+\s*/, ''), 80), kind: 'relay' }
					: { label: `Messaging ${relay[2]}`, detail: 'waiting for its reply', kind: 'relay' };
			if (/agent-hub\s+wait\b/.test(c)) return { label: 'Waiting for teammates', detail: 'collecting their results', kind: 'relay' };
			return { label: input?.description ? short(input.description, 70) : 'Running a command', detail: short(c), kind: RENDER_RE.test(c) ? 'render' : 'tool' };
		}
		case 'read':
			return { label: `Reading ${base(input?.file_path ?? input?.filePath)}`, kind: 'tool' };
		case 'write':
			return { label: `Writing ${base(input?.file_path ?? input?.filePath)}`, detail: short(input?.file_path ?? input?.filePath), kind: 'write' };
		case 'edit':
		case 'multiedit':
			return { label: `Editing ${base(input?.file_path ?? input?.filePath)}`, kind: 'write' };
		case 'glob':
		case 'grep':
			return { label: `Searching files`, detail: short(input?.pattern), kind: 'tool' };
		case 'todowrite':
			return { label: 'Updating its plan', kind: 'think' };
		case 'webfetch':
			return { label: 'Reading a web page', detail: short(input?.url), kind: 'tool' };
		case 'websearch':
			return { label: 'Searching the web', detail: short(input?.query), kind: 'tool' };
		case 'task':
		case 'agent':
			return { label: 'Running a sub-agent', detail: short(input?.description), kind: 'tool' };
		case 'toolsearch':
			return { label: 'Loading tools', detail: short(input?.query), kind: 'think' };
		default:
			return { label: humanize(name), kind: 'tool' };
	}
}
