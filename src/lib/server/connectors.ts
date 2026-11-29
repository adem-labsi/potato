/**
 * Remote MCP connectors (OpenArt, Magnific): the hub is the OAuth client.
 * Discovery (RFC 9728 → RFC 8414/OIDC), dynamic client registration (RFC 7591), PKCE (S256),
 * resource indicators (RFC 8707). Tokens live in DATA_DIR/connectors.json (0600) and are refreshed
 * before an agent run; agents get them as an Authorization header in their MCP config.
 */
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { CONNECTORS, type ConnectorStatus } from '#lib/connectors.ts';

const DATA_DIR = process.env.DATA_DIR || join(process.cwd(), '.data');
const FILE = join(DATA_DIR, 'connectors.json');

interface Client {
	client_id: string;
	client_secret?: string;
	redirect_uri: string;
}
interface Token {
	access_token: string;
	refresh_token?: string;
	expires_at: number | null;
	scope?: string;
	connected_at: number;
}
interface Store {
	clients: Record<string, Client>; // key: connector|redirect_uri
	tokens: Record<string, Token>;
}
interface Meta {
	resource: string;
	scopes: string[];
	authorization_endpoint: string;
	token_endpoint: string;
	registration_endpoint?: string;
}

const pending = new Map<string, { id: string; verifier: string; redirect: string; at: number }>();
const metaCache = new Map<string, Meta>();

function load(): Store {
	try {
		return existsSync(FILE) ? JSON.parse(readFileSync(FILE, 'utf8')) : { clients: {}, tokens: {} };
	} catch {
		return { clients: {}, tokens: {} };
	}
}
function save(s: Store) {
	writeFileSync(FILE, JSON.stringify(s, null, 2), { mode: 0o600 });
}

const b64url = (b: Buffer) => b.toString('base64url');
const connector = (id: string) => {
	const c = CONNECTORS.find((x) => x.id === id);
	if (!c) throw new Error(`Unknown connector ${id}`);
	return c;
};

async function json(url: string, init?: RequestInit) {
	const res = await fetch(url, { ...init, signal: AbortSignal.timeout(20_000) });
	const text = await res.text();
	let body: any = null;
	try {
		body = JSON.parse(text);
	} catch {
		/* not JSON */
	}
	if (!res.ok) throw new Error(`${new URL(url).host}: ${res.status} ${body?.error_description || body?.error || text.slice(0, 200)}`);
	return body;
}

/** Find the authorization server for the MCP endpoint (from its 401 challenge or well-known paths). */
async function discover(id: string): Promise<Meta> {
	if (metaCache.has(id)) return metaCache.get(id)!;
	const c = connector(id);
	let prmUrl: string | null = null;
	const probe = await fetch(c.url, {
		method: 'POST',
		headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream' },
		body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'ping' }),
		signal: AbortSignal.timeout(20_000)
	}).catch(() => null);
	const challenge = probe?.headers.get('www-authenticate') ?? '';
	prmUrl = challenge.match(/resource_metadata="([^"]+)"/)?.[1] ?? null;
	const u = new URL(c.url);
	const candidates = [prmUrl, `${u.origin}/.well-known/oauth-protected-resource${u.pathname === '/' ? '' : u.pathname}`, `${u.origin}/.well-known/oauth-protected-resource`].filter(Boolean) as string[];
	let prm: any = null;
	for (const url of candidates) {
		prm = await json(url).catch(() => null);
		if (prm?.authorization_servers?.length) break;
	}
	if (!prm?.authorization_servers?.length) throw new Error(`${c.name}: no OAuth metadata found`);
	const issuer: string = prm.authorization_servers[0].replace(/\/$/, '');
	const iu = new URL(issuer);
	const asCandidates = [
		`${iu.origin}/.well-known/oauth-authorization-server${iu.pathname === '/' ? '' : iu.pathname}`,
		`${issuer}/.well-known/openid-configuration`,
		`${iu.origin}/.well-known/openid-configuration${iu.pathname === '/' ? '' : iu.pathname}`
	];
	let as: any = null;
	for (const url of asCandidates) {
		as = await json(url).catch(() => null);
		if (as?.authorization_endpoint && as?.token_endpoint) break;
	}
	if (!as?.authorization_endpoint) throw new Error(`${c.name}: authorization server metadata not found`);
	const meta: Meta = {
		resource: prm.resource || c.url,
		scopes: prm.scopes_supported ?? [],
		authorization_endpoint: as.authorization_endpoint,
		token_endpoint: as.token_endpoint,
		registration_endpoint: as.registration_endpoint
	};
	metaCache.set(id, meta);
	return meta;
}

async function clientFor(id: string, meta: Meta, redirect: string): Promise<Client> {
	const store = load();
	const key = `${id}|${redirect}`;
	if (store.clients[key]) return store.clients[key];
	if (!meta.registration_endpoint) throw new Error(`${connector(id).name} does not support dynamic client registration`);
	const reg = await json(meta.registration_endpoint, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			client_name: 'Agent Hub',
			redirect_uris: [redirect],
			grant_types: ['authorization_code', 'refresh_token'],
			response_types: ['code'],
			token_endpoint_auth_method: 'none',
			application_type: 'web'
		})
	});
	const client: Client = { client_id: reg.client_id, client_secret: reg.client_secret, redirect_uri: redirect };
	store.clients[key] = client;
	save(store);
	return client;
}

/** Begin the browser login; returns the provider URL to open. */
export async function startLogin(id: string, origin: string) {
	const redirect = `${origin}/api/connectors/callback`;
	const meta = await discover(id);
	const client = await clientFor(id, meta, redirect);
	const verifier = b64url(randomBytes(32));
	const state = b64url(randomBytes(16));
	for (const [k, v] of pending) if (Date.now() - v.at > 15 * 60_000) pending.delete(k);
	pending.set(state, { id, verifier, redirect, at: Date.now() });
	const url = new URL(meta.authorization_endpoint);
	url.search = new URLSearchParams({
		response_type: 'code',
		client_id: client.client_id,
		redirect_uri: redirect,
		state,
		code_challenge: b64url(createHash('sha256').update(verifier).digest()),
		code_challenge_method: 'S256',
		resource: meta.resource,
		...(meta.scopes.length ? { scope: meta.scopes.join(' ') } : {})
	}).toString();
	return { url: url.toString() };
}

async function tokenRequest(id: string, meta: Meta, client: Client, params: Record<string, string>) {
	const body = new URLSearchParams({ client_id: client.client_id, resource: meta.resource, ...params });
	if (client.client_secret) body.set('client_secret', client.client_secret);
	const t = await json(meta.token_endpoint, {
		method: 'POST',
		headers: { 'content-type': 'application/x-www-form-urlencoded', accept: 'application/json' },
		body
	});
	if (!t?.access_token) throw new Error(`${connector(id).name}: no access token returned`);
	return t;
}

/** Finish the login from the provider redirect. */
export async function finishLogin(state: string, code: string) {
	const p = pending.get(state);
	if (!p) throw new Error('This sign-in link expired. Start again from the hub.');
	pending.delete(state);
	const meta = await discover(p.id);
	const client = await clientFor(p.id, meta, p.redirect);
	const t = await tokenRequest(p.id, meta, client, {
		grant_type: 'authorization_code',
		code,
		redirect_uri: p.redirect,
		code_verifier: p.verifier
	});
	const store = load();
	store.tokens[p.id] = {
		access_token: t.access_token,
		refresh_token: t.refresh_token,
		expires_at: t.expires_in ? Date.now() + Number(t.expires_in) * 1000 : null,
		scope: t.scope,
		connected_at: Date.now()
	};
	(store.tokens[p.id] as Token & { client: string }).client = `${p.id}|${p.redirect}`;
	save(store);
	return p.id;
}

/** A valid access token, refreshed if it is about to expire; null when not connected. */
export async function accessToken(id: string): Promise<string | null> {
	const store = load();
	const t = store.tokens[id] as (Token & { client?: string }) | undefined;
	if (!t) return null;
	if (!t.expires_at || t.expires_at - Date.now() > 120_000) return t.access_token;
	if (!t.refresh_token || !t.client || !store.clients[t.client]) return t.expires_at > Date.now() ? t.access_token : null;
	try {
		const meta = await discover(id);
		const r = await tokenRequest(id, meta, store.clients[t.client], { grant_type: 'refresh_token', refresh_token: t.refresh_token });
		t.access_token = r.access_token;
		if (r.refresh_token) t.refresh_token = r.refresh_token;
		t.expires_at = r.expires_in ? Date.now() + Number(r.expires_in) * 1000 : null;
		save(store);
		return t.access_token;
	} catch (e) {
		console.warn(`refresh failed for ${id}:`, e);
		return (t.expires_at ?? 0) > Date.now() ? t.access_token : null;
	}
}

export function disconnect(id: string) {
	const store = load();
	delete store.tokens[id];
	save(store);
}

export function connectorStatus(): ConnectorStatus[] {
	const store = load();
	return CONNECTORS.map((c) => {
		const t = store.tokens[c.id];
		const expired = !!t?.expires_at && t.expires_at < Date.now() && !t.refresh_token;
		return { ...c, connected: !!t && !expired, connectedAt: t?.connected_at ?? null };
	});
}

/** Tokens for the given connectors (connected ones only). */
export async function tokensFor(ids: string[]) {
	const out: Record<string, string> = {};
	for (const id of ids) {
		const tok = await accessToken(id).catch(() => null);
		if (tok) out[id] = tok;
	}
	return out;
}
