import { existsSync, lstatSync, mkdirSync, readdirSync, readlinkSync, symlinkSync, unlinkSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

/**
 * Shared skills: one bundle under `skills/` (in the repo) or `/opt/agent-hub/skills` (in the image),
 * linked into every agent's skill directories and into every project sandbox. The same set is visible
 * to Claude Code, OpenCode and Freebuff.
 */
const CANDIDATES = [
	process.env.SKILLS_DIR,
	'/opt/agent-hub/skills',
	join(process.cwd(), 'skills')
].filter(Boolean) as string[];

export const SKILLS_DIR = resolve(CANDIDATES.find((d) => existsSync(join(d, 'tenex-collage-edit', 'SKILL.md'))) ?? CANDIDATES[0]);

export function skillNames(): string[] {
	try {
		return readdirSync(SKILLS_DIR, { withFileTypes: true })
			.filter((e) => e.isDirectory() && existsSync(join(SKILLS_DIR, e.name, 'SKILL.md')))
			.map((e) => e.name)
			.sort();
	} catch {
		return [];
	}
}

/** Link one name inside `dir`, replacing a symlink that points elsewhere (never touches real folders). */
function link(target: string, linkPath: string) {
	try {
		const st = lstatSync(linkPath);
		if (st.isSymbolicLink()) {
			if (readlinkSync(linkPath) === target) return;
			unlinkSync(linkPath);
		} else return; // a real skill folder installed by the user: leave it alone
	} catch {
		/* missing */
	}
	try {
		symlinkSync(target, linkPath, 'dir');
	} catch (e) {
		console.warn('skill link failed:', linkPath, e);
	}
}

/** Global agent skill directories (the hub's home, where every agent CLI looks). */
export function globalSkillDirs(): string[] {
	const home = process.env.HOME || homedir();
	const claudeBase = process.env.CLAUDE_CONFIG_DIR || join(home, '.claude');
	const xdg = process.env.XDG_CONFIG_HOME || join(home, '.config');
	return [
		join(claudeBase, 'skills'),
		join(xdg, 'opencode', 'skills'),
		join(home, '.agents', 'skills'),
		join(home, '.codex', 'skills')
	];
}

/** Make every shared skill visible to every agent CLI. Safe to call repeatedly. */
export function syncGlobalSkills() {
	const names = skillNames();
	if (!names.length) return names;
	for (const dir of globalSkillDirs()) {
		try {
			mkdirSync(dir, { recursive: true });
			for (const name of names) link(join(SKILLS_DIR, name), join(dir, name));
		} catch (e) {
			console.warn('skill sync failed for', dir, e);
		}
	}
	return names;
}

/** Wire the shared skills into a sandbox directory (project folder) for project-local discovery. */
export function linkSkillsIntoSandbox(cwd: string) {
	const names = skillNames();
	if (!names.length) return;
	for (const rel of ['.claude/skills', '.opencode/skills', '.agents/skills', '.codex/skills']) {
		const dir = join(cwd, rel);
		try {
			mkdirSync(dir, { recursive: true });
			for (const name of names) link(join(SKILLS_DIR, name), join(dir, name));
		} catch (e) {
			console.warn('project skill link failed for', dir, e);
		}
	}
}

/** A short preamble line telling an agent which skills are shared with it. */
export function skillsPreamble(): string[] {
	const names = skillNames();
	if (!names.length) return [];
	return [``, `Shared skills available to every agent (load a skill when its description matches the task):`, ...names.map((n) => `- ${n}`)];
}
