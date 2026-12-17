import { createHmac, randomBytes, timingSafeEqual } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { getUser, sessionVersion, type PublicUser } from './users.ts';

const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');
export const COOKIE = 'hub_session';
export const SESSION_DAYS = Number(process.env.SESSION_DAYS || 30);

/** Actions a running agent may call with its per-run token (agent-to-agent messaging). */
export const INTERNAL_ACTIONS = new Set(['agents', 'relay', 'relayResult', 'ask']);

function secret() {
	if (process.env.HUB_SECRET) return process.env.HUB_SECRET;
	mkdirSync(DATA_DIR, { recursive: true });
	const f = join(DATA_DIR, 'session-secret');
	if (!existsSync(f)) writeFileSync(f, randomBytes(32).toString('hex'), { mode: 0o600 });
	return readFileSync(f, 'utf8').trim();
}
let key: string | null = null;
const sign = (v: string) => createHmac('sha256', (key ??= secret())).update(v).digest('base64url');

const eq = (a: string, b: string) => {
	const x = Buffer.from(a);
	const y = Buffer.from(b);
	return x.length === y.length && timingSafeEqual(x, y);
};

/** cookie value: user.expiry.signature — the signature also covers the user's session version */
export function newSession(username: string) {
	const exp = Date.now() + SESSION_DAYS * 86_400_000;
	const body = `${username}.${exp}`;
	return `${body}.${sign(`${body}.${sessionVersion(username)}`)}`;
}

export function sessionUser(v: string | undefined): PublicUser | null {
	if (!v) return null;
	const parts = v.split('.');
	if (parts.length !== 3) return null;
	const [user, exp, mac] = parts;
	if (!(Number(exp) > Date.now())) return null;
	if (!eq(mac, sign(`${user}.${exp}.${sessionVersion(user)}`))) return null;
	return getUser(user);
}
