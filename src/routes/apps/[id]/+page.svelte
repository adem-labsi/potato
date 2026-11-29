<script lang="ts">
	import { onMount } from 'svelte';
	import { fade } from 'svelte/transition';
	import { beforeNavigate, replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import Icon from '#lib/components/Icon.svelte';
	import Select, { type SelectOption } from '#lib/components/Select.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const hub = useHub();

	let app = $derived(data.apps.find((a) => a.id === page.params.id));
	let frame: HTMLIFrameElement | undefined = $state();
	let ready = $state(false);
	let failed = $state('');
	let dirty = $state(false);
	/** file currently open: root ('me' = private folder, 'shared') + path inside it */
	let current: string | null = $state(null);
	let curRoot: 'me' | 'shared' = $state('me');
	const label = (root: string, p: string) => `${root === 'shared' ? '/shared' : '~'}/${p}`;
	let status: { text: string; tone: 'ok' | 'err' | 'info' } | null = $state(null);
	let fileOptions: SelectOption[] = $state([]);
	let pick = $state('');
	let pending: string | null = null;

	const dirOf = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '');
	const baseOf = (p: string) => p.split('/').pop() ?? p;
	let src = $derived(app ? `/artcraft/${app.id}/${app.bridge ? '?host=parent&author=You' : ''}` : '');

	async function loadFiles() {
		if (!app?.bridge || !app.opens.length) return;
		const lists = await Promise.all(
			(['me', 'shared'] as const).map((root) =>
				fetch(`/api/files?root=${root}&find=${app!.opens.join(',')}`)
					.then((x) => x.json())
					.then((r) => (r.files ?? []).map((f: { path: string; mtime: number }) => ({ ...f, root })))
					.catch(() => [])
			)
		);
		fileOptions = lists
			.flat()
			.sort((a, b) => b.mtime - a.mtime)
			.map((f) => ({
				value: `${f.root}:${f.path}`,
				label: baseOf(f.path),
				hint: f.root === 'shared' ? `/shared/${dirOf(f.path)}` : `My files/${dirOf(f.path)}`
			}));
	}

	function flash(text: string, tone: 'ok' | 'err' | 'info' = 'ok') {
		status = { text, tone };
		if (tone !== 'err') setTimeout(() => status?.text === text && (status = null), 5000);
	}

	async function openFile(spec: string) {
		const [root, path] = spec.includes(':') ? [spec.slice(0, spec.indexOf(':')) as 'me' | 'shared', spec.slice(spec.indexOf(':') + 1)] : (['me', spec] as const);
		if (!app || !frame?.contentWindow) return;
		if (!ready) {
			pending = `${root}:${path}`;
			return;
		}
		if (dirty && !confirm('Discard unsaved changes in the open file?')) return;
		flash(`Opening ${baseOf(path)}…`, 'info');
		const res = await fetch(`/api/files/raw?root=${root}&path=${encodeURIComponent(path)}`).catch(() => null);
		if (!res?.ok) return flash(`Could not read ${label(root, path)}`, 'err');
		const bytes = await res.arrayBuffer();
		frame.contentWindow.postMessage({ type: `${app.id}:open`, name: baseOf(path), bytes }, location.origin, [bytes]);
		current = path;
		curRoot = root;
		pick = `${root}:${path}`;
		dirty = false;
		const url = new URL(page.url.href);
		url.searchParams.set('file', path);
		url.searchParams.set('root', root);
		replaceState(url, {});
		flash(`Opened ${label(root, path)}`);
	}

	async function save(name: string, saveAs: boolean, bytes: ArrayBuffer) {
		// Save over the open file; Save As / exports land next to it under their own name.
		const target = !saveAs && current && baseOf(current) === name ? current : (current && dirOf(current) ? `${dirOf(current)}/` : '') + name;
		flash(`Saving ${target}…`, 'info');
		const res = await fetch(`/api/files/raw?root=${curRoot}&path=${encodeURIComponent(target)}`, { method: 'PUT', body: bytes }).catch(() => null);
		if (!res?.ok) return flash(`Saving ${label(curRoot, target)} failed`, 'err');
		if (saveAs || !current) current = target;
		if (target === current) dirty = false;
		flash(`Saved to ${label(curRoot, target)}`);
		loadFiles();
	}

	function onMessage(e: MessageEvent) {
		if (!app || e.source !== frame?.contentWindow || e.origin !== location.origin) return;
		const d = e.data as { type?: string; [k: string]: unknown };
		if (typeof d?.type !== 'string' || !d.type.startsWith(`${app.id}:`)) return;
		const kind = d.type.slice(app.id.length + 1);
		if (kind === 'ready') {
			ready = true;
			const f = page.url.searchParams.get('file');
			const want = pending ?? (f ? `${page.url.searchParams.get('root') === 'shared' ? 'shared' : 'me'}:${f}` : null);
			pending = null;
			if (want) openFile(want);
		} else if (kind === 'save') save(String(d.name ?? 'untitled'), !!d.saveAs, d.bytes as ArrayBuffer);
		else if (kind === 'dirty') dirty = !!d.dirty;
		else if (kind === 'failed') failed = String(d.error ?? 'The app could not start.');
	}

	onMount(() => {
		loadFiles();
		const guard = (e: BeforeUnloadEvent) => {
			if (dirty) e.preventDefault();
		};
		addEventListener('beforeunload', guard);
		return () => removeEventListener('beforeunload', guard);
	});
	beforeNavigate((nav) => {
		if (dirty && nav.type !== 'leave' && !confirm(`${app?.name} has unsaved changes. Leave anyway?`)) nav.cancel();
	});
	// refresh the file list when agents add files
	$effect(() => {
		void hub.filesVersion;
		loadFiles();
	});
</script>

<svelte:head><title>{app?.name ?? 'App'} · Agent Hub</title></svelte:head>
<svelte:window onmessage={onMessage} />

{#if !app || !app.webInstalled}
	<div class="missing">
		<h1>{app ? `${app.name} has no browser build` : 'Unknown app'}</h1>
		<p>{app ? 'Agents can still use it through MCP.' : 'Pick an app from the list.'}</p>
		<a class="btn" href="/apps"><Icon name="back" />All apps</a>
	</div>
{:else}
	<div class="viewer">
		<header class="bar">
			<a class="btn ghost icon-only" href="/apps" aria-label="All apps"><Icon name="back" /></a>
			{#if app.icon}<img src={app.icon} alt="" width="22" height="22" />{/if}
			<h1>{app.name}</h1>
			{#if app.bridge}
				<span class="doc" title={current ? label(curRoot, current) : ''}>
					{#if current}
						<span class="path">{label(curRoot, current)}</span>
						{#if dirty}<span class="dirty" title="Unsaved changes">●<span class="visually-hidden">Unsaved changes</span></span>{/if}
					{:else}
						<span class="muted">{ready ? 'New document · saves go to My files' : 'Starting…'}</span>
					{/if}
				</span>
				{#if app.opens.length}
					<div class="picker">
						<Select
							options={fileOptions}
							bind:value={pick}
							placeholder={fileOptions.length ? 'Open a file…' : 'No matching files yet'}
							disabled={!fileOptions.length || !ready}
							onchange={(p) => openFile(p)}
						/>
					</div>
				{/if}
			{:else}
				<span class="muted note">This app saves by downloading. Upload results into My files from the Files tab.</span>
			{/if}
			<a class="btn ghost sm" href={src} target="_blank" rel="noopener"><Icon name="external" size={14} />New tab</a>
		</header>

		{#if status}
			<div class="status {status.tone}" role="status" transition:fade={{ duration: 150 }}>
				<Icon name={status.tone === 'err' ? 'alert' : status.tone === 'ok' ? 'check' : 'clock'} size={14} />{status.text}
				{#if status.tone === 'err'}<button class="btn ghost icon-only sm" aria-label="Dismiss" onclick={() => (status = null)}><Icon name="x" size={12} /></button>{/if}
			</div>
		{/if}
		{#if failed}<p class="failed" role="alert">{failed}</p>{/if}

		<iframe
			bind:this={frame}
			{src}
			title="{app.name} — {app.purpose}"
			allow="fullscreen; clipboard-read; clipboard-write"
			allowfullscreen
		></iframe>
	</div>
{/if}

<style>
	.viewer {
		position: relative;
		display: flex;
		flex-direction: column;
		height: 100%;
		min-height: 0;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		background: var(--surface);
		border-bottom: 1px solid var(--line);
		min-height: 48px;
		flex-wrap: wrap;
	}
	.bar img {
		border-radius: 4px;
	}
	h1 {
		font-size: var(--text-md);
	}
	.doc {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
		flex: 1;
		font: 500 var(--text-xs) var(--font-mono);
	}
	.path {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--fg-2);
	}
	.dirty {
		color: var(--warn);
		font-size: 10px;
	}
	.muted {
		color: var(--fg-muted);
		font-family: var(--font-body);
	}
	.note {
		flex: 1;
		font-size: var(--text-xs);
	}
	.picker {
		width: min(320px, 40vw);
	}
	.status {
		position: absolute;
		top: 56px;
		left: 50%;
		translate: -50% 0;
		z-index: 5;
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		padding: 6px var(--space-3);
		border-radius: 999px;
		background: var(--card);
		border: 1px solid var(--line-strong);
		font-size: var(--text-xs);
		box-shadow: 0 8px 24px #0008;
	}
	.status.ok {
		border-color: color-mix(in srgb, var(--accent) 60%, transparent);
		color: #bbf7d0;
	}
	.status.err {
		border-color: color-mix(in srgb, var(--danger) 60%, transparent);
		color: #fecaca;
	}
	.failed {
		margin: 0;
		padding: var(--space-2) var(--space-3);
		background: color-mix(in srgb, var(--danger) 14%, var(--bg));
		color: #fecaca;
		font-size: var(--text-sm);
	}
	iframe {
		flex: 1;
		width: 100%;
		border: 0;
		background: #fff;
	}
	.missing {
		display: grid;
		place-content: center;
		justify-items: center;
		gap: var(--space-2);
		height: 100%;
		text-align: center;
		color: var(--fg-muted);
	}
	.missing h1 {
		color: var(--fg);
		font-size: var(--text-lg);
	}
	@media (max-width: 720px) {
		.picker {
			width: 100%;
			order: 10;
		}
	}
</style>
