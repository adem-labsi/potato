<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import type { AppStatus } from '#lib/artcraft.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const hub = useHub();

	const groups = ['Documents', 'Video & audio', 'Design & images'] as const;
	let byGroup = $derived(groups.map((g) => ({ g, apps: data.apps.filter((a) => a.group === g) })));
	const usedBy = (a: AppStatus) => hub.ordered.filter((ag) => ag.apps.includes(a.id)).map((ag) => ag.name);
	const usesService = (id: string) => hub.ordered.filter((ag) => ag.connectors.includes(id)).map((ag) => ag.name);

	function connect(id: string) {
		// sign-in runs in its own tab; the hub picks up the result over its live connection
		const w = window.open(`/api/connectors/start?id=${id}`, `connect-${id}`, 'width=520,height=720');
		if (!w) location.href = `/api/connectors/start?id=${id}`;
	}
	async function disconnect(id: string, name: string) {
		if (confirm(`Disconnect ${name}? Agents will lose access until you connect again.`)) await hub.act({ action: 'disconnect', id });
	}
</script>

<svelte:head><title>Apps · Agent Hub</title></svelte:head>

<div class="page">
	<header>
		<h1>Apps &amp; services</h1>
		<p>
			Agents drive these apps headlessly through MCP and save into the shared space. Open any of them here to
			work on the same files yourself; apps marked <span class="badge accent">Shared</span> open from and save
			straight to <code>/shared</code>.
		</p>
	</header>

	<section id="services" aria-labelledby="g-services">
		<h2 id="g-services">Online services</h2>
		<ul class="grid">
			{#each hub.state.connectors as c (c.id)}
				{@const agents = usesService(c.id)}
				<li class="card">
					<div class="top">
						<span class="mono" aria-hidden="true">{c.name.slice(0, 2)}</span>
						<div class="title">
							<h3>{c.name}</h3>
							<span class="ver">{new URL(c.url).host}</span>
						</div>
						{#if c.connected}<span class="badge ok">Connected</span>{:else}<span class="badge">Not connected</span>{/if}
					</div>
					<p class="purpose">{c.purpose}</p>
					<div class="meta">
						<Icon name="bot" size={14} />
						<span>{agents.length ? agents.join(', ') : 'No agent uses it'} · uses your {c.name} credits</span>
					</div>
					<div class="actions">
						{#if hub.state.me.role !== 'admin'}
							<span class="badge">{c.connected ? 'Managed by an admin' : 'An admin can connect it'}</span>
						{:else if c.connected}
							<button class="btn sm" onclick={() => connect(c.id)}><Icon name="refresh" size={14} />Reconnect</button>
							<button class="btn ghost sm danger" onclick={() => disconnect(c.id, c.name)}>Disconnect</button>
						{:else}
							<button class="btn primary sm" onclick={() => connect(c.id)}><Icon name="login" size={14} />Connect {c.name}</button>
						{/if}
						<a class="btn ghost sm" href={c.site} target="_blank" rel="noopener">Site</a>
					</div>
				</li>
			{/each}
		</ul>
	</section>

	{#each byGroup as { g, apps } (g)}
		<section aria-labelledby="g-{g}">
			<h2 id="g-{g}">{g}</h2>
			<ul class="grid">
				{#each apps as a (a.id)}
					{@const agents = usedBy(a)}
					<li class="card" class:off={!a.installed}>
						<div class="top">
							{#if a.icon}
								<img src={a.icon} alt="" width="36" height="36" />
							{:else}
								<span class="mono" aria-hidden="true">{a.name.slice(0, 2)}</span>
							{/if}
							<div class="title">
								<h3>{a.name}</h3>
								<span class="ver">{a.version ? `v${a.version}` : 'not installed'}</span>
							</div>
							{#if a.bridge && a.webInstalled}<span class="badge accent" title="Opens and saves files in /shared">Shared</span>{/if}
						</div>
						<p class="purpose">{a.purpose}</p>
						<div class="meta">
							<Icon name="bot" size={14} />
							<span>{agents.length ? agents.join(', ') : 'No agent uses it'}</span>
						</div>
						<div class="actions">
							{#if a.webInstalled}
								<a class="btn primary sm" href="/apps/{a.id}"><Icon name="external" size={14} />Open</a>
								<a class="btn ghost sm" href="/artcraft/{a.id}/" target="_blank" rel="noopener" aria-label="Open {a.name} in a new tab">New tab</a>
							{:else if a.installed}
								<span class="badge">Agents only</span>
							{:else}
								<span class="badge warn">Rebuild the container to install</span>
							{/if}
						</div>
					</li>
				{/each}
			</ul>
		</section>
	{/each}
</div>

<style>
	.page {
		height: 100%;
		overflow-y: auto;
		padding: var(--space-4) var(--space-4) var(--space-6);
		display: grid;
		align-content: start;
		gap: var(--space-5);
	}
	h1 {
		font-size: var(--text-lg);
	}
	header p {
		margin: var(--space-1) 0 0;
		color: var(--fg-muted);
		font-size: var(--text-sm);
		max-width: 86ch;
	}
	h2 {
		font-size: var(--text-md);
		font-weight: 600;
		color: var(--fg-2);
		margin-bottom: var(--space-2);
	}
	.grid {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: var(--space-2);
	}
	.card {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-3);
		background: var(--card);
		border: 1px solid #3a3a3a;
		border-radius: var(--radius);
		transition: border-color var(--dur-fast) var(--ease-out), transform var(--dur-fast) var(--ease-out);
	}
	.card:hover {
		border-color: var(--line-strong);
	}
	.card.off {
		opacity: 0.6;
	}
	.top {
		display: flex;
		align-items: center;
		gap: var(--space-3);
	}
	.top img {
		border-radius: var(--radius-sm);
	}
	.mono {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: var(--radius-sm);
		background: var(--muted);
		font: 700 var(--text-sm) var(--font-body);
		color: #fff;
		background: linear-gradient(135deg, #4074e0, #7a5af5);
	}
	.title {
		flex: 1;
		min-width: 0;
	}
	h3 {
		font-size: var(--text-md);
	}
	.ver {
		font: 500 11px var(--font-mono);
		color: var(--fg-muted);
	}
	.purpose {
		margin: 0;
		color: var(--fg-2);
		font-size: var(--text-sm);
		flex: 1;
	}
	.meta {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: var(--text-xs);
		color: var(--fg-muted);
	}
	.actions {
		display: flex;
		gap: var(--space-1);
		align-items: center;
	}
</style>
