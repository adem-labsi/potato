import { fail, redirect } from '@sveltejs/kit';
import { COOKIE, SESSION_DAYS, newSession } from '#lib/server/auth.ts';
import { authenticate, markLogin } from '#lib/server/users.ts';
import { setActiveProject } from '#lib/server/projects.ts';
import type { Actions, PageServerLoad } from './$types';

const safeNext = (n: string | null) => (n && n.startsWith('/') && !n.startsWith('//') ? n : '/');

export const load: PageServerLoad = ({ locals, url }) => {
	if (locals.user) redirect(303, safeNext(url.searchParams.get('next')));
};

export const actions: Actions = {
	default: async ({ request, cookies, url }) => {
		const form = await request.formData();
		const username = String(form.get('username') ?? '').trim().toLowerCase();
		const user = authenticate(username, String(form.get('password') ?? ''));
		if (!user) {
			await new Promise((r) => setTimeout(r, 800)); // slow down guessing
			return fail(401, { username, error: 'Wrong username or password.' });
		}
		markLogin(user.username);
		cookies.set(COOKIE, newSession(user.username), {
			path: '/',
			httpOnly: true,
			sameSite: 'lax',
			secure: url.protocol === 'https:',
			maxAge: SESSION_DAYS * 86_400
		});
		// every sign-in starts by selecting or creating a project
		setActiveProject(user.username, null);
		redirect(303, '/projects');
	}
};
