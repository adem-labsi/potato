import { redirect } from '@sveltejs/kit';
import { COOKIE } from '#lib/server/auth.ts';
import type { RequestHandler } from './$types';

export const POST: RequestHandler = ({ cookies, url }) => {
	// same attributes as when the cookie was set: a `Secure` delete is ignored by browsers on plain http
	cookies.delete(COOKIE, { path: '/', httpOnly: true, sameSite: 'lax', secure: url.protocol === 'https:' });
	redirect(303, '/login');
};
