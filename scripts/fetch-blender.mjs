#!/usr/bin/env node
/**
 * Install the latest stable Blender (Linux x64) into OUT (default /opt/blender).
 * Resolves the newest stable release directory + file from https://download.blender.org/release/,
 * downloads the .tar.xz (resumable, cached), verifies its sha256 and extracts it with tar+xz.
 *   node scripts/fetch-blender.mjs [OUT]
 * Skips everything when OUT already holds that exact version.
 */
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream, existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { access, constants, mkdir, mkdtemp, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';

const OUT = process.argv[2] || process.env.BLENDER_DIR || '/opt/blender';
const RELEASE_URL = 'https://download.blender.org/release/';

async function fetchText(url, tries = 4) {
	let lastErr;
	for (let i = 1; i <= tries; i++) {
		try {
			const res = await fetch(url, { signal: AbortSignal.timeout(60_000), headers: { 'user-agent': 'agent-hub-blender-fetch' } });
			if (!res.ok) throw new Error(`HTTP ${res.status}`);
			return await res.text();
		} catch (e) {
			lastErr = e;
			await new Promise((r) => setTimeout(r, 1000 * i));
		}
	}
	throw new Error(`fetch ${url} failed: ${lastErr?.message || lastErr}`);
}

function cmpVer(a, b) {
	const pa = a.split('.').map(Number);
	const pb = b.split('.').map(Number);
	for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
		const d = (pa[i] ?? 0) - (pb[i] ?? 0);
		if (d) return d;
	}
	return 0;
}

async function latestStable() {
	const index = await fetchText(RELEASE_URL);
	const dirs = [...index.matchAll(/href="(Blender(\d+)\.(\d+))\/"/g)]
		.map((m) => ({ dir: m[1], major: Number(m[2]), minor: Number(m[3]) }))
		.filter((d) => d.major >= 3)
		.sort((a, b) => b.major - a.major || b.minor - a.minor);
	if (!dirs.length) throw new Error('No Blender release directories found');
	// try newest directories until one has a stable linux-x64 tarball
	for (const d of dirs.slice(0, 4)) {
		const page = await fetchText(`${RELEASE_URL}${d.dir}/`);
		const files = [...page.matchAll(/href="(blender-(\d+\.\d+\.\d+)-linux-x64\.tar\.xz)"/g)]
			.map((m) => ({ file: m[1], ver: m[2] }))
			.filter((f) => !/alpha|beta|rc/i.test(f.file))
			.sort((a, b) => cmpVer(b.ver, a.ver));
		if (!files.length) continue;
		const best = files[0];
		return {
			version: best.ver,
			dir: d.dir,
			file: best.file,
			url: `${RELEASE_URL}${d.dir}/${best.file}`,
			sha256Url: `${RELEASE_URL}${d.dir}/blender-${best.ver}.sha256`
		};
	}
	throw new Error('No stable Blender linux-x64 release found');
}

async function cacheDir() {
	for (const dir of [process.env.BLENDER_CACHE, '/cache/blender'].filter(Boolean)) {
		try {
			await mkdir(dir, { recursive: true });
			await access(dir, constants.W_OK);
			return dir;
		} catch {
			/* not usable */
		}
	}
	return mkdtemp(join(tmpdir(), 'blender-cache-'));
}

async function download(url, dest, tries = Number(process.env.BLENDER_RETRIES || 10)) {
	const part = `${dest}.part`;
	let lastErr = null;
	for (let i = 1; i <= tries; i++) {
		const have = existsSync(part) ? (await stat(part)).size : 0;
		try {
			const res = await fetch(url, {
				redirect: 'follow',
				headers: have ? { range: `bytes=${have}-` } : {},
				signal: AbortSignal.timeout(60 * 60_000)
			});
			if (res.status === 416) {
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
			const now = existsSync(part) ? (await stat(part)).size : 0;
			console.error(`    retry ${i}/${tries} ${url.split('/').pop()}: ${e?.cause?.code || e?.message || e} (have ${(now / 1048576).toFixed(1)} MB)`);
			await new Promise((r) => setTimeout(r, Math.min(8_000, 1000 * i)));
		}
	}
	throw new Error(`download failed: ${url}: ${lastErr?.cause?.code || lastErr?.message || lastErr}`);
}

async function sha256(file) {
	const h = createHash('sha256');
	await pipeline(createReadStream(file), h);
	return h.digest('hex');
}

function runTar(args) {
	const r = spawnSync('tar', args, { stdio: 'inherit' });
	if (r.error) throw new Error(`tar failed: ${r.error.message} (install xz-utils/tar)`);
	if (r.status !== 0) throw new Error(`tar exited with ${r.status}`);
}

const rel = await latestStable();
const versionFile = join(OUT, '.version');
const have = existsSync(versionFile) ? readFileSync(versionFile, 'utf8').trim() : '';
if (have === rel.version && existsSync(join(OUT, 'blender'))) {
	console.log(`Blender ${rel.version} is already the latest stable (${OUT})`);
	process.exit(0);
}

console.log(`Blender: resolved latest stable ${rel.version} (${rel.file})`);
const cache = await cacheDir();
const tarball = join(cache, rel.file);

// verify against the published .sha256 (required: never accept an unverified download).
// The file lists every platform build, so pick the line for our exact tarball.
const sums = await fetchText(rel.sha256Url);
let expected = '';
for (const line of sums.split('\n')) {
	const m = line.trim().match(/^([0-9a-f]{64})\s+\*?(.+)$/i);
	if (m && m[2].trim() === rel.file) expected = m[1].toLowerCase();
}
if (!expected) throw new Error(`Blender: no checksum for ${rel.file} in ${rel.sha256Url}`);
if (!existsSync(tarball) || (await sha256(tarball)) !== expected) {
	await rm(tarball, { force: true });
	await download(rel.url, tarball);
	const got = await sha256(tarball);
	if (got !== expected) {
		await rm(tarball, { force: true });
		throw new Error(`Blender checksum mismatch: expected ${expected}, got ${got}`);
	}
}

// extract with tar + xz (streaming; the archive is ~400 MB and expands to ~1.2 GB)
await mkdir(OUT, { recursive: true });
const tmp = `${OUT}.tmp-${process.pid}`;
await rm(tmp, { recursive: true, force: true });
await mkdir(tmp, { recursive: true });
try {
	runTar(['-xJf', tarball, '--strip-components=1', '-C', tmp]);
	if (!existsSync(join(tmp, 'blender'))) throw new Error('archive did not contain blender executable');
	// swap into place
	await rm(OUT, { recursive: true, force: true });
	await rename(tmp, OUT);
} catch (e) {
	await rm(tmp, { recursive: true, force: true }).catch(() => {});
	throw e;
}
await writeFile(versionFile, `${rel.version}\n`);
console.log(`Blender ${rel.version} installed in ${OUT}`);
