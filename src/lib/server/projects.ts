import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { mkdir, readdir, rm, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { randomBytes } from 'node:crypto';
import type { GitCommit, GitStatus, Project } from '#lib/types.ts';
import { DIRS, userDir, type Viewer } from './files.ts';
import { linkSkillsIntoSandbox } from './skills.ts';

const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');
const STORE = join(DATA_DIR, 'projects.json');

interface UserProjects {
	projects: Project[];
	active: string | null;
}
type Store = Record<string, UserProjects>;

let cache: Store | null = null;
function load(): Store {
	if (cache) return cache;
	try {
		cache = existsSync(STORE) ? (JSON.parse(readFileSync(STORE, 'utf8')) as Store) : {};
	} catch {
		cache = {};
	}
	return cache;
}
function save(store: Store) {
	mkdirSync(DATA_DIR, { recursive: true });
	const tmp = `${STORE}.tmp`;
	writeFileSync(tmp, JSON.stringify(store, null, 2));
	renameSync(tmp, STORE);
}
function entry(store: Store, user: string): UserProjects {
	return (store[user] ??= { projects: [], active: null });
}

export const PERSONAL_ID = 'personal';
/** The user's own folder and the chats from before projects, kept as an entry they can select. */
const personal: Project = {
	id: PERSONAL_ID,
	name: 'Personal (earlier work)',
	slug: '',
	description: 'Your chats and files from before projects.',
	repoUrl: '',
	branch: null,
	createdAt: 0,
	updatedAt: 0,
	personal: true
};
/** Only people who already have chats or files outside projects get the personal entry. */
function hasPersonal(user: string) {
	try {
		if (readdirSync(join(DIRS.users, user)).some((n) => !n.startsWith('.') && n !== 'projects')) return true;
	} catch {
		/* no folder yet */
	}
	return personalChats(user);
}
/** set by the hub, which owns the chats */
let personalChats: (user: string) => boolean = () => false;
export const onPersonalChats = (fn: (user: string) => boolean) => void (personalChats = fn);

export function listProjects(user: string): Project[] {
	const own = [...(load()[user]?.projects ?? [])].sort((a, b) => b.updatedAt - a.updatedAt);
	return hasPersonal(user) ? [...own, personal] : own;
}

export function getProject(user: string, id: string): Project {
	const p = listProjects(user).find((x) => x.id === id);
	if (!p) throw new Error('Project not found');
	return p;
}

export function activeProject(user: string): Project | null {
	const store = load();
	const data = store[user];
	if (!data?.active) return null;
	if (data.active === PERSONAL_ID) return hasPersonal(user) ? personal : null;
	const p = data.projects.find((x) => x.id === data.active);
	if (!p) return null;
	return existsSync(projectDir(user, p)) ? p : null;
}

export function activeProjectId(user: string): string | null {
	return activeProject(user)?.id ?? null;
}

/** Project folders live inside the user's own folder, so file browsing, links and MCP roots all work. */
export function projectDir(user: string, p: Project): string {
	return join(userDir(user), projectScope(p));
}
/** The project's folder relative to the user's folder ('' for the personal entry). */
export const projectScope = (p: Project) => (p.personal ? '' : `projects/${p.slug}`);

/** What a signed-in user may reach right now: the selected project's files (or those of `projectId`, if it's theirs). */
export function viewer(u: { username: string; role: 'admin' | 'user' }, projectId?: string | null): Viewer {
	const p = projectId ? getProject(u.username, projectId) : activeProject(u.username);
	return { username: u.username, role: u.role, scope: p ? projectScope(p) : null };
}

/** Folder of a project with a git repository. */
function repoDir(user: string, id: string) {
	const p = getProject(user, id);
	if (p.personal) throw new Error('Your personal files have no git repository');
	return projectDir(user, p);
}

export function setActiveProject(user: string, id: string | null) {
	const store = load();
	const data = entry(store, user);
	if (id) {
		getProject(user, id);
		data.active = id;
	} else data.active = null;
	save(store);
}

/** Pick a clean, unique folder name from a project name. */
function slugFor(user: string, name: string, projects: Project[]): string {
	const base =
		name
			.toLowerCase()
			.normalize('NFKD')
			.replace(/[^a-z0-9]+/g, '-')
			.replace(/^-+|-+$/g, '')
			.slice(0, 40) || `project-${randomBytes(3).toString('hex')}`;
	const used = new Set(projects.map((p) => p.slug));
	let slug = base;
	for (let n = 2; used.has(slug) || existsSync(join(userDir(user), 'projects', slug)); n++) slug = `${base}-${n}`;
	return slug;
}

interface ProcOut {
	code: number | null;
	stdout: string;
	stderr: string;
	timedOut: boolean;
}

/** Run git in a project folder; never prompts, always in its own process group. */
export function runProc(cmd: string, args: string[], cwd: string, opts: { timeoutMs?: number; env?: Record<string, string> } = {}): Promise<ProcOut> {
	return new Promise((resolve) => {
		let child: import('node:child_process').ChildProcess;
		try {
			child = spawn(cmd, args, {
				cwd,
				env: { ...process.env, GIT_TERMINAL_PROMPT: '0', GIT_ASKPASS: 'true', LC_ALL: 'C', ...opts.env },
				stdio: ['ignore', 'pipe', 'pipe'],
				detached: true
			});
		} catch (e) {
			resolve({ code: -1, stdout: '', stderr: String(e), timedOut: false });
			return;
		}
		let stdout = '';
		let stderr = '';
		let timedOut = false;
		const timer = setTimeout(() => {
			timedOut = true;
			try {
				if (child.pid) process.kill(-child.pid, 'SIGKILL');
			} catch {
				child.kill('SIGKILL');
			}
		}, opts.timeoutMs ?? 120_000);
		child.stdout!.on('data', (d: Buffer) => {
			if (stdout.length < 2_000_000) stdout += d.toString();
		});
		child.stderr!.on('data', (d: Buffer) => {
			if (stderr.length < 2_000_000) stderr += d.toString();
		});
		child.on('error', (e) => {
			clearTimeout(timer);
			resolve({ code: -1, stdout, stderr: stderr + String(e), timedOut });
		});
		child.on('close', (code) => {
			clearTimeout(timer);
			resolve({ code, stdout, stderr, timedOut });
		});
	});
}

const git = (cwd: string, args: string[], opts?: { timeoutMs?: number }) => runProc('git', args, cwd, opts);

const EXCLUDES = [
	'.agent-hub/',
	'.agents/skills/',
	'.agents/mcp.json',
	'.claude/skills/',
	'.opencode/skills/',
	'.codex/skills/'
];

function addExcludes(dir: string) {
	const excludeFile = join(dir, '.git', 'info', 'exclude');
	if (!existsSync(join(dir, '.git'))) return;
	try {
		mkdirSync(join(dir, '.git', 'info'), { recursive: true });
		const have = new Set(
			(existsSync(excludeFile) ? readFileSync(excludeFile, 'utf8') : '')
				.split('\n')
				.map((l) => l.trim())
				.filter(Boolean)
		);
		const missing = EXCLUDES.filter((l) => !have.has(l));
		if (missing.length) writeFileSync(excludeFile, (existsSync(excludeFile) ? readFileSync(excludeFile, 'utf8').replace(/\n?$/, '\n') : '') + missing.join('\n') + '\n');
	} catch {
		/* best effort */
	}
}

async function ensureIdentity(user: string, dir: string) {
	if (!existsSync(join(dir, '.git'))) return;
	await git(dir, ['config', 'user.name', user]);
	await git(dir, ['config', 'user.email', `${user}@agent-hub.local`]);
}

export interface SandboxLink {
	url: string;
	user: string;
	project?: { id: string; name: string } | null;
}

/**
 * Give a project sandbox the same hub connection every other sandbox has:
 * shared skills linked in, `.agent-hub/connection.json`, git identity and excludes for generated links.
 */
export function prepareSandbox(user: string, dir: string, link: SandboxLink) {
	try {
		mkdirSync(dir, { recursive: true });
		linkSkillsIntoSandbox(dir);
		const hubDir = join(dir, '.agent-hub');
		mkdirSync(hubDir, { recursive: true });
		writeFileSync(
			join(hubDir, 'connection.json'),
			JSON.stringify(
				{
					hub: link.url,
					agentCli: 'agent-hub',
					project: link.project ?? null,
					relay: 'agent-hub list | agent-hub send [--no-wait] <agent-id> "<message>" | agent-hub wait <job-id>',
					env: ['AGENT_HUB_URL', 'AGENT_HUB_TOKEN', 'AGENT_HUB_SELF', 'AGENT_HUB_USER', 'AGENT_HUB_PROJECT', 'AGENT_HUB_PROJECT_DIR'],
					note: 'The CLI and token are injected into every agent run in this sandbox; shared MCP servers and skills are available here too.',
					updatedAt: Date.now()
				},
				null,
				2
			) + '\n'
		);
		addExcludes(dir);
	} catch (e) {
		console.warn('sandbox prepare failed:', dir, e);
	}
}

export interface CreateProjectInput {
	name: string;
	description?: string;
	repoUrl?: string;
	branch?: string;
}

export async function createProject(user: string, input: CreateProjectInput): Promise<Project> {
	const name = String(input.name ?? '').trim().slice(0, 100);
	if (!name) throw new Error('Project name is required');
	const repoUrl = String(input.repoUrl ?? '').trim();
	if (repoUrl && repoUrl.startsWith('-')) throw new Error('Invalid repository URL');
	const branch = String(input.branch ?? '').trim();
	const store = load();
	const data = entry(store, user);
	const slug = slugFor(user, name, data.projects);
	const dir = join(userDir(user), 'projects', slug);
	await mkdir(join(userDir(user), 'projects'), { recursive: true });

	if (repoUrl) {
		const args = ['clone'];
		if (branch) args.push('--branch', branch);
		args.push('--', repoUrl, dir);
		console.log(`project ${slug}: git clone ${repoUrl}`);
		const r = await git(join(userDir(user), 'projects'), args, { timeoutMs: 10 * 60_000 });
		if (r.code !== 0) {
			await rm(dir, { recursive: true, force: true }).catch(() => {});
			throw new Error(`git clone failed: ${(r.stderr || r.stdout || `exit ${r.code}`).trim().slice(0, 1500)}`);
		}
		await ensureIdentity(user, dir);
	} else {
		await mkdir(dir, { recursive: true });
		const init = await git(dir, ['init']);
		if (init.code !== 0) throw new Error(`git init failed: ${(init.stderr || init.stdout).trim()}`);
		await git(dir, ['symbolic-ref', 'HEAD', 'refs/heads/main']);
		await ensureIdentity(user, dir);
		const readme = join(dir, 'README.md');
		if (!existsSync(readme)) {
			writeFileSync(readme, `# ${name}\n\n${String(input.description ?? '').trim()}\n`);
		}
		await git(dir, ['add', 'README.md']);
		await git(dir, ['commit', '-m', 'Initial commit']);
	}
	// record the branch actually checked out (e.g. main, master, or the requested branch)
	let actualBranch = branch || null;
	const head = await git(dir, ['symbolic-ref', '--short', 'HEAD']);
	if (head.code === 0 && head.stdout.trim()) actualBranch = head.stdout.trim();

	const now = Date.now();
	const project: Project = {
		id: randomBytes(8).toString('hex'),
		name,
		slug,
		description: String(input.description ?? '').trim().slice(0, 2000),
		repoUrl,
		branch: actualBranch,
		createdAt: now,
		updatedAt: now
	};
	data.projects.push(project);
	save(store);
	prepareSandbox(user, dir, {
		url: process.env.ORIGIN || `http://127.0.0.1:${process.env.PORT || 3000}`,
		user,
		project: { id: project.id, name: project.name }
	});
	return project;
}

export function updateProject(user: string, id: string, patch: { name?: string; description?: string }): Project {
	const store = load();
	const data = entry(store, user);
	const p = data.projects.find((x) => x.id === id);
	if (!p) throw new Error('Project not found');
	if (patch.name !== undefined) {
		const name = String(patch.name).trim().slice(0, 100);
		if (!name) throw new Error('Project name is required');
		p.name = name;
	}
	if (patch.description !== undefined) p.description = String(patch.description).trim().slice(0, 2000);
	p.updatedAt = Date.now();
	save(store);
	return p;
}

export async function deleteProject(user: string, id: string) {
	const store = load();
	const data = entry(store, user);
	const p = data.projects.find((x) => x.id === id);
	if (!p) throw new Error('Project not found');
	const dir = projectDir(user, p);
	if (existsSync(dir)) await rm(dir, { recursive: true, force: true });
	await rm(join(DIRS.scratchpad, user, projectScope(p)), { recursive: true, force: true }).catch(() => {});
	data.projects = data.projects.filter((x) => x.id !== id);
	if (data.active === id) data.active = null;
	save(store);
}

export async function gitStatus(user: string, id: string): Promise<GitStatus> {
	const dir = repoDir(user, id);
	if (!existsSync(join(dir, '.git'))) return { initialized: false, branch: null, upstream: null, ahead: 0, behind: 0, clean: true, files: [] };
	const r = await git(dir, ['status', '--porcelain=v1', '-b', '--untracked-files=all']);
	if (r.code !== 0) throw new Error(r.stderr.trim() || 'git status failed');
	const lines = r.stdout.split('\n');
	let branch: string | null = null;
	let upstream: string | null = null;
	let ahead = 0;
	let behind = 0;
	const files: { path: string; status: string }[] = [];
	let first = true;
	for (const line of lines) {
		if (!line) continue;
		if (first && line.startsWith('## ')) {
			first = false;
			let head = line.slice(3).trim();
			const track = head.match(/\[([^\]]+)\]$/);
			if (track) {
				ahead = Number(track[1].match(/ahead (\d+)/)?.[1] ?? 0);
				behind = Number(track[1].match(/behind (\d+)/)?.[1] ?? 0);
				head = head.slice(0, track.index).trim();
			}
			if (head.startsWith('No commits yet on ')) branch = head.slice('No commits yet on '.length).trim();
			else if (head.startsWith('Initial commit on ')) branch = head.slice('Initial commit on '.length).trim();
			else if (head.startsWith('HEAD (no branch)')) branch = 'HEAD';
			else {
				const [b, up] = head.split('...');
				branch = b.trim();
				upstream = up?.trim() || null;
			}
			continue;
		}
		first = false;
		const xy = line.slice(0, 2).replace(/ /g, '') || '?';
		let path = line.slice(3).trim();
		if (path.includes(' -> ')) path = path.split(' -> ').pop()!.trim();
		files.push({ path, status: xy });
	}
	return { initialized: true, branch, upstream, ahead, behind, clean: files.length === 0, files };
}

export async function gitLog(user: string, id: string): Promise<GitCommit[]> {
	const dir = repoDir(user, id);
	const r = await git(dir, ['log', '-n', '80', '--date=iso-strict', '--pretty=format:%h%x1f%an%x1f%aI%x1f%s']);
	if (r.code !== 0) return [];
	return r.stdout
		.split('\n')
		.filter(Boolean)
		.map((line) => {
			const [hash, author, date, subject] = line.split('\x1f');
			return { hash, author, date, subject };
		});
}

export async function gitDiff(user: string, id: string, staged = false): Promise<{ diff: string; cached: string }> {
	const dir = repoDir(user, id);
	const [a, b] = await Promise.all([git(dir, ['diff']), git(dir, ['diff', '--cached'])]);
	const limit = (s: string) => (s.length > 300_000 ? s.slice(0, 300_000) + '\n… (truncated)' : s);
	return { diff: staged ? limit(b.stdout) : limit(a.stdout), cached: limit(b.stdout) };
}

export async function gitCommit(user: string, id: string, message: string) {
	const dir = repoDir(user, id);
	const msg = String(message ?? '').trim();
	if (!msg) throw new Error('Commit message is required');
	const add = await git(dir, ['add', '-A']);
	if (add.code !== 0) throw new Error(add.stderr.trim() || 'git add failed');
	const staged = await git(dir, ['diff', '--cached', '--quiet']);
	if (staged.code === 0) throw new Error('Nothing to commit: the working tree is clean.');
	const commit = await git(dir, ['commit', '-m', msg]);
	if (commit.code !== 0) throw new Error((commit.stderr || commit.stdout).trim() || 'git commit failed');
	const store = load();
	const rec = store[user]?.projects.find((x) => x.id === id);
	if (rec) {
		rec.updatedAt = Date.now();
		save(store);
	}
	return { output: (commit.stdout + commit.stderr).trim() };
}

export async function gitCheckout(user: string, id: string, branch: string, create = false) {
	const dir = repoDir(user, id);
	const name = String(branch ?? '').trim();
	if (!name || !/^[A-Za-z0-9._/-]+$/.test(name) || name.startsWith('-') || name.includes('..')) throw new Error('Invalid branch name');
	const check = await git(dir, ['check-ref-format', '--branch', name]);
	if (check.code !== 0) throw new Error('Invalid branch name');
	const r = await git(dir, create ? ['checkout', '-b', name] : ['checkout', name]);
	if (r.code !== 0) throw new Error((r.stderr || r.stdout).trim() || 'git checkout failed');
	rememberBranch(user, id, name);
	return { output: (r.stdout + r.stderr).trim(), branch: name };
}

export async function gitPull(user: string, id: string) {
	const dir = repoDir(user, id);
	const r = await git(dir, ['pull', '--ff-only'], { timeoutMs: 10 * 60_000 });
	if (r.code !== 0) throw new Error((r.stderr || r.stdout).trim() || 'git pull failed');
	const head = await git(dir, ['symbolic-ref', '--short', 'HEAD']);
	if (head.code === 0 && head.stdout.trim()) rememberBranch(user, id, head.stdout.trim());
	return { output: (r.stdout + r.stderr).trim() };
}

/** Keep the project's recorded branch in sync after checkout/pull. */
function rememberBranch(user: string, id: string, branch: string) {
	const store = load();
	const rec = store[user]?.projects.find((x) => x.id === id);
	if (!rec) return;
	rec.branch = branch;
	rec.updatedAt = Date.now();
	save(store);
}

/** Make sure linked skills and the generated files exist even if the folder was created elsewhere. */
export function touchProject(user: string, id: string) {
	const p = getProject(user, id);
	const dir = projectDir(user, p);
	if (!existsSync(dir)) mkdirSync(dir, { recursive: true });
	prepareSandbox(user, dir, {
		url: process.env.ORIGIN || `http://127.0.0.1:${process.env.PORT || 3000}`,
		user,
		project: { id: p.id, name: p.name }
	});
	return dir;
}

export async function ensureFolderReady(user: string, dir: string) {
	prepareSandbox(user, dir, {
		url: process.env.ORIGIN || `http://127.0.0.1:${process.env.PORT || 3000}`,
		user,
		project: activeProject(user) ? { id: activeProject(user)!.id, name: activeProject(user)!.name } : null
	});
}

/** Used by tests / diagnostics: project folder contents. */
export async function folderEntries(dir: string) {
	return readdir(dir, { withFileTypes: true }).catch(() => []);
}

export function removeProjectDir(user: string, p: Project) {
	rmSync(projectDir(user, p), { recursive: true, force: true });
}

export async function projectExists(user: string, id: string) {
	try {
		const p = getProject(user, id);
		return (await stat(projectDir(user, p))).isDirectory();
	} catch {
		return false;
	}
}
