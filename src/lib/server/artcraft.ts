import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { ARTCRAFT_APPS, type AppStatus, type ArtApp } from '#lib/artcraft.ts';
import { blenderMcp } from './mcp.ts';
import { SKILLS_DIR } from './skills.ts';
export type { AppStatus };

export const ARTCRAFT_DIR = process.env.ARTCRAFT_DIR || '/opt/artcraft';
const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');
const MCP_DIR = join(DATA_DIR, 'mcp');

export const cliPath = (id: string) => join(ARTCRAFT_DIR, 'bin', `${id}-cli`);
export const webDir = (id: string) => join(ARTCRAFT_DIR, 'web', id);

function version(id: string) {
	try {
		return readFileSync(join(ARTCRAFT_DIR, 'bin', `.${id}.version`), 'utf8').trim();
	} catch {
		return null;
	}
}

const iconCache = new Map<string, string | null>();
function iconFor(id: string) {
	if (iconCache.has(id)) return iconCache.get(id)!;
	let icon: string | null = existsSync(join(ARTCRAFT_DIR, 'icons', `${id}.png`)) ? `/artcraft-icon/${id}` : null;
	if (!icon) try {
		const html = readFileSync(join(webDir(id), 'index.html'), 'utf8');
		const tag = html.match(/<link[^>]*rel="(?:shortcut )?icon"[^>]*>/i)?.[0];
		const href = tag?.match(/href="([^"]+)"/i)?.[1];
		if (href && !/^[a-z]+:|^\/\//i.test(href)) icon = `/artcraft/${id}/${href.replace(/^\.\//, '')}`;
	} catch {
		/* no web build */
	}
	iconCache.set(id, icon);
	return icon;
}

export function appStatus(): AppStatus[] {
	return ARTCRAFT_APPS.map((a) => ({
		...a,
		installed: existsSync(cliPath(a.id)),
		webInstalled: a.web && existsSync(join(webDir(a.id), 'index.html')),
		version: version(a.id),
		icon: iconFor(a.id)
	}));
}

/** Folders an app may touch: the user's private folder, plus the shared space when the app accepts two roots. */
export interface AppRoots {
	private: string;
	shared: string;
	/** working directory for this run (the active project folder, or the user's folder) */
	cwd?: string;
}

/** argv for an app's headless MCP server, confined to the user's folders. */
function mcpArgv(a: ArtApp, roots: AppRoots): string[] {
	const dirs = a.multiRoot ? [...new Set([roots.private, roots.shared])] : [roots.private];
	const flags = a.roots
		? [...dirs.flatMap((d) => ['--automation-read-root', d]), ...dirs.flatMap((d) => ['--automation-write-root', d])]
		: [];
	return [cliPath(a.id), 'mcp', ...flags, ...(a.mcpExtra ?? [])];
}

/** Installed apps among `ids` (no side effects). */
export function installedApps(ids: string[]) {
	return selected(ids);
}

export interface RemoteServer {
	id: string;
	url: string;
	token: string;
}

function selected(ids: string[]) {
	return ARTCRAFT_APPS.filter((a) => ids.includes(a.id) && existsSync(cliPath(a.id)));
}

/** Blender MCP entry with the sandbox roots and environment baked in. */
function blenderServer(roots: AppRoots) {
	const b = blenderMcp();
	if (!b) return null;
	const cwd = roots.cwd || roots.private;
	const env: Record<string, string> = {
		BLENDER_MCP_ROOTS: [roots.private, roots.shared, cwd].filter((v, i, a) => v && a.indexOf(v) === i).join(':'),
		AGENT_HUB_CWD: cwd,
		BLENDER_LEARNING_HOME: join(SKILLS_DIR, 'blender-learning')
	};
	return { command: b.command, args: b.args, env };
}

/**
 * Writes the agent's MCP config and returns how to pass it to the CLI.
 * Every agent gets the same shared servers: Blender + every installed ArtCraft app + connected online services.
 */
export function mcpConfigFor(
	key: string,
	kind: 'claude' | 'opencode' | 'freebuff',
	ids: string[],
	roots: AppRoots,
	remote: RemoteServer[] = []
) {
	mkdirSync(MCP_DIR, { recursive: true });
	const apps = selected(ids);
	const blender = blenderServer(roots);
	const cwd = roots.cwd || roots.private;

	if (kind === 'claude') {
		const file = join(MCP_DIR, `${key}.claude.json`);
		const mcpServers: Record<string, unknown> = Object.fromEntries(
			apps.map((a) => {
				const [command, ...args] = mcpArgv(a, roots);
				return [a.id, { type: 'stdio', command, args }];
			})
		);
		if (blender) mcpServers.blender = { type: 'stdio', command: blender.command, args: blender.args, env: blender.env };
		for (const r of remote) mcpServers[r.id] = { type: 'http', url: r.url, headers: { Authorization: `Bearer ${r.token}` } };
		writeFileSync(file, JSON.stringify({ mcpServers }, null, 2), { mode: 0o600 });
		return { file, apps };
	}

	if (kind === 'opencode') {
		const file = join(MCP_DIR, `${key}.opencode.json`);
		const mcp: Record<string, unknown> = Object.fromEntries(apps.map((a) => [a.id, { type: 'local', command: mcpArgv(a, roots), enabled: true }]));
		if (blender) mcp.blender = { type: 'local', command: [blender.command, ...blender.args], environment: blender.env, enabled: true };
		for (const r of remote)
			mcp[r.id] = { type: 'remote', url: r.url, headers: { Authorization: `Bearer ${r.token}` }, oauth: false, enabled: true };
		writeFileSync(file, JSON.stringify({ $schema: 'https://opencode.ai/config.json', mcp }, null, 2), { mode: 0o600 });
		return { file, apps };
	}

	// Freebuff: reads <project>/.agents/mcp.json (and parent / home dirs) with `--trust-agents`.
	const mcpServers: Record<string, unknown> = Object.fromEntries(
		apps.map((a) => {
			const [command, ...args] = mcpArgv(a, roots);
			return [a.id, { type: 'stdio', command, args, env: {} }];
		})
	);
	if (blender) mcpServers.blender = { type: 'stdio', command: blender.command, args: blender.args, env: blender.env };
	for (const r of remote) mcpServers[r.id] = { type: 'http', url: r.url, params: {}, headers: { Authorization: `Bearer ${r.token}` } };
	const body = JSON.stringify({ mcpServers }, null, 2);
	const file = join(MCP_DIR, `${key}.freebuff.json`);
	writeFileSync(file, body, { mode: 0o600 });
	// the sandbox's project config (Freebuff discovers it when it starts in `cwd`)
	for (const dir of [cwd, roots.private]) {
		if (!dir) continue;
		try {
			const target = join(dir, '.agents', 'mcp.json');
			mkdirSync(dirname(target), { recursive: true });
			writeFileSync(target, body, { mode: 0o600 });
		} catch {
			/* best effort */
		}
	}
	return { file, apps };
}
