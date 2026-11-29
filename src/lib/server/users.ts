/** Hub accounts: admin manages users; each user has private chats and files. Stored in DATA_DIR/users.json. */
import { randomBytes, scryptSync, timingSafeEqual } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');
const FILE = join(DATA_DIR, 'users.json');

export type Role = 'admin' | 'user';
interface StoredUser {
	username: string;
	role: Role;
	hash: string; // scrypt$salt$hash
	createdAt: number;
	/** bumped on password change / deletion to end existing sessions */
	sessionVersion: number;
	lastLogin?: number;
}
export interface PublicUser {
	username: string;
	role: Role;
	createdAt: number;
	lastLogin: number | null;
}

export const USERNAME_RE = /^[a-z0-9][a-z0-9_-]{1,31}$/;

function hashPassword(pw: string) {
	const salt = randomBytes(16).toString('base64url');
	return `scrypt$${salt}$${scryptSync(pw, salt, 32).toString('base64url')}`;
}
function verifyPassword(pw: string, stored: string) {
	const [, salt, h] = stored.split('$');
	if (!salt || !h) return false;
	const want = Buffer.from(h, 'base64url');
	const got = scryptSync(pw, salt, want.length);
	return timingSafeEqual(want, got);
}
// constant work for unknown usernames so timing doesn't reveal which names exist
const DUMMY = hashPassword(randomBytes(8).toString('hex'));

let users: Record<string, StoredUser> = load();

function load(): Record<string, StoredUser> {
	mkdirSync(DATA_DIR, { recursive: true });
	let u: Record<string, StoredUser> = {};
	try {
		if (existsSync(FILE)) u = JSON.parse(readFileSync(FILE, 'utf8'));
	} catch (e) {
		console.error('users.json unreadable', e);
	}
	if (!Object.keys(u).length) {
		const pw = process.env.ADMIN_PASSWORD || 'admin';
		u.admin = { username: 'admin', role: 'admin', hash: hashPassword(pw), createdAt: Date.now(), sessionVersion: 1 };
		console.warn(`[agent-hub] created the first account: admin / ${process.env.ADMIN_PASSWORD ? '(ADMIN_PASSWORD)' : 'admin'} — change it under Users.`);
		save(u);
	}
	return u;
}
function save(u = users) {
	const tmp = `${FILE}.tmp`;
	writeFileSync(tmp, JSON.stringify(u, null, 2), { mode: 0o600 });
	renameSync(tmp, FILE);
}

const pub = (u: StoredUser): PublicUser => ({ username: u.username, role: u.role, createdAt: u.createdAt, lastLogin: u.lastLogin ?? null });

export function markLogin(username: string) {
	const u = users[username];
	if (!u) return;
	u.lastLogin = Date.now();
	save();
}

export const listUsers = () => Object.values(users).map(pub).sort((a, b) => a.username.localeCompare(b.username));
export const getUser = (name: string) => (users[name] ? pub(users[name]) : null);
export const sessionVersion = (name: string) => users[name]?.sessionVersion ?? -1;

export function authenticate(username: string, password: string): PublicUser | null {
	const u = users[username.trim().toLowerCase()];
	const ok = verifyPassword(password, u?.hash ?? DUMMY);
	return u && ok ? pub(u) : null;
}

function checkPassword(pw: string) {
	if (pw.length < 4) throw new Error('Password must be at least 4 characters.');
	if (pw.length > 200) throw new Error('Password is too long.');
}

export function createUser(username: string, password: string, role: Role) {
	const name = username.trim().toLowerCase();
	if (!USERNAME_RE.test(name)) throw new Error('Username: 2–32 characters, lowercase letters, digits, - or _.');
	if (users[name]) throw new Error(`User "${name}" already exists.`);
	checkPassword(password);
	users[name] = { username: name, role, hash: hashPassword(password), createdAt: Date.now(), sessionVersion: 1 };
	save();
	return pub(users[name]);
}

export function setPassword(username: string, password: string) {
	const u = users[username];
	if (!u) throw new Error('Unknown user');
	checkPassword(password);
	u.hash = hashPassword(password);
	u.sessionVersion++;
	save();
}

const admins = () => Object.values(users).filter((u) => u.role === 'admin');

export function setRole(username: string, role: Role) {
	const u = users[username];
	if (!u) throw new Error('Unknown user');
	if (u.role === 'admin' && role !== 'admin' && admins().length === 1) throw new Error('Keep at least one admin.');
	u.role = role;
	u.sessionVersion++;
	save();
}

export function deleteUser(username: string) {
	const u = users[username];
	if (!u) throw new Error('Unknown user');
	if (u.role === 'admin' && admins().length === 1) throw new Error('Keep at least one admin.');
	delete users[username];
	save();
}
