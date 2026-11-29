import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { error } from '@sveltejs/kit';
import { appById } from '#lib/artcraft.ts';
import { ARTCRAFT_DIR } from '#lib/server/artcraft.ts';
import type { RequestHandler } from './$types';

/** The app's 128px icon from its Linux release (works for apps without a web build too). */
export const GET: RequestHandler = async ({ params }) => {
	if (!appById(params.app)) error(404, 'Unknown app');
	const png = await readFile(join(ARTCRAFT_DIR, 'icons', `${params.app}.png`)).catch(() => null);
	if (!png) error(404, 'No icon');
	return new Response(png, { headers: { 'content-type': 'image/png', 'cache-control': 'public, max-age=86400' } });
};
