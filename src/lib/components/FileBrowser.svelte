<script lang="ts">
	import Icon from './Icon.svelte';
	import { appsFor, type AppStatus } from '#lib/artcraft.ts';

	interface Entry {
		name: string;
		dir: boolean;
		size: number;
		mtime: number;
	}

	/** bump to reload (e.g. on a server "files" event) */
	let { version = 0, apps = [], admin = false }: { version?: number; apps?: AppStatus[]; admin?: boolean } = $props();
	type Root = 'me' | 'shared' | 'scratchpad' | 'users';
	const TABS: { id: Root; label: string; admin?: boolean }[] = [
		{ id: 'me', label: 'My files' },
		{ id: 'shared', label: 'Shared' },
		{ id: 'scratchpad', label: 'Scratchpad' },
		{ id: 'users', label: 'All users', admin: true }
	];
	const writable = (r: Root) => r === 'me' || r === 'shared';

	let root: Root = $state('me');
	let path = $state('');
	let entries: Entry[] = $state([]);
	let base = $state('');
	let err = $state('');
	let loading = $state(false);
	let uploading = $state('');
	let dragging = $state(false);
	let picker: HTMLInputElement | undefined = $state();
	let loadedAt = $state(Date.now());
	let recheck: ReturnType<typeof setTimeout> | undefined;
	const FRESH_MS = 6000;

	let crumbs = $derived(path ? path.split('/') : []);
	let webReady = $derived(new Set(apps.filter((a) => a.webInstalled).map((a) => a.id)));

	async function load() {
		loading = true;
		const res = await fetch(`/api/files?root=${root}&path=${encodeURIComponent(path)}`).catch(() => null);
		const j = res ? await res.json().catch(() => ({})) : { error: 'Hub unreachable' };
		loading = false;
		if (j.error) {
			err = j.error;
			if (path) path = ''; // folder vanished: back to the root
			else entries = [];
			return;
		}
		err = '';
		entries = j.entries;
		base = j.base;
		loadedAt = Date.now();
		// re-check soon so "writing…" markers clear once a file stops changing
		clearTimeout(recheck);
		if (entries.some((e) => !e.dir && loadedAt - e.mtime < FRESH_MS)) recheck = setTimeout(load, FRESH_MS);
	}

	$effect(() => {
		void root, path, version;
		load();
	});

	const join = (name: string) => (path ? `${path}/${name}` : name);
	const raw = (name: string, download = false) =>
		`/api/files/raw?root=${root}&path=${encodeURIComponent(join(name))}${download ? '&download' : ''}`;
	const openers = (name: string) =>
		writable(root) ? apps.filter((a) => webReady.has(a.id) && appsFor(name).some((x) => x.id === a.id)) : [];

	async function upload(files: FileList | File[]) {
		for (const f of Array.from(files)) {
			uploading = f.name;
			const res = await fetch(`/api/files/raw?root=${root}&path=${encodeURIComponent(join(f.name))}`, { method: 'PUT', body: f }).catch(() => null);
			if (!res?.ok) err = `Upload of ${f.name} failed`;
		}
		uploading = '';
		load();
	}

	function onDrop(e: DragEvent) {
		e.preventDefault();
		dragging = false;
		if (writable(root) && e.dataTransfer?.files.length) upload(e.dataTransfer.files);
	}

	function size(n: number) {
		if (n < 1024) return `${n} B`;
		const u = ['KB', 'MB', 'GB'];
		let i = -1;
		do {
			n /= 1024;
			i++;
		} while (n >= 1024 && i < u.length - 1);
		return `${n.toFixed(n < 10 ? 1 : 0)} ${u[i]}`;
	}
	const when = (t: number) =>
		new Date(t).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
</script>

<div
	class="fb"
	class:dragging
	role="region"
	aria-label="File browser"
	ondragover={(e) => {
		if (!writable(root)) return;
		e.preventDefault();
		dragging = true;
	}}
	ondragleave={(e) => e.currentTarget === e.target && (dragging = false)}
	ondrop={onDrop}
>
	<div class="panel-strip" role="tablist" aria-label="Location">
		{#each TABS.filter((t) => !t.admin || admin) as t (t.id)}
			<button class="panel-tab" role="tab" aria-selected={root === t.id} onclick={() => ((root = t.id), (path = ''))}>{t.label}</button>
		{/each}
	</div>
	<div class="bar">
		<nav class="crumbs" aria-label="Path">
			<button class="crumb" onclick={() => (path = '')}>{base || '/' + root}</button>
			{#each crumbs as c, i}
				<span aria-hidden="true">/</span>
				<button class="crumb" aria-current={i === crumbs.length - 1 ? 'location' : undefined} onclick={() => (path = crumbs.slice(0, i + 1).join('/'))}>{c}</button>
			{/each}
		</nav>
		{#if writable(root)}
			<input bind:this={picker} type="file" multiple hidden onchange={(e) => e.currentTarget.files && upload(e.currentTarget.files)} />
			<button class="btn sm" disabled={!!uploading} onclick={() => picker?.click()}>
				<Icon name="upload" size={14} />{uploading ? `Uploading ${uploading}…` : 'Upload'}
			</button>
		{/if}
		<button class="btn ghost icon-only sm" aria-label="Refresh" onclick={load} disabled={loading}><Icon name="refresh" size={14} /></button>
	</div>

	{#if err}<p class="err" role="alert">{err}</p>{/if}

	<div class="table" role="table" aria-label="Files">
		<div class="row head" role="row">
			<span role="columnheader" class="c-name">Name</span>
			<span role="columnheader" class="c-size">Size</span>
			<span role="columnheader" class="c-date">Modified</span>
			<span role="columnheader" class="c-act"><span class="visually-hidden">Actions</span></span>
		</div>
		{#if path}
			<button class="row link" role="row" onclick={() => (path = crumbs.slice(0, -1).join('/'))}>
				<span class="c-name" role="cell"><Icon name="back" size={16} /><span>..</span></span>
				<span role="cell"></span><span role="cell"></span><span role="cell"></span>
			</button>
		{/if}
		{#each entries as e (e.name)}
			{#if e.dir}
				<button class="row link" role="row" onclick={() => (path = join(e.name))}>
					<span class="c-name" role="cell"><span class="ico folder"><Icon name="folder" size={16} /></span><span class="nm">{e.name}</span></span>
					<span class="c-size muted" role="cell">—</span>
					<span class="c-date muted" role="cell">{when(e.mtime)}</span>
					<span class="c-act" role="cell"><Icon name="right" size={14} /></span>
				</button>
			{:else}
				{@const op = openers(e.name)}
				<div class="row" role="row">
					<span class="c-name" role="cell">
						<span class="ico"><Icon name="file" size={16} /></span>
						<a class="nm" href={raw(e.name)} target="_blank" rel="noopener">{e.name}</a>
						{#if loadedAt - e.mtime < FRESH_MS || e.name.includes('.part-')}
							<span class="fresh" title="Being written right now"><span class="spinner" aria-hidden="true"></span>writing…</span>
						{/if}
					</span>
					<span class="c-size muted" role="cell">{size(e.size)}</span>
					<span class="c-date muted" role="cell">{when(e.mtime)}</span>
					<span class="c-act" role="cell">
						{#each op.slice(0, 1) as a}
							<a class="btn sm" href="/apps/{a.id}?root={root}&file={encodeURIComponent(join(e.name))}" title="Open in {a.name}">
								{#if a.icon}<img src={a.icon} alt="" width="14" height="14" />{/if}Open in {a.name}
							</a>
						{/each}
						<a class="btn ghost icon-only sm" href={raw(e.name, true)} aria-label="Download {e.name}"><Icon name="download" size={14} /></a>
					</span>
				</div>
			{/if}
		{:else}
			<div class="empty">
				<Icon name="folder" size={28} />
				<p>
					{root === 'me'
						? 'Nothing here yet. Only you (and admins) can see this folder. Agents save what they make for you here; drop files to upload.'
						: root === 'shared'
							? 'Nothing shared yet. Everyone on the hub can see and change files here. Drop files to upload.'
							: root === 'scratchpad'
								? 'Your agents’ temporary files appear here.'
								: 'No user folders yet.'}
				</p>
			</div>
		{/each}
	</div>
</div>

<style>
	.fb {
		display: flex;
		flex-direction: column;
		min-height: 0;
		height: 100%;
		background: var(--surface);
		border: 1px solid var(--line);
		transition: border-color var(--dur-fast) var(--ease-out);
	}
	.fb.dragging {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 25%, transparent);
	}
	.bar {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		border-bottom: 1px solid var(--line);
		flex-wrap: wrap;
	}
	.fresh {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		flex: none;
		font-size: 11px;
		color: var(--info);
	}
	.crumbs {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 2px;
		flex-wrap: wrap;
		font: 500 var(--text-xs) var(--font-mono);
		color: var(--fg-muted);
	}
	.crumb {
		background: none;
		border: 0;
		padding: 2px 4px;
		border-radius: 4px;
		color: var(--accent-soft);
		font: inherit;
		cursor: pointer;
	}
	.crumb:hover {
		background: var(--muted);
	}
	.crumb[aria-current] {
		color: var(--fg);
	}
	.table {
		overflow-y: auto;
		padding: var(--space-1);
	}
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 80px 130px minmax(120px, auto);
		align-items: center;
		gap: var(--space-3);
		width: 100%;
		min-height: 40px;
		padding: 4px var(--space-3);
		border-radius: var(--radius-sm);
		background: none;
		border: 0;
		color: var(--fg);
		font: inherit;
		text-align: left;
	}
	.row.head {
		min-height: 28px;
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--fg-muted);
	}
	.row:not(.head):hover {
		background: var(--card);
	}
	.row.link {
		cursor: pointer;
	}
	.c-name {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-width: 0;
	}
	.ico {
		color: var(--fg-muted);
	}
	.ico.folder {
		color: #d9b45a;
	}
	.nm {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--fg);
		text-decoration: none;
	}
	a.nm:hover {
		text-decoration: underline;
	}
	.c-act {
		display: flex;
		justify-content: flex-end;
		align-items: center;
		gap: var(--space-1);
		color: var(--fg-muted);
	}
	.c-act img {
		border-radius: 3px;
	}
	.muted {
		color: var(--fg-muted);
		font-size: var(--text-xs);
		font-variant-numeric: tabular-nums;
	}
	.empty {
		display: grid;
		justify-items: center;
		gap: var(--space-2);
		padding: var(--space-6) var(--space-4);
		color: var(--fg-muted);
		text-align: center;
	}
	.empty p {
		margin: 0;
		max-width: 46ch;
		font-size: var(--text-sm);
	}
	.err {
		margin: var(--space-2) var(--space-3) 0;
		color: #fca5a5;
		font-size: var(--text-sm);
	}
	@media (max-width: 720px) {
		.row {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.c-size,
		.c-date {
			display: none;
		}
	}
</style>
