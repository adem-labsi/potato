#!/usr/bin/env node
/**
 * Install the ArtCraft release binaries listed in releases.txt — Node.js only, no curl/unzip/brotli,
 * HTTPS only (works where port 80 is blocked):
 *   OUT/bin/<app>-cli        headless CLI / MCP server used by the agents
 *   OUT/icons/<app>.png      the app's 128px icon
 *   OUT/web/<app>/           WebAssembly build served to the browser (precompressed .br/.gz)
 * Every download is checked against its release's SHA256SUMS.txt. Downloads are cached in
 * $ARTCRAFT_CACHE (default /cache when writable) so rebuilds fetch nothing.
 *
 *   node artcraft/fetch.mjs artcraft/releases.txt /opt/artcraft
 */
import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream, existsSync, readFileSync } from 'node:fs';
import { access, chmod, constants, mkdir, mkdtemp, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, normalize, sep } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import zlib from 'node:zlib';

const [list = 'artcraft/releases.txt', OUT = '/opt/artcraft'] = process.argv.slice(2);
const JOBS = Number(process.env.ARTCRAFT_JOBS || 6);
/** files larger than this download as SEGMENTS parallel byte ranges */
const SEGMENT_MIN = 16 * 1024 * 1024;
const SEGMENTS = Number(process.env.ARTCRAFT_SEGMENTS || 4);

async function cacheRoot() {
	for (const dir of [process.env.ARTCRAFT_CACHE, '/cache'].filter(Boolean)) {
		try {
			await mkdir(dir, { recursive: true });
			await access(dir, constants.W_OK);
			return dir;
		} catch {
			/* not usable */
		}
	}
	return mkdtemp(join(tmpdir(), 'artcraft-'));
}

// ------------------------------------------------------------------ download + verify
/** Download with resume: a dropped connection continues from the bytes already written (HTTP Range). */
async function download(url, dest, tries = Number(process.env.ARTCRAFT_RETRIES || 10)) {
	const part = `${dest}.part`;
	let lastErr = null;
	for (let i = 1; i <= tries; i++) {
		const have = existsSync(part) ? (await stat(part)).size : 0;
		try {
			const res = await fetch(url, {
				redirect: 'follow',
				headers: have ? { range: `bytes=${have}-` } : {},
				signal: AbortSignal.timeout(30 * 60_000)
			});
			if (res.status === 416) {
				// already complete
				await rename(part, dest);
				return;
			}
			if (!res.ok || !res.body) throw new Error(`HTTP ${res.status}`);
			const resumed = have > 0 && res.status === 206;
			await pipeline(Readable.fromWeb(res.body), createWriteStream(part, { flags: resumed ? 'a' : 'w' }));
			await rename(part, dest);
			return;
		} catch (e) {
			lastErr = e;
			const why = e?.cause?.code || e?.cause?.message || e?.message || String(e);
			const now = existsSync(part) ? (await stat(part)).size : 0;
			console.error(`    retry ${i}/${tries} ${url.split('/').pop()}: ${why} (have ${(now / 1048576).toFixed(1)} MB)`);
			await new Promise((r) => setTimeout(r, Math.min(8_000, 1000 * i)));
		}
	}
	const why = lastErr?.cause?.code || lastErr?.message || String(lastErr);
	throw new Error(`download failed after ${tries} tries: ${url}: ${why}`);
}

/** Total size if the server supports byte ranges (GitHub release assets do), else null. */
async function rangedSize(url) {
	try {
		const res = await fetch(url, { redirect: 'follow', headers: { range: 'bytes=0-0' }, signal: AbortSignal.timeout(30_000) });
		await res.body?.cancel();
		const m = res.status === 206 ? res.headers.get('content-range')?.match(/\/(\d+)$/) : null;
		return m ? Number(m[1]) : null;
	} catch {
		return null;
	}
}

/** Download one byte range [start, end] into `part`, resuming from what's already there. */
async function downloadRange(url, part, start, end, tries) {
	const want = end - start + 1;
	for (let i = 1; ; i++) {
		const have = existsSync(part) ? (await stat(part)).size : 0;
		if (have >= want) return;
		try {
			const res = await fetch(url, { redirect: 'follow', headers: { range: `bytes=${start + have}-${end}` }, signal: AbortSignal.timeout(30 * 60_000) });
			if (res.status !== 206 || !res.body) throw new Error(`HTTP ${res.status}`);
			await pipeline(Readable.fromWeb(res.body), createWriteStream(part, { flags: 'a' }));
		} catch (e) {
			if (i >= tries) throw new Error(`${e?.cause?.code || e?.message || e} after ${tries} tries`);
			await new Promise((r) => setTimeout(r, Math.min(8_000, 1000 * i)));
		}
	}
}

/** Big files: SEGMENTS parallel ranges, each resuming on its own, then joined. Falls back to one stream. */
async function downloadFast(url, dest, tries = Number(process.env.ARTCRAFT_RETRIES || 10)) {
	const size = await rangedSize(url);
	if (!size || size < SEGMENT_MIN || SEGMENTS < 2) return download(url, dest, tries);
	const step = Math.ceil(size / SEGMENTS);
	const parts = Array.from({ length: SEGMENTS }, (_, k) => ({
		file: `${dest}.seg${k}`,
		start: k * step,
		end: Math.min(size, (k + 1) * step) - 1
	})).filter((p) => p.start <= p.end);
	await Promise.all(parts.map((p) => downloadRange(url, p.file, p.start, p.end, tries)));
	const out = createWriteStream(`${dest}.part`);
	for (const p of parts) await pipeline(createReadStream(p.file), out, { end: false });
	await new Promise((r, j) => out.end((e) => (e ? j(e) : r())));
	if ((await stat(`${dest}.part`)).size !== size) throw new Error(`size mismatch for ${url}`);
	await rename(`${dest}.part`, dest);
	await Promise.all(parts.map((p) => rm(p.file, { force: true })));
}

async function sha256(file) {
	const h = createHash('sha256');
	await pipeline(createReadStream(file), h);
	return h.digest('hex');
}

/** Get `name` into `dir`, reusing a cached copy whose checksum still matches. */
async function fetchVerified(base, dir, name, sums) {
	const want = sums.get(name);
	if (!want) throw new Error(`no checksum for ${name} in SHA256SUMS.txt`);
	const file = join(dir, name);
	if (existsSync(file) && (await sha256(file)) === want) return file;
	await downloadFast(`${base}/${name}`, file);
	const got = await sha256(file);
	if (got !== want) {
		await rm(file, { force: true });
		throw new Error(`checksum mismatch for ${name}`);
	}
	return file;
}

function parseSums(text) {
	const m = new Map();
	for (const line of text.split('\n')) {
		const [hash, file] = line.trim().split(/\s+\*?/);
		if (hash && file && /^[0-9a-f]{64}$/.test(hash)) m.set(file.replace(/^\*/, ''), hash);
	}
	return m;
}

// ------------------------------------------------------------------ tar.gz (streaming)
/** Extract the entries `wanted` maps (archive path → destination file) from a .tar.gz. */
async function extractFromTarGz(tgz, wanted) {
	const left = new Map(wanted);
	let buf = Buffer.alloc(0);
	let longName = null;
	let paxPath = null;
	let entry = null; // { remaining, pad, out?: WriteStream, name }
	const gunzip = createReadStream(tgz).pipe(zlib.createGunzip());

	const str = (b, s, e) => b.subarray(s, e).toString('utf8').replace(/\0.*$/s, '');
	const oct = (b, s, e) => parseInt(str(b, s, e).trim() || '0', 8);

	for await (const chunk of gunzip) {
		buf = buf.length ? Buffer.concat([buf, chunk]) : chunk;
		for (;;) {
			if (entry) {
				if (entry.remaining > 0) {
					if (!buf.length) break;
					const take = Math.min(entry.remaining, buf.length);
					const part = buf.subarray(0, take);
					if (entry.out) {
						if (!entry.out.write(part)) await new Promise((r) => entry.out.once('drain', r));
					} else if (entry.collect) entry.collect.push(Buffer.from(part));
					entry.remaining -= take;
					buf = buf.subarray(take);
					if (entry.remaining > 0) break;
				}
				if (buf.length < entry.pad) break;
				buf = buf.subarray(entry.pad);
				const done = entry;
				entry = null;
				if (done.out) await new Promise((r, j) => done.out.end((e) => (e ? j(e) : r())));
				if (done.kind === 'L') longName = Buffer.concat(done.collect).toString('utf8').replace(/\0.*$/s, '');
				if (done.kind === 'x') {
					const m = Buffer.concat(done.collect).toString('utf8').match(/\d+ path=([^\n]*)\n/);
					if (m) paxPath = m[1];
				}
				if (!left.size) return;
				continue;
			}
			if (buf.length < 512) break;
			const h = buf.subarray(0, 512);
			buf = buf.subarray(512);
			if (h.every((x) => x === 0)) continue; // end-of-archive padding
			const type = String.fromCharCode(h[156] || 48);
			const size = oct(h, 124, 136);
			const prefix = str(h, 345, 500);
			let name = longName ?? paxPath ?? (prefix ? `${prefix}/${str(h, 0, 100)}` : str(h, 0, 100));
			if (type !== 'L' && type !== 'x') longName = paxPath = null;
			const pad = (512 - (size % 512)) % 512;
			if (type === 'L' || type === 'x') entry = { remaining: size, pad, collect: [], kind: type };
			else if ((type === '0' || type === '\0') && left.has(name)) {
				const dest = left.get(name);
				left.delete(name);
				await mkdir(dirname(dest), { recursive: true });
				entry = { remaining: size, pad, out: createWriteStream(dest), name };
			} else entry = { remaining: size, pad };
		}
	}
	if (left.size) throw new Error(`not found in ${tgz}: ${[...left.keys()].join(', ')}`);
}

// ------------------------------------------------------------------ zip
/** Extract every file under `prefix/` of a .zip into `dest` (no zip64; release zips are small). */
async function extractZip(file, prefix, dest) {
	const z = await readFile(file);
	let eocd = -1;
	for (let i = z.length - 22; i >= Math.max(0, z.length - 65557); i--)
		if (z.readUInt32LE(i) === 0x06054b50) {
			eocd = i;
			break;
		}
	if (eocd < 0) throw new Error(`${file}: not a zip`);
	const count = z.readUInt16LE(eocd + 10);
	let p = z.readUInt32LE(eocd + 16);
	const root = normalize(dest) + sep;
	for (let n = 0; n < count; n++) {
		if (z.readUInt32LE(p) !== 0x02014b50) throw new Error(`${file}: bad central directory`);
		const method = z.readUInt16LE(p + 10);
		const csize = z.readUInt32LE(p + 20);
		const nlen = z.readUInt16LE(p + 28);
		const xlen = z.readUInt16LE(p + 30);
		const clen = z.readUInt16LE(p + 32);
		const lho = z.readUInt32LE(p + 42);
		const name = z.subarray(p + 46, p + 46 + nlen).toString('utf8');
		p += 46 + nlen + xlen + clen;
		if (csize === 0xffffffff || lho === 0xffffffff) throw new Error(`${file}: zip64 not supported`);
		if (name.endsWith('/') || !name.startsWith(`${prefix}/`)) continue;
		const rel = name.slice(prefix.length + 1);
		const out = normalize(join(dest, rel));
		if (!out.startsWith(root)) throw new Error(`${file}: unsafe path ${name}`);
		const start = lho + 30 + z.readUInt16LE(lho + 26) + z.readUInt16LE(lho + 28);
		const data = z.subarray(start, start + csize);
		const body = method === 0 ? data : method === 8 ? zlib.inflateRawSync(data) : null;
		if (!body) throw new Error(`${file}: unsupported compression ${method} for ${name}`);
		await mkdir(dirname(out), { recursive: true });
		await writeFile(out, body);
	}
}

/** Precompress the big text/wasm assets so the hub can send Content-Encoding br/gzip. */
async function precompress(dir) {
	for (const ent of await readdir(dir, { withFileTypes: true, recursive: true })) {
		if (!ent.isFile() || !/\.(wasm|js|html|ttf)$/.test(ent.name)) continue;
		const f = join(ent.parentPath ?? ent.path, ent.name);
		if ((await stat(f)).size < 1024) continue;
		const data = await readFile(f);
		await writeFile(`${f}.br`, zlib.brotliCompressSync(data, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 5 } }));
		await writeFile(`${f}.gz`, zlib.gzipSync(data, { level: 6 }));
	}
}

// ------------------------------------------------------------------ latest stable release
/** Resolve the latest stable (non-prerelease) GitHub release of an app. */
async function latestVersion(app) {
	const repo = `https://github.com/storytold/${app}`;
	const cacheKey = join(await cacheRoot(), '_latest', `${app}.json`);
	let lastErr = null;
	for (const attempt of [0, 1]) {
		try {
			// GitHub's /releases/latest redirects to /releases/tag/vX.Y.Z and skips prereleases.
			const res = await fetch(`${repo}/releases/latest`, {
				redirect: 'follow',
				headers: { 'user-agent': 'agent-hub-artcraft-fetch' },
				signal: AbortSignal.timeout(60_000)
			});
			if (!res.ok) throw new Error(`HTTP ${res.status}`);
			const tag = res.url.match(/\/releases\/tag\/([^/?#]+)/)?.[1];
			if (tag) {
				const ver = decodeURIComponent(tag).replace(/^v/i, '');
				if (!/^\d+\.\d+/.test(ver)) throw new Error(`unexpected tag ${tag}`);
				await mkdir(dirname(cacheKey), { recursive: true });
				await writeFile(cacheKey, JSON.stringify({ app, version: ver, resolvedAt: Date.now() }));
				return ver;
			}
			throw new Error(`could not read release tag from ${res.url}`);
		} catch (e) {
			lastErr = e;
			await new Promise((r) => setTimeout(r, 1500 * (attempt + 1)));
		}
	}
	throw new Error(`could not resolve latest stable release for ${app}: ${lastErr?.message || lastErr}`);
}

// ------------------------------------------------------------------ per app
async function installApp(cache, app, _pinned, web) {
	// Always resolve the latest stable release (never trust a pinned/stale version).
	const ver = await latestVersion(app);
	const cli = join(OUT, 'bin', `${app}-cli`);
	const icon = join(OUT, 'icons', `${app}.png`);
	const versionFile = join(OUT, 'bin', `.${app}.version`);
	const haveVer = existsSync(versionFile) ? (await readFile(versionFile, 'utf8')).trim() : '';
	if (haveVer === ver && existsSync(cli) && (web !== 'yes' || existsSync(join(OUT, 'web', app, 'index.html')))) {
		console.log(`  ✓ ${app} ${ver} (already installed, latest stable)`);
		return;
	}
	const base = `https://github.com/storytold/${app}/releases/download/v${ver}`;
	const dir = join(cache, app, ver);
	await mkdir(dir, { recursive: true });
	const sumsFile = join(dir, 'SHA256SUMS.txt');
	// always refresh SHA256SUMS for a freshly resolved latest version (and drop stale/empty copies)
	if (!existsSync(sumsFile) || !(await stat(sumsFile)).size) await download(`${base}/SHA256SUMS.txt`, sumsFile);
	const sums = parseSums(await readFile(sumsFile, 'utf8'));

	const root = `${app}-${ver}-linux-x86_64`;
	const tgz = await fetchVerified(base, dir, `${root}.tar.gz`, sums);
	await extractFromTarGz(tgz, new Map([[`${root}/bin/${app}-cli`, cli]]));
	await chmod(cli, 0o755);
	await extractFromTarGz(tgz, new Map([[`${root}/share/icons/hicolor/128x128/apps/ai.storyteller.${app}.png`, icon]])).catch(() =>
		rm(icon, { force: true })
	);
	await writeFile(versionFile, `${ver}\n`);

	if (web === 'yes') {
		const zip = await fetchVerified(base, dir, `${app}-web-${ver}.zip`, sums);
		const target = join(OUT, 'web', app);
		await rm(target, { recursive: true, force: true });
		await extractZip(zip, `${app}-web-${ver}`, target);
		await writeFile(join(target, '.version'), `${ver}\n`);
		await precompress(target);
	} else {
		await rm(join(OUT, 'web', app), { recursive: true, force: true }).catch(() => {});
	}
	console.log(`  ✓ ${app} ${ver} (latest stable)`);
}

const apps = readFileSync(list, 'utf8')
	.split('\n')
	.map((l) => l.trim())
	.filter((l) => l && !l.startsWith('#'))
	.map((l) => l.split(/\s+/))
	.filter((f) => f.length >= 3);

const cache = await cacheRoot();
await mkdir(join(OUT, 'bin'), { recursive: true });
await mkdir(join(OUT, 'web'), { recursive: true });
let failed = 0;
const queue = [...apps];
await Promise.all(
	Array.from({ length: Math.min(JOBS, queue.length) }, async () => {
		for (let a; (a = queue.shift()); ) {
			try {
				await installApp(cache, ...a);
			} catch (e) {
				failed++;
				console.error(`  ✗ ${a[0]} ${a[1]}: ${e.message}`);
			}
		}
	})
);
if (failed) {
	console.error(`${failed} app(s) failed`);
	process.exit(1);
}
console.log(`ArtCraft installed in ${OUT} (${apps.length} apps)`);
