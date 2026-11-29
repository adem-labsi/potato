#!/usr/bin/env node
// Lets an agent running inside Agent Hub talk to the other agents.
//   agent-hub list
//   agent-hub send <agent-id> "message"      (message can also come from stdin)
const URL_ = process.env.AGENT_HUB_URL || 'http://127.0.0.1:3000';
const self = process.env.AGENT_HUB_SELF || '';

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

const [cmd, to, ...rest] = process.argv.slice(2);
try {
	if (cmd === 'list') {
		const { agents } = await call({ action: 'agents' });
		for (const a of agents)
			console.log(`${a.id}\t${a.name}\t${a.available ? (a.busy ? 'busy' : 'available') : 'unavailable'}${a.id === self ? '\t(you)' : ''}`);
	} else if (cmd === 'send' && to) {
		if (!self) throw new Error('AGENT_HUB_SELF is not set; this command only works for agents run by Agent Hub.');
		const text = (rest.join(' ') || (await readStdin())).trim();
		if (!text) throw new Error('Empty message');
		const { job } = await call({ action: 'relay', from: self, to, text });
		const deadline = Date.now() + Number(process.env.AGENT_TIMEOUT_MIN || 60) * 60_000 + 60_000;
		for (;;) {
			await new Promise((r) => setTimeout(r, 1500));
			const j = await call({ action: 'relayResult', job });
			if (j.done) {
				if (j.error) throw new Error(j.error);
				console.log(j.reply);
				break;
			}
			if (Date.now() > deadline) throw new Error('Timed out waiting for a reply');
		}
	} else {
		console.log('usage:\n  agent-hub list\n  agent-hub send <agent-id> "message"');
		process.exit(cmd ? 1 : 0);
	}
} catch (e) {
	console.error('agent-hub: ' + (e instanceof Error ? e.message : e));
	process.exit(1);
}
