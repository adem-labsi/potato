import { existsSync, mkdirSync, realpathSync, watch } from 'node:fs';
import { lstat, readdir, stat } from 'node:fs/promises';
import { dirname, join, resolve, sep } from 'node:path';
import type { FileRef } from '#lib/types.ts';

const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');

/** Top-level folders on disk. */
export const DIRS = {
	shared: resolve(process.env.SHARED_DIR || join(DATA_DIR, 'shared')),
	users: resolve(process.env.USERS_DIR || join(DATA_DIR, 'users')),
	scratchpad: resolve(process.env.SCRATCH_DIR || join(DATA_DIR, 'scratchpad'))
} as const;
for (const d of Object.values(DIRS)) mkdirSync(d, { recursive: true });

/** Compatibility alias used by older code paths. */
export const ROOTS = { shared: DIRS.shared, scratchpad: DIRS.scratchpad } as const;

export interface Viewer {
	username: string;
	role: 'admin' | 'user';
}

/** A user's private folder (created on first use). */
export function userDir(username: string) {
	const d = join(DIRS.users, username);
	mkdirSync(d, { recursive: true });
	return d;
}

/** An agent's temp folder for one user. */
export function scratchFor(username: string, agentId: string) {
	const d = join(DIRS.scratchpad, username, agentId);
	mkdirSync(d, { recursive: true });
	return d;
}

/**
 * Browsable roots for a user: `me` (private), `shared` (everyone), `scratchpad` (own agent temp files),
 * and for admins `users` (everyone's private folders).
 */
export function rootDir(root: string, who: Viewer): string {
	switch (root) {
		case 'me':
			return userDir(who.username);
		case 'shared':
			return DIRS.shared;
		case 'scratchpad': {
			const d = join(DIRS.scratchpad, who.username);
			mkdirSync(d, { recursive: true });
			return d;
		}
		case 'users':
			if (who.role !== 'admin') throw new Error('Only admins can browse other users’ files');
			return DIRS.users;
		default:
			throw new Error('Unknown root');
	}
}

const inside = (p: string, b: string) => p === b || p.startsWith(b + sep);

/** Resolve `rel` inside a root for this user, refusing anything that escapes it (symlinks included). */
export function safePath(root: string, rel: string, who: Viewer) {
	const base = rootDir(root, who);
	const full = resolve(base, '.' + sep + (rel || ''));
	if (!inside(full, base)) throw new Error('Path outside root');
	let probe = full;
	while (!existsSync(probe) && probe !== base) probe = dirname(probe);
	if (!inside(realpathSync(probe), realpathSync(base))) throw new Error('Path outside root');
	return full;
}

export interface FileEntry {
	name: string;
	dir: boolean;
	size: number;
	mtime: number;
}

export async function list(root: string, rel: string, who: Viewer): Promise<FileEntry[]> {
	const full = safePath(root, rel, who);
	const names = await readdir(full);
	const entries = await Promise.all(
		names.map(async (name) => {
			try {
				const s = await stat(join(full, name));
				return { name, dir: s.isDirectory(), size: s.size, mtime: s.mtimeMs };
			} catch {
				return null;
			}
		})
	);
	return entries
		.filter((e): e is FileEntry => !!e)
		.sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name));
}

/** Calls `onChange` (debounced) whenever anything under the data folders changes. */
export function watchRoots(onChange: () => void) {
	let t: ReturnType<typeof setTimeout> | null = null;
	const fire = () => {
		if (t) clearTimeout(t);
		t = setTimeout(onChange, 400);
	};
	for (const d of Object.values(DIRS)) {
		try {
			watch(d, { recursive: true }, fire);
		} catch (e) {
			console.warn('file watch unavailable for', d, e);
		}
	}
}

async function walk(
	base: string,
	visit: (rel: string, size: number, mtime: number) => void,
	opts: { maxDepth?: number; limit?: number; since?: number } = {}
) {
	const { maxDepth = 8, limit = 500 } = opts;
	let n = 0;
	async function go(dir: string, rel: string, depth: number) {
		if (depth > maxDepth || n >= limit) return;
		let names: string[];
		try {
			names = await readdir(dir);
		} catch {
			return;
		}
		for (const name of names) {
			if (name.startsWith('.') || name.includes('.part-')) continue;
			const full = join(dir, name);
			const r = rel ? `${rel}/${name}` : name;
			const s = await lstat(full).catch(() => null);
			if (!s || s.isSymbolicLink()) continue;
			if (s.isDirectory()) await go(full, r, depth + 1);
			else if (n < limit) {
				n++;
				visit(r, s.size, s.mtimeMs);
			}
		}
	}
	await go(base, '', 0);
}

/** Recursively find files under a root whose extension is in `exts` (newest first, capped). */
export async function find(root: string, exts: string[], who: Viewer, limit = 500) {
	const base = safePath(root, '', who);
	const want = new Set(exts.map((e) => e.toLowerCase()));
	const out: { path: string; size: number; mtime: number }[] = [];
	await walk(
		base,
		(r, size, mtime) => {
			if (want.has(r.split('.').pop()?.toLowerCase() ?? '')) out.push({ path: r, size, mtime });
		},
		{ limit: 5000 }
	);
	return out.sort((a, b) => b.mtime - a.mtime).slice(0, limit);
}

/**
 * Files an agent turn produced for this user: anything written since `since` in their private folder or the
 * shared space, plus files the reply mentions by path. Newest first, capped.
 */
export async function generatedFiles(username: string, since: number, text: string, max = 12): Promise<FileRef[]> {
	const out = new Map<string, FileRef>();
	const add = (root: 'me' | 'shared', rel: string, size: number, mtime: number) => {
		const key = `${root}:${rel}`;
		if (!out.has(key)) out.set(key, { root, path: rel, name: rel.split('/').pop() ?? rel, size, mtime });
	};
	const mine = userDir(username);
	for (const [root, base] of [['me', mine], ['shared', DIRS.shared]] as const)
		await walk(base, (r, size, mtime) => mtime >= since - 1000 && add(root, r, size, mtime), { limit: 4000 });

	// paths named in the reply (e.g. an existing file the agent edited without changing its mtime window)
	const re = /(\/users\/[a-z0-9_-]+|\/shared)(\/[^\s`'"()<>\]]+\.[A-Za-z0-9]{1,6})/g;
	for (const m of text.matchAll(re)) {
		const isShared = m[1] === '/shared';
		if (!isShared && m[1] !== `/users/${username}`) continue; // never reveal another user's files
		const rel = m[2].replace(/^\//, '').replace(/[.,;:]+$/, '');
		const full = resolve(isShared ? DIRS.shared : mine, rel);
		if (!inside(full, isShared ? DIRS.shared : mine)) continue;
		const s = await stat(full).catch(() => null);
		if (s?.isFile()) add(isShared ? 'shared' : 'me', rel, s.size, s.mtimeMs);
	}
	return [...out.values()].sort((a, b) => b.mtime - a.mtime).slice(0, max);
}

/** Total size of a user's private folder (bytes, capped walk). */
export async function folderSize(username: string) {
	let total = 0;
	let files = 0;
	await walk(join(DIRS.users, username), (_r, size) => {
		total += size;
		files++;
	}, { limit: 20000, maxDepth: 12 });
	return { bytes: total, files };
}
