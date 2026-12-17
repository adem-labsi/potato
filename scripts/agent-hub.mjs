#!/usr/bin/env node
// Lets an agent running inside Agent Hub work with the other agents.
//   agent-hub list                                   agents and whether they're free
//   agent-hub send <agent-id> "message"              ask and wait for the reply
//   agent-hub send --no-wait <agent-id> "message"    hand off a part; prints a job id
//   agent-hub wait <job-id> [<job-id> …]             collect the replies of handed-off parts
//   agent-hub ask "question" [--option "choice: meaning"]… [--multi]   show the user a question form
// The message can also come from stdin.
const URL_ = process.env.AGENT_HUB_URL || 'http://127.0.0.1:3000';
const self = process.env.AGENT_HUB_SELF || '';
const DEADLINE_MS = Number(process.env.AGENT_TIMEOUT_MIN || 60) * 60_000 + 60_000;

async function call(body) {
	const res = await fetch(`${URL_}/api/action`, {
		method: 'POST',
		headers: { 'content-type': 'application/json', 'x-agent-hub-token': process.env.AGENT_HUB_TOKEN || '' },
		body: JSON.stringify(body)
	});
	const j = await res.json().catch(() => ({}));
	if (!res.ok || j.error) throw new Error(j.error || `HTTP ${res.status}`);
	return j;
}

async function readStdin() {
	if (process.stdin.isTTY) return '';
	let s = '';
	for await (const c of process.stdin) s += c;
	return s;
}

/** Wait for one job; resolves to { job, ok, text }. */
async function waitJob(job) {
	const until = Date.now() + DEADLINE_MS;
	for (;;) {
		const j = await call({ action: 'relayResult', job });
		if (j.done) return { job, ok: !j.error, text: j.error || j.reply };
		if (Date.now() > until) return { job, ok: false, text: 'Timed out waiting for a reply' };
		await new Promise((r) => setTimeout(r, 1500));
	}
}

const args = process.argv.slice(2);
const cmd = args.shift();
try {
	if (cmd === 'list') {
		const { agents } = await call({ action: 'agents' });
		for (const a of agents)
			console.log(`${a.id}\t${a.name}\t${a.available ? (a.busy ? 'busy' : 'available') : 'unavailable'}${a.id === self ? '\t(you)' : ''}`);
	} else if (cmd === 'send') {
		if (!self) throw new Error('AGENT_HUB_SELF is not set; this command only works for agents run by Agent Hub.');
		const noWait = args[0] === '--no-wait' ? !!args.shift() : false;
		const to = args.shift();
		if (!to) throw new Error('usage: agent-hub send [--no-wait] <agent-id> "message"');
		const text = (args.join(' ') || (await readStdin())).trim();
		if (!text) throw new Error('Empty message');
		const { job } = await call({ action: 'relay', from: self, to, text });
		if (noWait) {
			console.log(job);
			console.error(`handed off to ${to}; collect the reply with: agent-hub wait ${job}`);
		} else {
			const r = await waitJob(job);
			if (!r.ok) throw new Error(r.text);
			console.log(r.text);
		}
	} else if (cmd === 'ask') {
		const options = [];
		const words = [];
		let multi = false;
		while (args.length) {
			const a = args.shift();
			if (a === '--multi') multi = true;
			else if (a === '--option' || a === '-o') {
				const [, label, description] = String(args.shift() ?? '').match(/^(.*?)(?:: +(.*))?$/s);
				if (label) options.push({ label, description });
			} else words.push(a);
		}
		const question = (words.join(' ') || (await readStdin())).trim();
		if (!question) throw new Error('usage: agent-hub ask "question" [--option "choice: meaning"]… [--multi]');
		await call({ action: 'ask', question, options, multi });
		console.log('The question is shown in the chat. End your turn now without guessing the answer: it arrives as the next message.');
	} else if (cmd === 'wait') {
		if (!args.length) throw new Error('usage: agent-hub wait <job-id> [<job-id> …]');
		const results = await Promise.all(args.map(waitJob));
		for (const r of results) console.log(`===== ${r.job} ${r.ok ? '(done)' : '(FAILED)'} =====\n${r.text}\n`);
		if (results.some((r) => !r.ok)) process.exitCode = 2;
	} else {
		console.log(
			'usage:\n  agent-hub list\n  agent-hub send [--no-wait] <agent-id> "message"\n  agent-hub wait <job-id> [<job-id> …]\n  agent-hub ask "question" [--option "choice: meaning"]… [--multi]'
		);
		process.exit(cmd ? 1 : 0);
	}
} catch (e) {
	console.error('agent-hub: ' + (e instanceof Error ? e.message : e));
	process.exit(1);
}
