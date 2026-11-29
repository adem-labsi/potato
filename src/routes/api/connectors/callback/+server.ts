import { finishLogin } from '#lib/server/connectors.ts';
import { hub } from '#lib/server/hub.ts';
import { CONNECTORS } from '#lib/connectors.ts';
import type { RequestHandler } from './$types';

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

function page(title: string, body: string, ok: boolean) {
	return new Response(
		`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(title)}</title>
<style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#1b1b1b;color:#ededed;font:14px/1.5 Inter,system-ui,sans-serif}
main{background:#2a2a2a;border:1px solid #3a3a3a;border-radius:6px;padding:24px 28px;max-width:420px}
h1{font-size:16px;margin:0 0 8px;color:${ok ? '#8fb3ff' : '#ff8a8a'}}p{margin:0 0 16px;color:#b5b5b5}
a{display:inline-block;background:#4074e0;color:#fff;text-decoration:none;padding:6px 14px;border-radius:999px;font-weight:600}</style>
<main><h1>${esc(title)}</h1><p>${esc(body)}</p><a href="/apps">Back to Agent Hub</a></main>
<script>try{window.opener&&window.opener.postMessage({type:'agent-hub:connector',ok:${ok}},location.origin);${ok ? 'setTimeout(()=>window.close(),1200)' : ''}}catch(e){}</script>`,
		{ status: ok ? 200 : 400, headers: { 'content-type': 'text/html; charset=utf-8' } }
	);
}

export const GET: RequestHandler = async ({ url, locals }) => {
	if (locals.user?.role !== 'admin') return new Response('Only an admin can connect online services.', { status: 403 });
	const err = url.searchParams.get('error');
	if (err) return page('Sign-in cancelled', url.searchParams.get('error_description') || err, false);
	try {
		const id = await finishLogin(url.searchParams.get('state') ?? '', url.searchParams.get('code') ?? '');
		hub.changed();
		const name = CONNECTORS.find((c) => c.id === id)?.name ?? id;
		return page(`Connected to ${name}`, 'Agents you allow can now use it. This tab closes by itself.', true);
	} catch (e) {
		return page('Could not connect', e instanceof Error ? e.message : String(e), false);
	}
};
