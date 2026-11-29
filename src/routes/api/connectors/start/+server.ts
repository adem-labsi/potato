import { error } from '@sveltejs/kit';
import { startLogin } from '#lib/server/connectors.ts';
import type { RequestHandler } from './$types';

/** Opens the provider's sign-in page (OAuth with PKCE; the hub registers itself as the client). */
export const GET: RequestHandler = async ({ url, locals }) => {
	if (locals.user?.role !== 'admin') return new Response('Only an admin can connect online services.', { status: 403 });
	let target: string;
	try {
		target = (await startLogin(url.searchParams.get('id') ?? '', url.origin)).url;
	} catch (e) {
		error(502, e instanceof Error ? e.message : String(e));
	}
	// external URL: SvelteKit's redirect() only allows same-origin targets
	return new Response(null, { status: 302, headers: { location: target, 'cache-control': 'no-store' } });
};
