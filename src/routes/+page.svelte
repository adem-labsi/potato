<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { flip } from 'svelte/animate';
	import Icon from '#lib/components/Icon.svelte';
	import AgentDialog from '#lib/components/AgentDialog.svelte';
	import ActivityBar from '#lib/components/ActivityBar.svelte';
	import RunSteps from '#lib/components/RunSteps.svelte';
	import FileChips, { fmtSize } from '#lib/components/FileChips.svelte';
	import RefPicker from '#lib/components/RefPicker.svelte';
	import type { FileRef } from '#lib/types.ts';
	import { agentStatus, ordinal, useHub } from '#lib/hub.svelte.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const hub = useHub();

	let input = $state('');
	let sending = $state(false);
	let settingsFor: string | null = $state(null);
	let composer: HTMLTextAreaElement | undefined = $state();
	const panes: Record<string, HTMLElement> = {};

	let ordered = $derived(hub.ordered);
	let tiles = $derived(ordered.filter((a) => a.enabled));
	let active = $derived(hub.active);
	let cols = $derived(tiles.length <= 1 ? 1 : tiles.length <= 4 ? 2 : 3);
	let appName = $derived(Object.fromEntries(data.apps.map((a) => [a.id, a.name])));
	let isAdmin = $derived(hub.state.me.role === 'admin');
	/** agents that will get parts of the next message in team mode */
	let helpers = $derived(
		ordered.filter((a) => a.id !== hub.state.activeId && a.enabled && a.connected && !(a.limitedUntil && a.limitedUntil > Date.now()))
	);

	// ---- attachments: uploaded to the user's private uploads/ folder, then sent with the message
	let attached: FileRef[] = $state([]);
	let uploading = $state(0);
	let dragOver = $state(false);
	let picker: HTMLInputElement | undefined = $state();

	async function attach(list: FileList | File[]) {
		const day = new Date().toISOString().slice(0, 10);
		for (const f of Array.from(list)) {
			if (f.size > 2 * 1024 ** 3) {
				hub.notice = `${f.name} is larger than 2 GB.`;
				continue;
			}
			uploading++;
			const name = f.name.replace(/[\/\\]/g, '_') || 'file';
			const path = `uploads/${day}/${Date.now().toString(36)}-${name}`;
			try {
				const res = await fetch(`/api/files/raw?root=me&path=${encodeURIComponent(path)}`, { method: 'PUT', body: f });
				const j = await res.json().catch(() => ({}));
				if (!res.ok || !j.ok) throw new Error(j.error || j.message || `HTTP ${res.status}`);
				attached = [...attached, { root: 'me', path, name, size: j.size ?? f.size, mtime: Date.now() }];
			} catch (e) {
				hub.notice = `Upload of ${f.name} failed: ${e instanceof Error ? e.message : e}`;
			} finally {
				uploading--;
			}
		}
	}
	// /ref: pick existing files from My files / Shared to reference (no upload needed)
	let refOpen = $state(false);
	function onComposerInput() {
		const m = input.match(/(^|\s)\/ref$/);
		if (m) {
			input = input.slice(0, input.length - 4).replace(/\s$/, m[1] ? ' ' : '');
			refOpen = true;
		}
	}
	function addRefs(files: FileRef[]) {
		const have = new Set(attached.map((f) => `${f.root}:${f.path}`));
		attached = [...attached, ...files.filter((f) => !have.has(`${f.root}:${f.path}`))];
		composer?.focus();
	}

	function onPaste(e: ClipboardEvent) {
		const files = e.clipboardData?.files;
		if (files?.length) {
			e.preventDefault();
			attach(files);
		}
	}

	// turn /users/<me>/… and /shared/… paths in replies into links
	const PATH_RE = /(\/users\/[a-z0-9_-]+|\/shared)(\/[^\s`'"()<>\]]+\.[A-Za-z0-9]{1,6})/g;
	function linkify(text: string) {
		const out: { t: string; href?: string }[] = [];
		let last = 0;
		for (const m of text.matchAll(PATH_RE)) {
			const own = m[1] === `/users/${hub.state.me.username}`;
			if (m[1] !== '/shared' && !own) continue;
			const rel = m[2].slice(1).replace(/[.,;:]+$/, '');
			const end = m.index! + m[1].length + 1 + rel.length;
			out.push({ t: text.slice(last, m.index) });
			out.push({ t: text.slice(m.index, end), href: `/api/files/raw?root=${own ? 'me' : 'shared'}&path=${encodeURIComponent(rel)}` });
			last = end;
		}
		out.push({ t: text.slice(last) });
		return out;
	}

	function move(i: number, dir: -1 | 1) {
		const order = [...hub.state.order];
		const j = i + dir;
		if (j < 0 || j >= order.length) return;
		[order[i], order[j]] = [order[j], order[i]];
		hub.state.order = order;
		hub.act({ action: 'order', order });
	}

	async function send(e?: Event) {
		e?.preventDefault();
		const text = input.trim();
		if ((!text && !attached.length) || sending || uploading) return;
		sending = true;
		const r = await hub.act({ action: 'send', text, files: attached.map(({ root, path }) => ({ root, path })) });
		sending = false;
		if (r.ok) {
			input = '';
			attached = [];
		}
		composer?.focus();
	}

	function onComposerKey(e: KeyboardEvent) {
		if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) send(e);
	}

	function onWindowKey(e: KeyboardEvent) {
		const t = e.target as HTMLElement;
		if (e.key === '/' && !e.ctrlKey && !e.metaKey && !/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) && !t.isContentEditable) {
			e.preventDefault();
			composer?.focus();
		}
	}

	// keep panes pinned to the newest message unless the user scrolled up
	async function follow(id: string) {
		const el = panes[id];
		if (!el) return;
		const nearBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
		await tick();
		if (nearBottom) el.scrollTop = el.scrollHeight;
	}
	onMount(() => {
		for (const id of hub.state.order) if (panes[id]) panes[id].scrollTop = panes[id].scrollHeight;
		return hub.onEvent((ev) => {
			if (ev.type === 'delta') follow(ev.agentId);
			else if (ev.type === 'state') for (const id of hub.state.order) follow(id);
		});
	});

	const time = (t: number) => new Date(t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
</script>

<svelte:head><title>Chats · Agent Hub</title></svelte:head>
<svelte:window onkeydown={onWindowKey} />

<div class="page">
	<aside class="agents panel" aria-label="Agents">
		<div class="panel-strip"><h1 class="panel-tab on">Agents</h1></div>
		<div class="agents-body">
		<div class="team" class:on={hub.state.teamMode}>
			<label class="switch" title={isAdmin ? '' : 'Only an admin can change this'}>
				<input
					type="checkbox"
					role="switch"
					checked={hub.state.teamMode}
					disabled={!isAdmin}
					onchange={(e) => hub.act({ action: 'teamMode', on: e.currentTarget.checked })}
				/>
				<span class="track" aria-hidden="true"></span>
				<span><b>Team mode</b></span>
			</label>
			<p>
				{hub.state.teamMode
					? 'Every message: the first agent leads, splits the work among all available agents and combines their results.'
					: 'Off: messages go to the first available agent, which works alone unless you ask for help.'}
			</p>
		</div>
		<p class="hint">Order sets who leads: the first agent that is enabled, connected and under its limit.</p>

		<ol>
			{#each ordered as a, i (a.id)}
				{@const s = agentStatus(a)}
				<li class="agent" class:active={a.id === hub.state.activeId} animate:flip={{ duration: 200 }}>
					<div class="agent-top">
						<span class="role">{ordinal(i)}</span>
						{#if a.id === hub.state.activeId}<span class="badge accent">Active</span>{/if}
						<div class="order" hidden={!isAdmin}>
							<button class="btn ghost icon-only sm" aria-label="Move {a.name} up" disabled={i === 0} onclick={() => move(i, -1)}><Icon name="up" size={14} /></button>
							<button class="btn ghost icon-only sm" aria-label="Move {a.name} down" disabled={i === ordered.length - 1} onclick={() => move(i, 1)}><Icon name="down" size={14} /></button>
						</div>
					</div>
					<div class="agent-name">{a.name}</div>
					<div class="agent-model">{a.model || 'default model'}</div>
					<div class="agent-status tone-{s.tone}"><span class="dot"></span>{s.label}</div>
					{#if a.activity}
						<div class="agent-doing"><span class="spinner" aria-hidden="true"></span><span>{a.activity.label}</span></div>
					{/if}
					{#if a.apps.length}
						<div class="agent-apps" title={a.apps.map((x) => appName[x] ?? x).join(', ')}>
							{a.apps.length} app{a.apps.length === 1 ? '' : 's'} · {a.apps.slice(0, 3).map((x) => appName[x] ?? x).join(', ')}{a.apps.length > 3 ? '…' : ''}
						</div>
					{/if}
					{#if isAdmin}
					<div class="agent-actions">
						<label class="switch" title={a.connected ? '' : 'Connect the agent first'}>
							<input
								type="checkbox"
								role="switch"
								checked={a.enabled}
								disabled={!a.connected}
								onchange={(e) => hub.act({ action: 'enable', id: a.id, enabled: e.currentTarget.checked })}
							/>
							<span class="track" aria-hidden="true"></span>
							<span>{a.enabled ? 'Enabled' : 'Disabled'}</span>
						</label>
						<button class="btn sm" class:primary={!a.connected} onclick={() => (settingsFor = a.id)}>
							<Icon name={a.connected ? 'settings' : 'plug'} size={14} />{a.connected ? 'Settings' : 'Connect'}
						</button>
					</div>
					{#if a.limitedUntil && a.limitedUntil > Date.now()}
						<button class="btn ghost sm" onclick={() => hub.act({ action: 'clearLimit', id: a.id })}><Icon name="clock" size={14} />Clear limit</button>
					{/if}
					{/if}
				</li>
			{/each}
		</ol>
		</div>
	</aside>

	<main class="chat">
		<section class="tiles" style="--cols:{cols}" aria-label="Agent chats">
			{#each tiles as a (a.id)}
				{@const s = agentStatus(a)}
				<article class="pane panel" class:active={a.id === hub.state.activeId} aria-label="{a.name} chat">
					<header class="panel-strip">
						<span class="panel-tab on">{a.name}</span>
						<span class="agent-status tone-{s.tone}"><span class="dot"></span>{s.label}</span>
						{#if a.id === hub.state.activeId}<span class="badge accent">Active</span>{/if}
						<div class="panel-tools">
							{#if a.busy}
								<button class="btn sm danger" title="Stop {a.name} (ends its current run and any renders it started)" onclick={() => hub.act({ action: 'stop', id: a.id })}>
									<Icon name="x" size={14} />Stop
								</button>
							{/if}
							<button class="btn ghost sm" title="Clear this chat and start a new session" disabled={a.busy} onclick={() => hub.act({ action: 'reset', id: a.id })}>
								<Icon name="newchat" size={14} />New chat
							</button>
						</div>
					</header>
					{#if a.activity}
						<ActivityBar activity={a.activity} steps={a.messages.find((m) => m.id === a.activity?.messageId)?.steps?.length ?? 0} />
					{/if}
					<div class="msgs" bind:this={panes[a.id]} aria-live="polite">
						{#each a.messages as m (m.id)}
							<div class="msg {m.role}" class:relayed={!!m.from} class:pending={m.pending}>
								{#if m.from}<div class="from">from {m.from}</div>{/if}
								{#if m.role !== 'user'}<RunSteps msg={m} />{/if}
								{#if m.pending && !m.text}
									<span class="thinking" aria-label="Thinking"><i></i><i></i><i></i></span>
								{:else}{#each linkify(m.text) as seg}{#if seg.href}<a class="path" href={seg.href} target="_blank" rel="noopener">{seg.t}</a>{:else}{seg.t}{/if}{/each}{/if}
								{#if m.files?.length}<FileChips files={m.files} apps={data.apps} compact={m.role === 'user'} />{/if}
								{#if m.note}<div class="note">{m.note}</div>{/if}
								<time datetime={new Date(m.at).toISOString()}>{time(m.at)}</time>
							</div>
						{:else}
							<p class="empty">No messages yet. Type below to start.</p>
						{/each}
					</div>
				</article>
			{:else}
				<div class="placeholder">
					<Icon name="bot" size={32} />
					<h2>No agent enabled</h2>
					<p>{isAdmin ? 'Connect an agent from the list, then switch it on. Enabled agents appear here as tiles.' : 'An admin needs to connect and enable an agent first.'}</p>
					{#if ordered[0] && isAdmin}
						<button class="btn primary" onclick={() => (settingsFor = ordered[0].id)}><Icon name="plug" />Connect {ordered[0].name}</button>
					{/if}
				</div>
			{/each}
		</section>

		<form
			class="composer"
			class:drag={dragOver}
			onsubmit={send}
			ondragover={(e) => {
				if (!e.dataTransfer?.types.includes('Files')) return;
				e.preventDefault();
				dragOver = true;
			}}
			ondragleave={(e) => e.currentTarget === e.target && (dragOver = false)}
			ondrop={(e) => {
				e.preventDefault();
				dragOver = false;
				if (e.dataTransfer?.files.length) attach(e.dataTransfer.files);
			}}
		>
			<label for="composer" class="target">
				{#if active}
					To <b>{active.name}</b>{#if hub.state.teamMode && helpers.length}<span class="team-note"> · leads, with {helpers.map((h) => h.name).join(', ')}</span>{/if}{#if active.busy}<span class="busy"> · still answering</span>{/if}
				{:else}
					<span class="tone-limit">No available agent</span>
				{/if}
				<span class="keys"><kbd>Enter</kbd> send · <kbd>Shift</kbd>+<kbd>Enter</kbd> newline · <kbd>/ref</kbd> files · <kbd>/</kbd> focus</span>
			</label>
			{#if attached.length || uploading}
				<ul class="attached" aria-label="Attachments">
					{#each attached as f, i (f.path)}
						<li>
							<Icon name={f.path.startsWith('uploads/') ? 'file' : 'folder'} size={13} /><span class="an" title="{f.root === 'shared' ? '/shared' : 'My files'}/{f.path}">{f.name}</span><span class="as">{fmtSize(f.size)}</span>
							<button type="button" class="btn ghost icon-only sm" aria-label="Remove {f.name}" onclick={() => (attached = attached.filter((_, j) => j !== i))}><Icon name="x" size={12} /></button>
						</li>
					{/each}
					{#if uploading}<li class="up"><span class="spinner" aria-hidden="true"></span>Uploading {uploading}…</li>{/if}
				</ul>
			{/if}
			<div class="inputrow">
				<input bind:this={picker} type="file" multiple hidden onchange={(e) => { if (e.currentTarget.files) attach(e.currentTarget.files); e.currentTarget.value = ''; }} />
				<button type="button" class="btn icon-only attach" aria-label="Attach files" title="Attach files (or drop / paste them)" onclick={() => picker?.click()}>
					<Icon name="upload" />
				</button>
				<button type="button" class="btn icon-only attach" aria-label="Reference files (/ref)" title="Reference files from My files or Shared (type /ref)" onclick={() => (refOpen = true)}>
					<Icon name="folder" />
				</button>
				<textarea
					oninput={onComposerInput}
					onpaste={onPaste}
					id="composer"
					class="input"
					bind:this={composer}
					bind:value={input}
					onkeydown={onComposerKey}
					rows="2"
					placeholder={active ? `Message ${active.name}…` : 'Enable and connect an agent to start'}
				></textarea>
				<button type="submit" class="btn primary send" disabled={!active || active.busy || (!input.trim() && !attached.length) || sending || !!uploading} aria-label="Send message">
					<Icon name="send" />
				</button>
			</div>
		</form>
	</main>
</div>

<AgentDialog bind:agentId={settingsFor} apps={data.apps} />
<RefPicker bind:open={refOpen} onpick={addRefs} />

<style>
	.page {
		display: grid;
		grid-template-columns: 280px minmax(0, 1fr);
		height: 100%;
		min-height: 0;
	}

	/* ---------- agent list ---------- */
	.agents {
		border-width: 0 1px 0 0;
	}
	.agents h1 {
		font-size: var(--text-sm);
		font-weight: 500;
	}
	.agents-body {
		overflow-y: auto;
		padding: var(--space-3);
	}
	.team {
		display: grid;
		gap: 6px;
		margin: 0 0 var(--space-3);
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
		background: var(--card);
	}
	.team.on {
		border-color: var(--select);
		background: color-mix(in srgb, var(--select) 12%, var(--card));
	}
	.team p {
		margin: 0;
		font-size: var(--text-xs);
		color: var(--fg-2);
	}
	.team-note {
		color: var(--accent-soft);
	}
	.hint {
		margin: 0 0 var(--space-3);
		color: var(--fg-muted);
		font-size: var(--text-xs);
	}
	.agent-doing {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: var(--text-xs);
		color: var(--info);
		min-width: 0;
	}
	.agent-doing span:last-child {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.agents ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--space-2);
	}
	.agent {
		display: grid;
		gap: 6px;
		padding: var(--space-3);
		background: var(--card);
		border: 1px solid var(--line);
		border-radius: var(--radius);
		transition: border-color var(--dur-fast) var(--ease-out);
	}
	.agent.active {
		border-color: var(--select);
		box-shadow: inset 3px 0 0 var(--select);
	}
	.agent-top {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.role {
		font: 600 11px var(--font-body);
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--accent-soft);
	}
	.order {
		margin-left: auto;
		display: flex;
	}
	.agent-name {
		font-weight: 600;
	}
	.agent-model {
		font: 500 var(--text-xs) var(--font-mono);
		color: var(--fg-muted);
		word-break: break-all;
	}
	.agent-status {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: var(--text-xs);
		color: var(--fg-2);
	}
	.agent-apps {
		font-size: var(--text-xs);
		color: var(--fg-muted);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.agent-actions {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
		margin-top: 2px;
	}

	/* switch */
	.switch {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-sm);
		cursor: pointer;
		position: relative;
	}
	.switch input {
		position: absolute;
		opacity: 0;
		width: 34px;
		height: 20px;
		margin: 0;
		cursor: inherit;
	}
	.track {
		width: 34px;
		height: 20px;
		border-radius: 999px;
		background: var(--muted);
		border: 1px solid var(--line-strong);
		position: relative;
		transition: background-color var(--dur-fast) var(--ease-out);
	}
	.track::after {
		content: '';
		position: absolute;
		top: 2px;
		left: 2px;
		width: 14px;
		height: 14px;
		border-radius: 50%;
		background: var(--fg-2);
		transition: transform var(--dur-fast) var(--ease-out);
	}
	.switch input:checked + .track {
		background: var(--select);
		border-color: var(--select);
	}
	.switch input:checked + .track::after {
		transform: translateX(14px);
		background: #fff;
	}
	.switch input:focus-visible + .track {
		outline: 2px solid var(--ring);
		outline-offset: 2px;
	}
	.switch:has(input:disabled) {
		opacity: 0.5;
		cursor: not-allowed;
	}

	/* ---------- chat area ---------- */
	.chat {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
	}
	.tiles {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
		grid-auto-rows: minmax(0, 1fr);
		gap: 3px;
		padding: 3px;
		background: var(--bg);
	}
	.pane.active {
		border-color: var(--select);
	}
	.pane .panel-strip {
		align-items: center;
		gap: var(--space-2);
	}
	.pane .panel-tab {
		align-self: stretch;
		font-weight: 600;
		cursor: default;
	}
	.msgs {
		flex: 1;
		overflow-y: auto;
		padding: var(--space-3);
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		overscroll-behavior: contain;
	}
	.msg {
		position: relative;
		max-width: min(92%, 760px);
		padding: var(--space-2) var(--space-3) 18px;
		border-radius: var(--radius);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		line-height: 1.55;
	}
	.msg time {
		position: absolute;
		right: var(--space-2);
		bottom: 3px;
		font-size: 10px;
		color: var(--fg-muted);
		opacity: 0.8;
	}
	.msg.user {
		align-self: flex-end;
		background: var(--user-bubble);
	}
	.msg.assistant {
		align-self: flex-start;
		background: var(--card);
		border: 1px solid var(--line);
	}
	.msg.relayed {
		background: var(--relay-bubble);
	}
	.msg.system {
		align-self: center;
		max-width: 96%;
		background: color-mix(in srgb, var(--warn) 12%, var(--bg));
		border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent);
		color: #fde68a;
		font-size: var(--text-sm);
	}
	.msg.error {
		align-self: flex-start;
		background: color-mix(in srgb, var(--danger) 12%, var(--bg));
		border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
		color: #fecaca;
		font-size: var(--text-sm);
	}
	.note {
		margin-top: 6px;
		padding: 3px 8px;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--warn) 14%, transparent);
		color: #ffd18a;
		font-size: var(--text-xs);
	}
	.from {
		font: 600 11px var(--font-body);
		color: var(--relay);
		margin-bottom: 2px;
	}
	.thinking {
		display: inline-flex;
		gap: 4px;
		padding: 4px 0;
	}
	.thinking i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--fg-muted);
		animation: pulse 1s ease-in-out infinite;
	}
	.thinking i:nth-child(2) {
		animation-delay: 0.15s;
	}
	.thinking i:nth-child(3) {
		animation-delay: 0.3s;
	}
	.empty {
		margin: auto;
		color: var(--fg-muted);
		font-size: var(--text-sm);
	}
	.placeholder {
		grid-column: 1 / -1;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: var(--space-2);
		text-align: center;
		color: var(--fg-muted);
		padding: var(--space-5);
	}
	.placeholder h2 {
		color: var(--fg);
		font-size: var(--text-lg);
	}
	.placeholder p {
		max-width: 40ch;
		margin: 0 0 var(--space-2);
	}

	/* ---------- composer ---------- */
	.composer {
		border-top: 1px solid var(--line);
		background: var(--surface);
		padding: var(--space-2) var(--space-3) var(--space-3);
	}
	.target {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin-bottom: 6px;
		font-size: var(--text-xs);
		color: var(--fg-muted);
	}
	.target b {
		color: var(--fg);
		font-weight: 600;
	}
	.busy {
		color: var(--info);
	}
	.keys {
		margin-left: auto;
	}
	.composer.drag {
		outline: 2px dashed var(--select);
		outline-offset: -4px;
	}
	.attached {
		list-style: none;
		margin: 0 0 6px;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
	}
	.attached li {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		max-width: 280px;
		padding: 2px 2px 2px 8px;
		border: 1px solid var(--line-strong);
		border-radius: 999px;
		background: var(--card);
		font-size: var(--text-xs);
	}
	.attached .an {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.attached .as {
		color: var(--fg-muted);
	}
	.attached .up {
		padding-right: 8px;
		color: var(--info);
	}
	.attach {
		--control-h: 44px;
	}
	a.path {
		color: var(--accent-soft);
		word-break: break-all;
	}
	.inputrow {
		display: flex;
		gap: var(--space-2);
		align-items: flex-end;
	}
	.inputrow textarea {
		resize: none;
		min-height: 44px;
		max-height: 30dvh;
		field-sizing: content;
	}
	.send {
		--control-h: 44px;
		width: 44px;
		padding: 0;
	}

	@media (max-width: 900px) {
		.keys {
			display: none;
		}
	}
	@media (max-width: 720px) {
		.page {
			grid-template-columns: 1fr;
			grid-template-rows: auto minmax(0, 1fr);
			overflow-y: auto;
		}
		.agents {
			border-right: 0;
			border-bottom: 1px solid var(--line);
			max-height: 40dvh;
		}
		.tiles {
			grid-template-columns: 1fr;
			grid-auto-rows: minmax(320px, 1fr);
		}
	}
</style>
