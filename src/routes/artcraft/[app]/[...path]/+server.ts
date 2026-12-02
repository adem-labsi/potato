import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import { extname, join, resolve, sep } from 'node:path';
import { Readable } from 'node:stream';
import { error, redirect } from '@sveltejs/kit';
import { appById } from '#lib/artcraft.ts';
import { webDir } from '#lib/server/artcraft.ts';
import type { RequestHandler } from './$types';

// relative asset URLs inside each app need /artcraft/<app>/ to keep its slash
export const trailingSlash = 'ignore';

const TYPES: Record<string, string> = {
	'.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
	'.wasm': 'application/wasm', '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.svg': 'image/svg+xml',
	'.png': 'image/png', '.ico': 'image/x-icon', '.jpg': 'image/jpeg', '.webp': 'image/webp', '.ttf': 'font/ttf',
	'.otf': 'font/otf', '.woff2': 'font/woff2', '.txt': 'text/plain; charset=utf-8', '.md': 'text/plain; charset=utf-8'
};

export const GET: RequestHandler = async ({ params, url, request }) => {
	const app = appById(params.app);
	if (!app?.web) error(404, 'No web build for this app');
	if (!params.path && !url.pathname.endsWith('/')) redirect(308, `${url.pathname}/${url.search}`);

	const base = resolve(webDir(app.id));
	let full = resolve(base, '.' + sep + (params.path || 'index.html'));
	if (!full.startsWith(base + sep)) error(400, 'Bad path');
	let s = await stat(full).catch(() => null);
	// PhotoCraft's split build loads app/photocraft-web.js, which imports ./snippets/… relative to
	// app/, but the release ships snippets/ only at the top level: serve those from there.
	const snip = params.path?.match(/^[^/]+\/(snippets\/.+)$/);
	if (!s && snip) {
		full = resolve(base, '.' + sep + snip[1]);
		if (!full.startsWith(base + sep)) error(400, 'Bad path');
		s = await stat(full).catch(() => null);
	}
	if (!s?.isFile()) error(404, 'Not found');

	const ext = extname(full).toLowerCase();
	const isIndex = ext === '.html';
	const accept = request.headers.get('accept-encoding') ?? '';
	let file = full;
	let encoding: string | null = null;
	for (const [enc, suffix] of [['br', '.br'], ['gzip', '.gz']] as const) {
		if (accept.includes(enc) && (await stat(full + suffix).catch(() => null))?.isFile()) {
			file = full + suffix;
			encoding = enc;
			break;
		}
	}
	const size = (await stat(file)).size;
	const headers: Record<string, string> = {
		'content-type': TYPES[ext] ?? 'application/octet-stream',
		'content-length': String(size),
		'cache-control': isIndex ? 'no-cache' : 'public, max-age=31536000, immutable',
		'cross-origin-opener-policy': 'same-origin',
		'x-content-type-options': 'nosniff',
		vary: 'accept-encoding'
	};
	if (encoding) headers['content-encoding'] = encoding;
	return new Response(Readable.toWeb(createReadStream(file)) as ReadableStream, { headers });
};

export const HEAD = GET;
