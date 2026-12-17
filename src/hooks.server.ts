import { json, redirect } from '@sveltejs/kit';
import type { Handle } from '@sveltejs/kit/hooks';
import { COOKIE, sessionUser } from '#lib/server/auth.ts';
import { hub } from '#lib/server/hub.ts';
import { activeProjectId } from '#lib/server/projects.ts';

const PUBLIC = ['/login', '/favicon'];

export const handle: Handle = async ({ event, resolve }) => {
	const path = event.url.pathname;
	event.locals.user = sessionUser(event.cookies.get(COOKIE));
	// a running agent calling back with its per-run token (agent-to-agent messaging only)
	event.locals.run = hub.runContext(event.request.headers.get('x-agent-hub-token'));

	if (!event.locals.user && !PUBLIC.some((p) => path.startsWith(p))) {
		if (event.locals.run && path === '/api/action' && event.request.method === 'POST') return resolve(event);
		if (path.startsWith('/api/') || path.startsWith('/artcraft')) return json({ error: 'Sign in first' }, { status: 401 });
		redirect(303, `/login?next=${encodeURIComponent(path + event.url.search)}`);
	}
	if (path.startsWith('/admin') && event.locals.user?.role !== 'admin') {
		if (path.startsWith('/api/')) return json({ error: 'Admins only' }, { status: 403 });
		redirect(303, '/');
	}

	// chat, files and apps only exist inside a selected project
	if (event.locals.user && !activeProjectId(event.locals.user.username)) {
		if (path.startsWith('/artcraft/')) return json({ error: 'Select a project first' }, { status: 403 });
		if (path === '/' || /^\/(files|apps)(\/|$)/.test(path)) redirect(303, '/projects');
	}

	const res = await resolve(event);
	res.headers.set('x-content-type-options', 'nosniff');
	res.headers.set('referrer-policy', 'same-origin');
	// the hub may frame its own ArtCraft apps, nobody else may frame the hub
	if (!res.headers.has('content-security-policy')) res.headers.set('content-security-policy', "frame-ancestors 'self'");
	return res;
};
