<script lang="ts">
	import Icon from './Icon.svelte';
	import Select, { type SelectOption } from './Select.svelte';
	import { agentStatus, useHub } from '#lib/hub.svelte.ts';
	import type { AppStatus } from '#lib/artcraft.ts';

	let { agentId = $bindable(null), apps }: { agentId: string | null; apps: AppStatus[] } = $props();

	const hub = useHub();
	let dialog: HTMLDialogElement | undefined = $state();
	let agent = $derived(agentId ? hub.state.agents[agentId] : null);

	let testing = $state(false);
	let modelValue = $state('');
	let modelOptions: SelectOption[] = $state([]);
	let modelsLoading = $state(false);
	let loginUrl = $state('');
	let loginCode = $state('');
	let loginBusy = $state(false);
	let loginError = $state('');
	let freebuffLoginUrl = $state('');
	let freebuffLoginBusy = $state(false);

	// open/close the native dialog (focus trap, Escape and focus return come with showModal)
	$effect(() => {
		if (!dialog) return;
		if (agentId && !dialog.open) {
			dialog.showModal();
			const a = hub.state.agents[agentId];
			modelValue = a.model;
			loginUrl = loginCode = loginError = '';
			freebuffLoginUrl = '';
			loadModels(agentId);
		} else if (!agentId && dialog.open) dialog.close();
	});

	async function loadModels(id: string) {
		modelsLoading = true;
		modelOptions = [];
		const r = await hub.act({ action: 'models', id });
		if (agentId !== id) return;
		const list: SelectOption[] = r.models ?? [];
		const cur = hub.state.agents[id].model;
		if (!list.some((o) => o.value === cur)) list.unshift({ value: cur, label: cur || 'Default', hint: 'current' });
		modelOptions = list;
		modelsLoading = false;
	}

	async function test() {
		if (!agent) return;
		testing = true;
		await hub.act({ action: 'connect', id: agent.id });
		testing = false;
	}

	async function startLogin() {
		const tab = window.open('about:blank', '_blank');
		loginBusy = true;
		loginUrl = loginError = '';
		const r = await hub.act({ action: 'claudeLogin' });
		loginBusy = false;
		if (r.url) {
			loginUrl = r.url;
			if (tab) tab.location.href = r.url;
		} else {
			tab?.close();
			loginError = r.error || 'Could not start the login.';
		}
	}

	async function submitCode() {
		loginBusy = true;
		loginError = '';
		const r = await hub.act({ action: 'claudeLoginCode', code: loginCode });
		loginBusy = false;
		if (r.ok) loginUrl = loginCode = '';
		else loginError = r.info || r.error || 'Login failed.';
	}

	async function startFreebuffLogin() {
		freebuffLoginBusy = true;
		const tab = window.open('about:blank', '_blank');
		const r = await hub.act({ action: 'freebuffLogin' });
		freebuffLoginBusy = false;
		if (r.url) {
			freebuffLoginUrl = r.url;
			if (tab) tab.location.href = r.url;
		} else {
			tab?.close();
			loginError = r.error || 'Could not start Freebuff login.';
		}
	}

	// The MCP list is shared by every agent: toggles change it for all of them.
	const toggleApp = (id: string, on: boolean) => {
		const cur = hub.state.shared.apps;
		hub.act({ action: 'apps', apps: on ? [...cur, id] : cur.filter((x) => x !== id) });
	};
	const setAll = (ids: string[]) => hub.act({ action: 'apps', apps: ids });
	const toggleConnector = (id: string, on: boolean) => {
		const cur = hub.state.shared.connectors;
		hub.act({ action: 'connectors', ids: on ? [...cur, id] : cur.filter((x) => x !== id) });
	};
	let installedApps = $derived(apps.filter((a) => a.installed));
</script>

<dialog bind:this={dialog} onclose={() => (agentId = null)} aria-labelledby="agent-dialog-title">
	{#if agent}
		{@const s = agentStatus(agent)}
		<header>
			<div>
				<h2 id="agent-dialog-title">{agent.name}</h2>
				<p class="status tone-{s.tone}"><span class="dot"></span>{agent.connectInfo}</p>
			</div>
			<button class="btn ghost icon-only" aria-label="Close" onclick={() => dialog?.close()}><Icon name="x" /></button>
		</header>

		<div class="body">
			<section>
				<h3>Connection</h3>
				{#if agent.kind === 'claude'}
					<p class="lead">Sign in with your Claude account. The login is kept in the container's <code>agent-hub-claude</code> volume.</p>
					<div class="row">
						<button class="btn primary" disabled={loginBusy} onclick={startLogin}>
							<Icon name="login" />{loginBusy && !loginUrl ? 'Starting…' : 'Log in with Claude'}
						</button>
					</div>
					{#if loginUrl}
						<div class="field">
							<label class="label" for="login-code">Authentication code</label>
							<div class="row">
								<input id="login-code" class="input" autocomplete="off" bind:value={loginCode} placeholder="Paste the code from the sign-in page" />
								<button class="btn primary" disabled={!loginCode.trim() || loginBusy} onclick={submitCode}>Submit</button>
							</div>
							<span class="help">The sign-in page opened in a new tab (<a href={loginUrl} target="_blank" rel="noopener">open it again</a>). Approve, then copy the code it shows.</span>
						</div>
					{/if}
					{#if loginError}<p class="error" role="alert">{loginError}</p>{/if}
				{:else if agent.kind === 'freebuff'}
					<p class="lead">Freebuff is the free AI coding agent CLI. Sign in once from this machine: open the login link, approve it in your browser, then test the connection. Its login lives in the container's <code>agent-hub-manicode</code> volume.</p>
					<div class="row">
						<button class="btn primary" disabled={freebuffLoginBusy} onclick={startFreebuffLogin}>
							<Icon name="login" />{freebuffLoginBusy ? 'Starting…' : 'Log in with Freebuff'}
						</button>
						{#if freebuffLoginUrl}
							<a class="btn" href={freebuffLoginUrl} target="_blank" rel="noopener">Open login page</a>
						{/if}
					</div>
					{#if freebuffLoginUrl}
						<span class="help">Approve the login in the new tab; once it says you are signed in, click <b>Test connection</b> below.</span>
					{/if}
					{#if loginError}<p class="error" role="alert">{loginError}</p>{/if}
				{:else}
					<p class="lead">No key needed: the free DeepSeek model is served by OpenCode Zen. Pick a model, then test the connection (sends a tiny “Reply OK” prompt).</p>
				{/if}
			</section>

			<section>
				<h3>Model</h3>
				<div class="field">
					<Select
						options={modelOptions}
						loading={modelsLoading}
						bind:value={modelValue}
						onchange={(m) => hub.act({ action: 'model', id: agent.id, model: m })}
					/>
					<span class="help">
						{agent.kind === 'claude'
							? 'Aliases follow the latest version. Changing the model starts a new chat session.'
							: agent.kind === 'freebuff'
								? 'Freebuff free models. Default is DeepSeek V4 Flash; the model is written to Freebuff settings before each run.'
								: 'Live list from opencode models. Changing it requires a new connection test.'}
					</span>
				</div>
			</section>

			<section>
				<div class="section-head">
					<h3>Shared MCP servers</h3>
					<div class="row tight">
						<button class="btn ghost sm" onclick={() => setAll(installedApps.map((a) => a.id))}>All</button>
						<button class="btn ghost sm" onclick={() => setAll([])}>None</button>
					</div>
				</div>
				<p class="lead">One shared set of MCP servers for <b>every</b> agent (Claude Code, OpenCode and Freebuff): Blender, the ArtCraft apps and connected online services. Every project sandbox gets the same servers.</p>
				<ul class="apps">
					<li>
						<label class:disabled={!hub.state.shared.blender}>
							<input type="checkbox" checked={hub.state.shared.blender} disabled />
							<span class="mono">B</span>
							<span class="name">Blender</span>
							<span class="group">{hub.state.shared.blender ? '3D · headless MCP' : 'not installed'}</span>
						</label>
					</li>
					{#each installedApps as app (app.id)}
						<li>
							<label>
								<input type="checkbox" checked={hub.state.shared.apps.includes(app.id)} onchange={(e) => toggleApp(app.id, e.currentTarget.checked)} />
								{#if app.icon}<img src={app.icon} alt="" width="20" height="20" />{:else}<span class="mono">{app.name[0]}</span>{/if}
								<span class="name">{app.name}</span>
								<span class="group">{app.group}</span>
							</label>
						</li>
					{:else}
						<li class="empty">No ArtCraft apps are installed in this container.</li>
					{/each}
				</ul>
			</section>
			<section>
				<div class="section-head">
					<h3>Online services</h3>
					<a class="btn ghost sm" href="/apps#services" onclick={() => dialog?.close()}>Manage</a>
				</div>
				<p class="lead">Remote MCP servers signed in to your accounts, shared by every agent. They can spend your credits.</p>
				<ul class="apps">
					{#each hub.state.connectors as c (c.id)}
						<li>
							<label class:disabled={!c.connected}>
								<input
									type="checkbox"
									checked={hub.state.shared.connectors.includes(c.id)}
									disabled={!c.connected}
									onchange={(e) => toggleConnector(c.id, e.currentTarget.checked)}
								/>
								<span class="name">{c.name}</span>
								<span class="group">{c.connected ? 'connected' : 'not connected'}</span>
							</label>
						</li>
					{/each}
				</ul>
			</section>
			<section>
				<h3>Shared skills</h3>
				<p class="lead">Every agent (and every project sandbox) can use the same skills:</p>
				<ul class="skills">
					{#each hub.state.skills as skill (skill)}
						<li><code>{skill}</code></li>
					{:else}
						<li class="empty">No shared skills found.</li>
					{/each}
				</ul>
			</section>
		</div>

		<footer>
			<span class="hint">Changes apply to the agent’s next message.</span>
			<button class="btn primary" disabled={testing} onclick={test}>
				<Icon name="plug" />{testing ? 'Testing…' : 'Test connection'}
			</button>
		</footer>
	{/if}
</dialog>

<style>
	dialog {
		width: min(620px, calc(100vw - 32px));
		max-height: min(88dvh, 900px);
		padding: 0;
		background: var(--raised);
		color: var(--fg);
		border: 1px solid #555;
		border-radius: var(--radius-lg);
		box-shadow: 0 18px 48px #000c;
		overflow: hidden;
	}
	dialog[open] {
		display: flex;
		flex-direction: column;
		animation: enter var(--dur-panel) var(--ease-out);
	}
	dialog::backdrop {
		background: rgb(2 6 23 / 0.7);
	}
	@keyframes enter {
		from {
			opacity: 0;
			transform: scale(0.96) translateY(6px);
		}
	}
	header,
	footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		padding: var(--space-4) var(--space-5);
	}
	header {
		background: #4b4b4b;
		padding: var(--space-2) var(--space-3) var(--space-2) var(--space-4);
		align-items: center;
	}
	header > div {
		flex: 1;
		text-align: center;
	}
	h2 {
		font-size: var(--text-lg);
	}
	.status {
		justify-content: center;
	}
	h3 {
		font-size: var(--text-md);
		color: var(--fg);
	}
	section {
		background: var(--card);
		border: 1px solid #4a4a4a;
		border-radius: var(--radius);
		padding: var(--space-3);
	}
	label.disabled {
		opacity: 0.6;
	}
	.status {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin: var(--space-1) 0 0;
		font-size: var(--text-sm);
		color: var(--fg-muted);
	}
	.body {
		overflow-y: auto;
		padding: var(--space-3) var(--space-4);
		display: grid;
		gap: var(--space-3);
	}
	section {
		display: grid;
		gap: var(--space-3);
	}
	.section-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}
	.lead {
		margin: 0;
		color: var(--fg-muted);
		font-size: var(--text-sm);
	}
	.row {
		display: flex;
		gap: var(--space-2);
		align-items: center;
	}
	.row.tight {
		gap: 0;
	}
	.error {
		margin: 0;
		color: #fca5a5;
		font-size: var(--text-sm);
		white-space: pre-wrap;
	}
	.apps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
		gap: var(--space-1);
	}
	.apps label {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-height: 36px;
		padding: var(--space-1) var(--space-2);
		border-radius: var(--radius-sm);
		cursor: pointer;
	}
	.apps label:hover {
		background: var(--muted);
	}
	.apps input {
		accent-color: var(--select);
		width: 16px;
		height: 16px;
		margin: 0;
	}
	.apps img {
		border-radius: 4px;
	}
	.mono {
		display: grid;
		place-items: center;
		width: 20px;
		height: 20px;
		border-radius: 4px;
		background: var(--muted);
		font: 600 11px var(--font-heading);
	}
	.name {
		font-weight: 500;
	}
	.group {
		margin-left: auto;
		font-size: 11px;
		color: var(--fg-muted);
	}
	.empty {
		color: var(--fg-muted);
		font-size: var(--text-sm);
	}
	.skills {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.skills code {
		font-size: 11px;
	}
	footer {
		border-top: 1px solid #4a4a4a;
		padding: var(--space-3) var(--space-4);
	}
	.hint {
		font-size: var(--text-xs);
		color: var(--fg-muted);
	}
</style>
