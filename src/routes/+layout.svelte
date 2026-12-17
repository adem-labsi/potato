<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { fly } from 'svelte/transition';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import favicon from '#lib/assets/favicon.svg';
	import Icon from '#lib/components/Icon.svelte';
	import { HubClient, elapsed, setHub } from '#lib/hub.svelte.ts';
	import { UploadQueue, setUploads } from '#lib/uploads.svelte.ts';
	import UploadPanel from '#lib/components/UploadPanel.svelte';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	// svelte-ignore state_referenced_locally
	const signedIn = !!data.state;
	// svelte-ignore state_referenced_locally
	const hub = setHub(
		new HubClient(
			data.state ?? {
				agents: {},
				order: [],
				activeId: null,
				hasClaudeToken: false,
				connectors: [],
				teamMode: false,
				me: { username: '', role: 'user' },
				projects: [],
				activeProjectId: null,
				skills: [],
				shared: { apps: [], connectors: [], blender: false }
			}
		)
	);

	// log in → select a project → its chat, files and apps
	let nav = $derived(
		[
			...(hub.project ? [{ href: '/', label: 'Chat' }, { href: '/files', label: 'Files' }, { href: '/apps', label: 'Apps' }] : []),
			...(hub.state.me.role === 'admin' ? [{ href: '/admin/users', label: 'Users' }] : [])
		].map((n, i) => ({ ...n, key: String(i + 1) }))
	);
	const current = (href: string) => (href === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(href));
	// chats, files and apps live in the selected project
	let gated = $derived(['/', '/files', '/apps'].some(current));
	// the project this tab shows: follows the selection (also from other tabs), but never throws away unsaved app changes
	// svelte-ignore state_referenced_locally
	let shown = $state(hub.state.activeProjectId);
	$effect(() => {
		if (!hub.dirty) shown = hub.state.activeProjectId;
	});
	$effect(() => {
		if (signedIn && gated && !shown) goto('/projects');
	});
	async function switchProject(e: Event & { currentTarget: HTMLSelectElement }) {
		const select = e.currentTarget;
		const id = select.value;
		if (id === 'all') {
			select.value = hub.state.activeProjectId ?? '';
			goto('/projects');
			return;
		}
		if (hub.dirty && !confirm('The open app has unsaved changes. Switch project anyway?')) {
			select.value = hub.state.activeProjectId ?? '';
			return;
		}
		hub.dirty = false;
		const r = await hub.act({ action: 'projectSetActive', id });
		// an app's address names a file of the previous project
		if (r.error) return;
		if (page.url.pathname.startsWith('/apps/')) goto('/apps');
		else if (!gated) goto('/');
	}
	let working = $derived(hub.ordered.filter((a) => a.activity));

	// uploads keep running in the background while people move around the app
	const uploads = setUploads(new UploadQueue());
	onMount(() => {
		const stop = signedIn ? hub.connect() : undefined;
		// don't let a page reload silently drop uploads in progress
		const guard = (e: BeforeUnloadEvent) => {
			if (uploads.pending.length) e.preventDefault();
		};
		addEventListener('beforeunload', guard);
		return () => {
			stop?.();
			removeEventListener('beforeunload', guard);
		};
	});

	function onKey(e: KeyboardEvent) {
		if (!e.altKey || e.ctrlKey || e.metaKey) return;
		const item = nav.find((n) => n.key === e.key);
		if (item) {
			e.preventDefault();
			goto(item.href);
		}
	}
	$effect(() => {
		if (!hub.notice) return;
		const t = setTimeout(() => (hub.notice = ''), 6000);
		return () => clearTimeout(t);
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<link rel="preconnect" href="https://fonts.googleapis.com" />
	<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous" />
	<link
		rel="stylesheet"
		href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=JetBrains+Mono:wght@500&display=swap"
	/>
</svelte:head>

<svelte:window onkeydown={onKey} />

{#if !signedIn}
	<div class="window bare">{@render children()}</div>
{:else}
<div class="window">
	<header class="menubar">
		<a class="brand" href="/" aria-label="Agent Hub home">
			<span class="logo"><Icon name="bot" size={14} /></span>
			<span>Agent Hub</span>
		</a>
		<nav aria-label="Workspaces">
			{#each nav as n}
				<a href={n.href} class="ws" aria-current={current(n.href) ? 'page' : undefined} title="{n.label} (Alt+{n.key})">{n.label}</a>
			{/each}
		</nav>
		<div class="title">
			{#if hub.project}
				<label class="project">
					<Icon name="folder" size={14} />
					<span class="visually-hidden">Project</span>
					<select class="input" value={hub.state.activeProjectId} onchange={switchProject}>
						{#each hub.state.projects as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
						<option value="all">All projects / new project…</option>
					</select>
				</label>
			{/if}
		</div>
		<div class="right">
			{#if working.length}
				<span class="busy"><span class="spinner" aria-hidden="true"></span>{working.length} working</span>
			{/if}
			<span class="live" class:on={hub.live} role="status">
				<span class="dot" class:tone-ok={hub.live} class:tone-off={!hub.live}></span>{hub.live ? 'Live' : 'Reconnecting…'}
			</span>
			<a class="user" href="/account" title="Account and password">{hub.state.me.username}{#if hub.state.me.role === 'admin'}<span class="badge">admin</span>{/if}</a>
			<form method="POST" action="/logout"><button class="btn ghost sm" type="submit">Sign out</button></form>
		</div>
	</header>

	<div class="content">
		{#if gated && shown !== hub.state.activeProjectId}
			<div class="moved" role="alert">
				<Icon name="alert" size={14} />
				<span>Another project was selected elsewhere. This app still has unsaved changes from {hub.state.projects.find((p) => p.id === shown)?.name ?? 'the previous project'}.</span>
				<button class="btn sm primary" onclick={() => hub.act({ action: 'projectSetActive', id: shown })}>Go back to it</button>
				<button class="btn sm" onclick={() => ((hub.dirty = false), goto('/apps'))}>Discard changes</button>
			</div>
		{/if}
		{#if gated}
			<!-- a fresh page per project: nothing from the previous one stays open -->
			{#key shown}{#if shown}{@render children()}{/if}{/key}
		{:else}
			{@render children()}
		{/if}
	</div>

	<footer class="statusbar" aria-label="Status">
		{#if working.length}
			{#each working as a (a.id)}
				<span class="item" title={a.activity?.label}>
					<span class="spinner" aria-hidden="true"></span>
					<b>{a.name}</b>
					<span class="what">{a.activity?.label}</span>
					<span class="time">{elapsed(hub.now - (a.activity?.stepStartedAt ?? hub.now))}</span>
				</span>
			{/each}
		{:else}
			<span class="item muted">{!hub.project ? 'Select or create a project' : hub.active ? `Ready · messages go to ${hub.active.name}` : 'No agent available: connect and enable one in Chats'}</span>
		{/if}
		<span class="spacer"></span>
		{#if nav.length > 1}<span class="item muted hide-sm"><kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>{nav.length}</kbd> pages</span>{/if}
	</footer>
</div>
{/if}

{#if signedIn}<UploadPanel />{/if}

{#if hub.notice}
	<div class="toast" role="alert" transition:fly={{ y: 8, duration: 160 }}>
		<Icon name="alert" />
		<span>{hub.notice}</span>
		<button class="btn ghost icon-only sm" aria-label="Dismiss" onclick={() => (hub.notice = '')}><Icon name="x" size={14} /></button>
	</div>
{/if}

<style>
	.window {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		height: 100dvh;
	}
	.window.bare {
		grid-template-rows: 1fr;
		display: flex;
	}
	.menubar {
		display: grid;
		grid-template-columns: auto auto 1fr auto;
		align-items: center;
		gap: var(--space-4);
		height: 40px;
		padding: 0 var(--space-3);
		background: var(--surface);
		border-bottom: 1px solid var(--line);
	}
	.brand {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		color: var(--fg);
		text-decoration: none;
		font-weight: 600;
	}
	.logo {
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		border-radius: 5px;
		background: var(--accent);
		color: #fff;
	}
	nav {
		display: flex;
		gap: var(--space-4);
	}
	.ws {
		position: relative;
		padding: 10px 2px;
		color: var(--fg-2);
		text-decoration: none;
		font-size: 14px;
	}
	.ws:hover {
		color: var(--fg);
	}
	.ws[aria-current='page'] {
		color: var(--fg);
	}
	.ws[aria-current='page']::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		bottom: 6px;
		height: 1.5px;
		background: var(--fg);
	}
	.project {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--fg-2);
	}
	.project select {
		width: auto;
		max-width: 260px;
		height: 26px;
		padding: 0 6px;
		font-size: var(--text-sm);
		font-weight: 600;
	}
	.moved {
		position: absolute;
		z-index: 20;
		inset: 8px 8px auto;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--warn);
		border-radius: var(--radius);
		background: var(--raised);
	}
	.title {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-width: 0;
		justify-self: center;
		font-weight: 600;
		color: var(--fg);
	}
	.right {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		font-size: var(--text-xs);
	}
	.busy {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--info);
	}
	.user {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--fg);
		text-decoration: none;
		font-weight: 600;
	}
	.user:hover {
		text-decoration: underline;
	}
	.live {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--fg-muted);
	}
	.content {
		position: relative;
		min-width: 0;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.statusbar {
		display: flex;
		align-items: center;
		gap: var(--space-4);
		height: 24px;
		padding: 0 var(--space-3);
		background: var(--surface);
		border-top: 1px solid var(--line);
		font-size: var(--text-xs);
		color: var(--fg-2);
		overflow: hidden;
		white-space: nowrap;
	}
	.item {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}
	.item b {
		font-weight: 600;
	}
	.what {
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 46ch;
	}
	.time {
		color: var(--fg-muted);
		font-variant-numeric: tabular-nums;
	}
	.muted {
		color: var(--fg-muted);
	}
	.spacer {
		flex: 1;
	}
	.toast {
		position: fixed;
		right: var(--space-4);
		top: 48px;
		z-index: 50;
		max-width: min(480px, calc(100vw - 32px));
		display: flex;
		align-items: flex-start;
		gap: var(--space-2);
		padding: var(--space-3);
		background: var(--raised);
		border: 1px solid color-mix(in srgb, var(--danger) 55%, var(--line-strong));
		border-radius: var(--radius);
		box-shadow: 0 12px 32px #000a;
		color: #ffc7c2;
		white-space: pre-wrap;
	}
	.toast span {
		flex: 1;
	}
	@media (max-width: 720px) {
		.menubar {
			grid-template-columns: auto 1fr auto;
			gap: var(--space-3);
		}
		.title,
		.brand span:last-child,
		.hide-sm,
		.user :global(.badge),
		.busy {
			display: none;
		}
		.menubar {
			padding: 0 var(--space-2);
		}
		nav {
			gap: var(--space-3);
		}
		.right {
			gap: var(--space-2);
		}
		/* keep only the dot for the live indicator */
		.live {
			font-size: 0;
		}
	}
</style>
