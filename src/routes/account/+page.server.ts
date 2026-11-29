import { fail } from '@sveltejs/kit';
import { COOKIE, SESSION_DAYS, newSession } from '#lib/server/auth.ts';
import { authenticate, setPassword } from '#lib/server/users.ts';
import type { Actions } from './$types';

export const actions: Actions = {
	default: async ({ request, locals, cookies, url }) => {
		const f = await request.formData();
		const me = locals.user!.username;
		const next = String(f.get('next') ?? '');
		if (!authenticate(me, String(f.get('current') ?? ''))) return fail(400, { error: 'Current password is wrong.' });
		if (next !== String(f.get('confirm') ?? '')) return fail(400, { error: 'The new passwords don’t match.' });
		try {
			setPassword(me, next);
		} catch (e) {
			return fail(400, { error: e instanceof Error ? e.message : String(e) });
		}
		// other sessions end; keep this one signed in
		cookies.set(COOKIE, newSession(me), { path: '/', httpOnly: true, sameSite: 'lax', secure: url.protocol === 'https:', maxAge: SESSION_DAYS * 86_400 });
		return { ok: 'Password changed. Your other sessions were signed out.' };
	}
};
