import { createReadStream, createWriteStream } from 'node:fs';
import { mkdir, rename, stat } from 'node:fs/promises';
import { basename, dirname, extname } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { json } from '@sveltejs/kit';
import { Readable } from 'node:stream';
import { error } from '@sveltejs/kit';
import { safePath } from '#lib/server/files.ts';
import { viewer } from '#lib/server/projects.ts';
import type { RequestHandler } from './$types';

const TYPES: Record<string, string> = {
	'.txt': 'text/plain; charset=utf-8', '.md': 'text/plain; charset=utf-8', '.log': 'text/plain; charset=utf-8',
	'.json': 'application/json', '.csv': 'text/plain; charset=utf-8', '.html': 'text/plain; charset=utf-8',
	'.js': 'text/plain; charset=utf-8', '.ts': 'text/plain; charset=utf-8', '.py': 'text/plain; charset=utf-8',
	'.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif',
	'.webp': 'image/webp', '.pdf': 'application/pdf', '.mp4': 'video/mp4', '.webm': 'video/webm', '.mp3': 'audio/mpeg', '.wav': 'audio/wav'
};

export const GET: RequestHandler = async ({ url, locals }) => {
	let full: string;
	if ((url.searchParams.get('root') || 'me') !== 'me') error(403, 'Only project files can be opened');
	try {
		full = safePath('me', url.searchParams.get('path') || '', viewer(locals.user!));
	} catch (e) {
		error(400, e instanceof Error ? e.message : String(e));
	}
	const s = await stat(full).catch(() => null);
	if (!s || !s.isFile()) error(404, 'Not found');
	const type = TYPES[extname(full).toLowerCase()];
	const download = url.searchParams.has('download') || !type;
	return new Response(Readable.toWeb(createReadStream(full)) as ReadableStream, {
		headers: {
			'content-type': type || 'application/octet-stream',
			'content-length': String(s.size),
			// svg/html are never rendered as active content from here
			'content-security-policy': "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; sandbox",
			'x-content-type-options': 'nosniff',
			'content-disposition': `${download ? 'attachment' : 'inline'}; filename*=UTF-8''${encodeURIComponent(basename(full))}`
		}
	});
};

/** Write a file into the project (app saves, uploads, chat attachments). */
export const PUT: RequestHandler = async ({ url, request, locals }) => {
	const root = url.searchParams.get('root') || 'me';
	if (root !== 'me') error(403, 'Only project files can be written');
	let full: string;
	try {
		// uploads name their project, so they finish even if the user switches meanwhile
		full = safePath(root, url.searchParams.get('path') || '', viewer(locals.user!, url.searchParams.get('project')));
	} catch (e) {
		error(400, e instanceof Error ? e.message : String(e));
	}
	if (!request.body || !basename(full)) error(400, 'Missing file');
	await mkdir(dirname(full), { recursive: true });
	const tmp = `${full}.part-${Date.now()}`;
	await pipeline(Readable.fromWeb(request.body as import('node:stream/web').ReadableStream), createWriteStream(tmp));
	await rename(tmp, full);
	return json({ ok: true, size: (await stat(full)).size });
};
