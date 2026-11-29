import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { hub } from './hub.ts';

/** Drives `claude auth login` headlessly: hands its URL to the browser, pipes the pasted code back. */
let proc: ChildProcessWithoutNullStreams | null = null;
let output = '';
let killTimer: ReturnType<typeof setTimeout> | null = null;

const strip = (s: string) => s.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '');

function stop() {
	if (killTimer) clearTimeout(killTimer);
	killTimer = null;
	proc?.kill('SIGTERM');
	proc = null;
}

export function startClaudeLogin(mode: 'claudeai' | 'console' = 'claudeai'): Promise<{ url: string }> {
	stop();
	output = '';
	return new Promise((resolve, reject) => {
		const p = spawn('claude', ['auth', 'login', `--${mode}`], {
			env: { ...process.env, BROWSER: 'false' },
			stdio: ['pipe', 'pipe', 'pipe']
		});
		proc = p;
		let done = false;
		const onData = (d: Buffer) => {
			output += strip(d.toString());
			const m = output.match(/https:\/\/\S+/);
			if (m && !done) {
				done = true;
				resolve({ url: m[0] });
			}
		};
		p.stdout.on('data', onData);
		p.stderr.on('data', onData);
		p.on('error', (e) => !done && ((done = true), reject(e)));
		p.on('close', (code) => {
			if (proc === p) proc = null;
			if (!done) {
				done = true;
				reject(new Error(output.trim() || `claude auth login exited with ${code}`));
			}
		});
		killTimer = setTimeout(stop, 10 * 60_000); // abandon after 10 min
		setTimeout(() => !done && ((done = true), stop(), reject(new Error('No login URL printed: ' + output.trim()))), 30_000);
	});
}

export function submitClaudeLoginCode(code: string): Promise<{ ok: boolean; info: string }> {
	const p = proc;
	if (!p) return Promise.reject(new Error('No login in progress. Click "Log in with Claude" again.'));
	const before = output.length;
	return new Promise((resolve) => {
		const finish = async () => {
			clearTimeout(t);
			const msg = output.slice(before).trim();
			if (proc === p) stop();
			const r = await hub.connect('claude');
			resolve({ ok: r.ok, info: r.ok ? r.info : `${r.info}${msg ? `\n${msg}` : ''}` });
		};
		const t = setTimeout(finish, 60_000);
		p.on('close', finish);
		p.stdin.write(code.trim() + '\n');
	});
}
