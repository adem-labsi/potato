import { json } from '@sveltejs/kit';
import { find, list, rootDir } from '#lib/server/files.ts';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = async ({ url, locals }) => {
	const who = locals.user!;
	const root = url.searchParams.get('root') || 'me';
	const path = url.searchParams.get('path') || '';
	const exts = url.searchParams.get('find');
	try {
		if (exts) return json({ root, files: await find(root, exts.split(',').filter(Boolean), who) });
		return json({ root, path, base: displayBase(root, who.username), entries: await list(root, path, who) });
	} catch (e) {
		return json({ error: e instanceof Error ? e.message : String(e) }, { status: 400 });
	}
	function displayBase(r: string, u: string) {
		rootDir(r, who); // validates access
		return r === 'me' ? `/users/${u}` : r === 'shared' ? '/shared' : r === 'scratchpad' ? `/scratchpad/${u}` : '/users';
	}
};
