<script lang="ts">
	import Icon from './Icon.svelte';
	import { fmtSize } from './FileChips.svelte';
	import type { FileRef } from '#lib/types.ts';

	let { open = $bindable(false), onpick }: { open: boolean; onpick: (files: FileRef[]) => void } = $props();

	interface Entry {
		name: string;
		dir: boolean;
		size: number;
		mtime: number;
	}
	let dialog: HTMLDialogElement | undefined = $state();
	let root: 'me' | 'shared' = $state('me');
	let path = $state('');
	let entries: Entry[] = $state([]);
	let query = $state('');
	let loading = $state(false);
	let err = $state('');
	/** chosen files across folders, keyed by root:path */
	let chosen = $state(new Map<string, FileRef>());
	let search: HTMLInputElement | undefined = $state();

	let crumbs = $derived(path ? path.split('/') : []);
	let shown = $derived(entries.filter((e) => !query.trim() || e.name.toLowerCase().includes(query.trim().toLowerCase())));
	const join = (n: string) => (path ? `${path}/${n}` : n);
	const keyOf = (r: string, p: string) => `${r}:${p}`;

	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) {
			chosen = new Map();
			query = '';
			dialog.showModal();
			setTimeout(() => search?.focus(), 30);
		} else if (!open && dialog.open) dialog.close();
	});
	$effect(() => {
		if (!open) return;
		void root, path;
		load();
	});

	async function load() {
		loading = true;
		const res = await fetch(`/api/files?root=${root}&path=${encodeURIComponent(path)}`).catch(() => null);
		const j = res ? await res.json().catch(() => ({})) : { error: 'Hub unreachable' };
		loading = false;
		if (j.error) {
			err = j.error;
			entries = [];
			return;
		}
		err = '';
		entries = (j.entries as Entry[]).filter((e) => !e.name.startsWith('.'));
	}

	function toggle(e: Entry) {
		const p = join(e.name);
		const k = keyOf(root, p);
		const next = new Map(chosen);
		if (next.has(k)) next.delete(k);
		else next.set(k, { root, path: p, name: e.name, size: e.size, mtime: e.mtime });
		chosen = next;
	}
	function confirm() {
		onpick([...chosen.values()]);
		open = false;
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && chosen.size) {
			e.preventDefault();
			confirm();
		}
	}
</script>

<dialog bind:this={dialog} aria-labelledby="ref-title" onclose={() => (open = false)} onkeydown={onKey}>
	<header>
		<h2 id="ref-title">Reference files</h2>
		<button class="btn ghost icon-only" aria-label="Close" onclick={() => (open = false)}><Icon name="x" /></button>
	</header>

	<div class="panel-strip" role="tablist" aria-label="Location">
		<button class="panel-tab" role="tab" aria-selected={root === 'me'} onclick={() => ((root = 'me'), (path = ''))}>My files</button>
		<button class="panel-tab" role="tab" aria-selected={root === 'shared'} onclick={() => ((root = 'shared'), (path = ''))}>Shared</button>
	</div>

	<div class="bar">
		<nav class="crumbs" aria-label="Folder">
			<button class="crumb" onclick={() => (path = '')}>{root === 'me' ? 'My files' : 'Shared'}</button>
			{#each crumbs as c, i}
				<span aria-hidden="true">/</span>
				<button class="crumb" onclick={() => (path = crumbs.slice(0, i + 1).join('/'))}>{c}</button>
			{/each}
		</nav>
		<label class="search">
			<Icon name="search" size={14} />
			<span class="visually-hidden">Filter this folder</span>
			<input class="input" bind:this={search} bind:value={query} placeholder="Filter" />
		</label>
	</div>

	<ul class="list" aria-label="Files" aria-busy={loading}>
		{#if path}
			<li><button class="row" onclick={() => (path = crumbs.slice(0, -1).join('/'))}><Icon name="back" size={16} /><span class="nm">..</span></button></li>
		{/if}
		{#each shown as e (e.name)}
			<li>
				{#if e.dir}
					<button class="row" onclick={() => (path = join(e.name))}>
						<span class="ico folder"><Icon name="folder" size={16} /></span><span class="nm">{e.name}</span><Icon name="right" size={14} />
					</button>
				{:else}
					{@const on = chosen.has(keyOf(root, join(e.name)))}
					<label class="row" class:on>
						<input type="checkbox" checked={on} onchange={() => toggle(e)} />
						<span class="ico"><Icon name="file" size={16} /></span>
						<span class="nm">{e.name}</span>
						<span class="sz">{fmtSize(e.size)}</span>
					</label>
				{/if}
			</li>
		{:else}
			<li class="empty">{loading ? 'Loading…' : err || (query ? `Nothing matches “${query}”.` : 'This folder is empty.')}</li>
		{/each}
	</ul>

	<footer>
		{#if chosen.size}
			<span class="picked" title={[...chosen.values()].map((f) => f.path).join('\n')}>{chosen.size} selected</span>
			<button class="btn ghost sm" onclick={() => (chosen = new Map())}>Clear</button>
		{:else}
			<span class="picked muted">Select files to reference in your message</span>
		{/if}
		<span class="spacer"></span>
		<button class="btn ghost" onclick={() => (open = false)}>Cancel</button>
		<button class="btn primary" disabled={!chosen.size} onclick={confirm}>Reference {chosen.size || ''} file{chosen.size === 1 ? '' : 's'}</button>
	</footer>
</dialog>

<style>
	dialog {
		width: min(640px, calc(100vw - 24px));
		height: min(620px, calc(100dvh - 48px));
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
		background: rgb(0 0 0 / 0.6);
	}
	@keyframes enter {
		from {
			opacity: 0;
			transform: scale(0.97) translateY(6px);
		}
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 6px 6px 6px 16px;
		background: #4b4b4b;
	}
	h2 {
		font-size: var(--text-md);
	}
	.bar {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 6px var(--space-3);
		border-bottom: 1px solid var(--line);
		background: var(--surface);
	}
	.crumbs {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px;
		font-size: var(--text-xs);
		color: var(--fg-muted);
	}
	.crumb {
		background: none;
		border: 0;
		padding: 2px 4px;
		border-radius: 3px;
		color: var(--accent-soft);
		font: inherit;
		cursor: pointer;
	}
	.crumb:hover {
		background: var(--muted);
	}
	.search {
		position: relative;
		display: flex;
		align-items: center;
		width: 180px;
	}
	.search :global(svg) {
		position: absolute;
		left: 8px;
		color: var(--fg-muted);
		pointer-events: none;
	}
	.search .input {
		padding: 4px 8px 4px 26px;
	}
	.list {
		flex: 1;
		overflow-y: auto;
		list-style: none;
		margin: 0;
		padding: 4px;
		background: var(--surface);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
		min-height: 36px;
		padding: 4px 10px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--fg);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:hover {
		background: var(--card);
	}
	.row.on {
		background: color-mix(in srgb, var(--select) 22%, transparent);
	}
	.row input {
		accent-color: var(--select);
		width: 16px;
		height: 16px;
		margin: 0;
	}
	.ico {
		color: var(--fg-muted);
		display: grid;
	}
	.ico.folder {
		color: #d9b45a;
	}
	.nm {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sz {
		font-size: var(--text-xs);
		color: var(--fg-muted);
		font-variant-numeric: tabular-nums;
	}
	.empty {
		padding: var(--space-5);
		text-align: center;
		color: var(--fg-muted);
	}
	footer {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		border-top: 1px solid #4a4a4a;
	}
	.picked {
		font-size: var(--text-sm);
		font-weight: 600;
	}
	.picked.muted {
		font-weight: 400;
		color: var(--fg-muted);
	}
	.spacer {
		flex: 1;
	}
	@media (max-width: 520px) {
		.search {
			width: 120px;
		}
	}
</style>
