#!/usr/bin/env node
// Minimal MCP stdio server for headless Blender.
// Tools: blender_run_python, blender_run_script, blender_render, blender_version.
// Blender runs with --factory-startup, so scripts must enable GPU themselves (set BLENDER_MCP_GPU=1 to use bx.enable_gpu()).
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const BLENDER = process.env.BLENDER_BIN || 'blender';
const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));
const SKILL_LIB = process.env.BLENDER_LEARNING_HOME ? join(process.env.BLENDER_LEARNING_HOME, 'lib') : '/opt/agent-hub/skills/blender-learning/lib';
const ROOTS = (process.env.BLENDER_MCP_ROOTS || process.env.AGENT_HUB_CWD || process.cwd())
	.split(':')
	.filter(Boolean)
	.map((r) => resolve(r));
const BASE = resolve(process.env.AGENT_HUB_CWD || ROOTS[0] || process.cwd());
const MAX = 400_000;

const inside = (p) => ROOTS.some((r) => p === r || p.startsWith(r + sep));
function okPath(p, { write = false } = {}) {
	if (!p) throw new Error('Missing path');
	const full = isAbsolute(p) ? resolve(p) : resolve(BASE, p);
	if (!inside(full)) throw new Error(`Path outside allowed roots (${ROOTS.join(', ')}): ${p}`);
	if (!write && !existsSync(full)) throw new Error(`Path not found: ${p}`);
	return full;
}

function runBlender(args, timeoutMs = 600_000) {
	return new Promise((resolvePromise) => {
		let out = '';
		let err = '';
		let child;
		try {
			child = spawn(BLENDER, args, {
				cwd: BASE,
				env: {
					...process.env,
					BLENDER_LEARNING_HOME: process.env.BLENDER_LEARNING_HOME || dirname(SKILL_LIB),
					AGENT_HUB_CWD: process.env.AGENT_HUB_CWD || ROOTS[0] || process.cwd(),
					PYTHONUNBUFFERED: '1'
				},
				stdio: ['ignore', 'pipe', 'pipe'],
				detached: true
			});
		} catch (e) {
			resolvePromise({ code: -1, stdout: '', stderr: String(e), killed: null });
			return;
		}
		const kill = () => {
			try {
				if (child.pid) process.kill(-child.pid, 'SIGKILL');
			} catch {
				child.kill('SIGKILL');
			}
		};
		let killed = null;
		const timer = setTimeout(() => {
			killed = 'timeout';
			kill();
		}, timeoutMs);
		child.stdout.on('data', (d) => {
			if (out.length < MAX) out += d.toString();
		});
		child.stderr.on('data', (d) => {
			if (err.length < MAX) err += d.toString();
		});
		child.on('error', (e) => {
			clearTimeout(timer);
			resolvePromise({ code: -1, stdout: out, stderr: err + '\n' + String(e), killed });
		});
		child.on('close', (code) => {
			clearTimeout(timer);
			resolvePromise({ code, stdout: out.slice(0, MAX), stderr: err.slice(0, MAX), killed });
		});
	});
}

async function runCode(code, { blend, timeoutSec } = {}) {
	const dir = mkdtempSync(join(process.env.TMPDIR || tmpdir(), 'blender-mcp-'));
	const file = join(dir, 'script.py');
	const prelude = [
		'import sys, os',
		`_lib = ${JSON.stringify(SKILL_LIB)}`,
		'if _lib not in sys.path: sys.path.insert(0, _lib)',
		`if ${process.env.BLENDER_MCP_GPU === '1' ? 'True' : 'False'}:`,
		'    try:',
		'        import bx; bx.enable_gpu()',
		'    except Exception as _e: print("GPU enable failed:", _e, file=sys.stderr)',
		''
	].join('\n');
	writeFileSync(file, prelude + code);
	const args = ['-b'];
	if (blend) args.push(okPath(blend));
	args.push('--factory-startup', '--python-exit-code', '1', '--python', file);
	try {
		return await runBlender(args, Math.max(10, Math.min(3600, Number(timeoutSec) || 600)) * 1000);
	} finally {
		rmSync(dir, { recursive: true, force: true });
	}
}

const TOOLS = [
	{
		name: 'blender_version',
		description: 'Show the installed Blender version and executable path.',
		inputSchema: { type: 'object', properties: {} }
	},
	{
		name: 'blender_run_python',
		description:
			'Run Blender Python (bpy) headless in a fresh factory-startup process. Pass code, optionally a .blend file to open first. The helper library bx is importable (sys.path already includes the blender-learning lib). Relative paths resolve against the project working directory. Print results to stdout (use print(..., flush=True)).',
		inputSchema: {
			type: 'object',
			properties: {
				code: { type: 'string', description: 'Blender Python script to run' },
				blend: { type: 'string', description: 'Optional .blend file to open before running' },
				timeout_sec: { type: 'number', description: 'Timeout in seconds (default 600)' }
			},
			required: ['code']
		}
	},
	{
		name: 'blender_run_script',
		description: 'Run an existing Python script file with headless Blender, passing optional args after --.',
		inputSchema: {
			type: 'object',
			properties: {
				path: { type: 'string', description: 'Path to the .py script' },
				args: { type: 'array', items: { type: 'string' }, description: 'Arguments after --' },
				blend: { type: 'string', description: 'Optional .blend file to open first' },
				timeout_sec: { type: 'number' }
			},
			required: ['path']
		}
	},
	{
		name: 'blender_render',
		description:
			'Render a .blend (or the current empty scene with an optional setup script) to an image or video with headless Blender. Returns the output path and Blender log.',
		inputSchema: {
			type: 'object',
			properties: {
				blend: { type: 'string', description: '.blend file to render' },
				output: { type: 'string', description: 'Output file path (.png/.jpg for stills, .mp4 for video). Relative paths resolve against the project folder.' },
				frame: { type: 'number', description: 'Frame number for a still (default 1)' },
				engine: { type: 'string', enum: ['CYCLES', 'BLENDER_EEVEE'], description: 'Render engine' },
				samples: { type: 'number', description: 'Render samples (Cycles) / TAA samples (EEVEE)' },
				width: { type: 'number' },
				height: { type: 'number' },
				animation: { type: 'boolean', description: 'Render the full frame range as video instead of a still' },
				setup_code: { type: 'string', description: 'Optional Python run before rendering to build/adjust the scene' },
				timeout_sec: { type: 'number' }
			},
			required: ['output']
		}
	}
];

const ok = (id, result) => JSON.stringify({ jsonrpc: '2.0', id, result });
const fail = (id, code, message) => JSON.stringify({ jsonrpc: '2.0', id, error: { code, message } });

async function callTool(id, name, args = {}) {
	try {
		if (name === 'blender_version') {
			const r = await runBlender(['--version'], 30_000);
			const text = (r.stdout || r.stderr || `exit ${r.code}`).trim();
			return ok(id, { content: [{ type: 'text', text }], isError: r.code !== 0 });
		}
		if (name === 'blender_run_python') {
			if (!args.code || typeof args.code !== 'string') throw new Error('code is required');
			const r = await runCode(args.code, { blend: args.blend, timeoutSec: args.timeout_sec });
			const failed = r.code !== 0 || r.killed;
			const text = JSON.stringify({ ok: !failed, exit_code: r.code, ...(r.killed ? { killed: r.killed } : {}), stdout: r.stdout, stderr: r.stderr });
			return ok(id, { content: [{ type: 'text', text }], isError: failed });
		}
		if (name === 'blender_run_script') {
			if (!args.path) throw new Error('path is required');
			const file = okPath(args.path);
			const extra = Array.isArray(args.args) ? args.args.map(String) : [];
			const blend = args.blend ? okPath(args.blend) : null;
			const argv = ['-b', ...(blend ? [blend] : []), '--factory-startup', '--python-exit-code', '1', '--python', file];
			if (extra.length) argv.push('--', ...extra);
			const r = await runBlender(argv, Math.max(10, Math.min(3600, Number(args.timeout_sec) || 600)) * 1000);
			const failed = r.code !== 0 || r.killed;
			const text = JSON.stringify({ ok: !failed, exit_code: r.code, ...(r.killed ? { killed: r.killed } : {}), stdout: r.stdout, stderr: r.stderr });
			return ok(id, { content: [{ type: 'text', text }], isError: failed });
		}
		if (name === 'blender_render') {
			if (!args.output) throw new Error('output is required');
			const out = okPath(args.output, { write: true });
			mkdirSync(dirname(out), { recursive: true });
			const blend = args.blend ? okPath(args.blend) : null;
			const animation = !!args.animation;
			const ext = out.split('.').pop()?.toLowerCase();
			const baseOut = animation && /\.mp4$/i.test(out) ? out.slice(0, -4) : out;
			const setup = `
import bpy, sys, os
_lib = ${JSON.stringify(SKILL_LIB)}
if _lib not in sys.path: sys.path.insert(0, _lib)
_out = ${JSON.stringify(out)}
_sc = bpy.context.scene
${args.engine ? `_sc.render.engine = ${JSON.stringify(args.engine)}` : ''}
${args.samples ? `try: _sc.cycles.samples = ${Number(args.samples)}\nexcept Exception: pass\ntry: _sc.eevee.taa_render_samples = ${Number(args.samples)}\nexcept Exception: pass` : ''}
${args.width ? `_sc.render.resolution_x = ${Number(args.width)}` : ''}
${args.height ? `_sc.render.resolution_y = ${Number(args.height)}` : ''}
_sc.render.resolution_percentage = 100
_sc.render.filepath = ${JSON.stringify(baseOut)}
if ${animation ? 'True' : 'False'}:
    # Blender 5.x: media_type must be set before file_format
    try: _sc.render.image_settings.media_type = 'VIDEO'
    except Exception: pass
    _sc.render.image_settings.file_format = 'FFMPEG'
    _sc.render.ffmpeg.format = 'MPEG4'
    _sc.render.ffmpeg.codec = 'H264'
    _sc.render.ffmpeg.constant_rate_factor = 'HIGH'
    bpy.ops.render.render(animation=True)
else:
    _sc.frame_set(${Number(args.frame) || 1})
    try: _sc.render.image_settings.media_type = 'IMAGE'
    except Exception: pass
    _sc.render.image_settings.file_format = ${JSON.stringify(ext === 'jpg' || ext === 'jpeg' ? 'JPEG' : 'PNG')}
    if _sc.render.engine == 'CYCLES':
        try:
            _p = bpy.context.preferences.addons['cycles'].preferences
            for _k in ('OPTIX', 'CUDA', 'HIP', 'ONEAPI', 'METAL'):
                try:
                    _p.compute_device_type = _k
                    _p.refresh_devices()
                    if any(d.type == _k for d in _p.devices):
                        for d in _p.devices: d.use = (d.type == _k)
                        _sc.cycles.device = 'GPU'
                        break
                except Exception: continue
        except Exception: pass
    bpy.ops.render.render(write_still=True)
print('RENDERED', _out, flush=True)
`;
			const code = (args.setup_code ? String(args.setup_code) + '\n' : '') + setup;
			// script must not re-open blend: spawn with blend file directly
			const dir = mkdtempSync(join(process.env.TMPDIR || tmpdir(), 'blender-mcp-'));
			const file = join(dir, 'render.py');
			writeFileSync(file, code);
			const argv = ['-b', ...(blend ? [blend] : []), '--factory-startup', '--python-exit-code', '1', '--python', file];
			try {
				const r = await runBlender(argv, Math.max(10, Math.min(3600, Number(args.timeout_sec) || 900)) * 1000);
				const failed = r.code !== 0 || r.killed;
				// Blender appends the frame range to video names (anim0001-0002.mp4): move it to the requested name.
				if (!failed && animation && /\.mp4$/i.test(out) && !existsSync(out)) {
					try {
						const dirOut = dirname(out);
						const stem = basename(baseOut);
						const made = readdirSync(dirOut)
							.filter((f) => f.startsWith(stem) && f.toLowerCase().endsWith('.mp4'))
							.map((f) => ({ f, t: statSync(join(dirOut, f)).mtimeMs }))
							.sort((a, b) => b.t - a.t)[0];
						if (made) renameSync(join(dirOut, made.f), out);
					} catch {
						/* leave Blender's filename if rename fails */
					}
				}
				const text = JSON.stringify({ ok: !failed, exit_code: r.code, output: out, ...(r.killed ? { killed: r.killed } : {}), stdout: r.stdout, stderr: r.stderr });
				return ok(id, { content: [{ type: 'text', text }], isError: failed });
			} finally {
				rmSync(dir, { recursive: true, force: true });
			}
		}
		return fail(id, -32602, `Unknown tool: ${name}`);
	} catch (e) {
		return ok(id, { content: [{ type: 'text', text: String(e instanceof Error ? e.message : e) }], isError: true });
	}
}

async function handle(msg) {
	const { id, method, params } = msg;
	if (id === undefined) return null; // notification
	if (method === 'initialize') {
		return ok(id, {
			protocolVersion: params?.protocolVersion || '2024-11-05',
			capabilities: { tools: {} },
			serverInfo: { name: 'blender', version: '1.0.0' }
		});
	}
	if (method === 'tools/list') return ok(id, { tools: TOOLS });
	if (method === 'tools/call') return callTool(id, params?.name, params?.arguments);
	if (method === 'ping') return ok(id, {});
	return fail(id, -32601, `Method not found: ${method}`);
}

let buf = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', async (chunk) => {
	buf += chunk;
	let i;
	while ((i = buf.indexOf('\n')) >= 0) {
		const line = buf.slice(0, i).trim();
		buf = buf.slice(i + 1);
		if (!line) continue;
		let msg;
		try {
			msg = JSON.parse(line);
		} catch {
			continue;
		}
		const res = await handle(msg);
		if (res) process.stdout.write(res + '\n');
	}
});
