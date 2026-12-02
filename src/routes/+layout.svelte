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
	const hub = setHub(new HubClient(data.state ?? { agents: {}, order: [], activeId: null, hasClaudeToken: false, connectors: [], teamMode: false, me: { username: '', role: 'user' } }));

	let nav = $derived([
		{ href: '/', label: 'Chats', key: '1' },
		{ href: '/files', label: 'Files', key: '2' },
		{ href: '/apps', label: 'Apps', key: '3' },
		...(hub.state.me.role === 'admin' ? [{ href: '/admin/users', label: 'Users', key: '4' }] : [])
	]);
	const current = (href: string) => (href === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(href));
	let title = $derived(
		page.url.pathname.startsWith('/apps/')
			? (data.apps.find((a) => a.id === page.params.id)?.name ?? 'App')
			: (nav.find((n) => current(n.href))?.label ?? 'Agent Hub')
	);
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
		<div class="title">{title}</div>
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
		{@render children()}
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
			<span class="item muted">{hub.active ? `Ready · messages go to ${hub.active.name}` : 'No agent available: connect and enable one in Chats'}</span>
		{/if}
		<span class="spacer"></span>
		<span class="item muted">Shared: <code>/shared</code></span>
		<span class="item muted hide-sm"><kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>3</kbd> workspaces</span>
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
	.title {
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
	.statusbar code {
		background: none;
		border: 0;
		padding: 0;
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
