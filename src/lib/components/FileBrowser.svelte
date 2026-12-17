<script lang="ts">
	import Icon from './Icon.svelte';
	import ImageViewer, { type ViewerImage } from './ImageViewer.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import { fromDataTransfer, fromFileList, useUploads } from '#lib/uploads.svelte.ts';
	import { appsFor, isImage, type AppStatus } from '#lib/artcraft.ts';

	interface Entry {
		name: string;
		dir: boolean;
		size: number;
		mtime: number;
	}

	/** bump to reload (e.g. on a server "files" event) */
	let {
		version = 0,
		apps = [],
		admin = false,
		basePath = '',
		locked = false
	}: { version?: number; apps?: AppStatus[]; admin?: boolean; basePath?: string; locked?: boolean } = $props();
	type Root = 'me' | 'shared' | 'scratchpad' | 'users';
	const TABS: { id: Root; label: string; admin?: boolean }[] = [
		{ id: 'me', label: 'Project files' },
		{ id: 'shared', label: 'Shared' },
		{ id: 'scratchpad', label: 'Scratchpad' },
		{ id: 'users', label: 'All users', admin: true }
	];
	const writable = (r: Root) => r === 'me' || r === 'shared';

	let root: Root = $state('me');
	let path = $state('');
	// `basePath` (the project's folder) applies to the user's own roots, not to the shared space
	const prefix = $derived(root === 'me' || root === 'scratchpad' ? basePath : '');
	const fullPath = (rel = path) => [prefix, rel].filter(Boolean).join('/');
	let entries: Entry[] = $state([]);
	let base = $state('');
	let err = $state('');
	let loading = $state(false);
	const uploads = useUploads();
	const hub = useHub();
	let menuOpen = $state(false);
	let menuWrap: HTMLDivElement | undefined = $state();
	let dragging = $state(false);
	let picker: HTMLInputElement | undefined = $state();
	let folderPicker: HTMLInputElement | undefined = $state();
	let loadedAt = $state(Date.now());
	let recheck: ReturnType<typeof setTimeout> | undefined;
	const FRESH_MS = 6000;
	const HUB_DIRS = new Set(['.git', '.agent-hub', '.agents', '.claude', '.codex', '.opencode']);

	let crumbs = $derived(path ? path.split('/') : []);
	let webReady = $derived(new Set(apps.filter((a) => a.webInstalled).map((a) => a.id)));

	async function load() {
		loading = true;
		const res = await fetch(`/api/files?root=${root}&path=${encodeURIComponent(fullPath())}`).catch(() => null);
		const j = res ? await res.json().catch(() => ({})) : { error: 'Hub unreachable' };
		loading = false;
		if (j.error) {
			err = j.error;
			if (path) path = ''; // folder vanished: back to the root
			else entries = [];
			return;
		}
		err = '';
		// the hub's own folders in a project aren't the user's files
		entries = path ? j.entries : (j.entries as Entry[]).filter((e) => !HUB_DIRS.has(e.name));
		base = hub.project?.name ?? j.base;
		loadedAt = Date.now();
		// re-check soon so "writing…" markers clear once a file stops changing
		clearTimeout(recheck);
		if (entries.some((e) => !e.dir && loadedAt - e.mtime < FRESH_MS)) recheck = setTimeout(load, FRESH_MS);
	}

	$effect(() => {
		void root, path, version, basePath;
		load();
	});

	const join = (name: string) => (path ? `${path}/${name}` : name);
	const raw = (name: string, download = false) =>
		`/api/files/raw?root=${root}&path=${encodeURIComponent(fullPath(join(name)))}${download ? '&download' : ''}`;
	/** web apps that open this file, its usual app first */
	const openers = (name: string) => {
		if (!writable(root)) return [];
		const byId = new Map(apps.filter((a) => webReady.has(a.id)).map((a) => [a.id, a]));
		return appsFor(name)
			.map((a) => byId.get(a.id))
			.filter((a): a is AppStatus => !!a);
	};

	// image viewer over the images in this folder
	let viewing: number | null = $state(null);
	let imageEntries = $derived(entries.filter((e) => !e.dir && isImage(e.name)));
	let viewerImages: ViewerImage[] = $derived(
		imageEntries.map((e) => {
			const app = openers(e.name)[0];
			return {
				src: raw(e.name),
				name: e.name,
				size: e.size,
				download: raw(e.name, true),
				openHref: app ? `/apps/${app.id}?root=${root}&file=${encodeURIComponent(fullPath(join(e.name)))}` : undefined,
				openLabel: app ? `Open in ${app.name}` : undefined,
				openIcon: app?.icon
			};
		})
	);
	function openFile(ev: MouseEvent, e: Entry) {
		if (!isImage(e.name) || ev.ctrlKey || ev.metaKey || ev.shiftKey) return; // normal link otherwise
		ev.preventDefault();
		viewing = imageEntries.indexOf(e);
	}

	/** Queue files for upload into the current folder; the upload runs in the background. */
	function upload(items: { file: File; rel: string }[]) {
		if (!items.length || !writable(root)) return;
		uploads.add(items, root as 'me' | 'shared', fullPath(), hub.state.activeProjectId ?? '');
		menuOpen = false;
	}
	// refresh this folder as files land
	$effect(() => {
		uploads.onUploaded = () => load();
		return () => (uploads.onUploaded = null);
	});

	async function onDrop(e: DragEvent) {
		e.preventDefault();
		dragging = false;
		if (writable(root) && e.dataTransfer) upload(await fromDataTransfer(e.dataTransfer));
	}

	function closeMenu(e: Event) {
		if (!menuOpen) return;
		if (e instanceof KeyboardEvent ? e.key === 'Escape' : !menuWrap?.contains(e.target as Node)) menuOpen = false;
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
	{#if !locked}
		<div class="panel-strip" role="tablist" aria-label="Location">
			{#each TABS.filter((t) => !t.admin || admin) as t (t.id)}
				<button class="panel-tab" role="tab" aria-selected={root === t.id} onclick={() => ((root = t.id), (path = ''))}>{t.label}</button>
			{/each}
		</div>
	{/if}
	<div class="bar">
		<nav class="crumbs" aria-label="Path">
			<button class="crumb" onclick={() => (path = '')}>{base || '/' + root}</button>
			{#each crumbs as c, i}
				<span aria-hidden="true">/</span>
				<button class="crumb" aria-current={i === crumbs.length - 1 ? 'location' : undefined} onclick={() => (path = crumbs.slice(0, i + 1).join('/'))}>{c}</button>
			{/each}
		</nav>
		{#if writable(root)}
			<input bind:this={picker} type="file" multiple hidden onchange={(e) => { if (e.currentTarget.files) upload(fromFileList(e.currentTarget.files)); e.currentTarget.value = ''; }} />
			<input bind:this={folderPicker} type="file" webkitdirectory multiple hidden onchange={(e) => { if (e.currentTarget.files) upload(fromFileList(e.currentTarget.files)); e.currentTarget.value = ''; }} />
			<div class="upmenu" bind:this={menuWrap}>
				<button class="btn sm" aria-haspopup="menu" aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)}>
					<Icon name="upload" size={14} />Upload<Icon name="down" size={12} />
				</button>
				{#if menuOpen}
					<div class="menu" role="menu">
						<button role="menuitem" onclick={() => picker?.click()}><Icon name="file" size={14} />Files…</button>
						<button role="menuitem" onclick={() => folderPicker?.click()}><Icon name="folder" size={14} />Folder…</button>
						<p>or drop files and folders here</p>
					</div>
				{/if}
			</div>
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
						<a class="nm" href={raw(e.name)} target="_blank" rel="noopener" onclick={(ev) => openFile(ev, e)}>{e.name}</a>
						{#if loadedAt - e.mtime < FRESH_MS || e.name.includes('.part-')}
							<span class="fresh" title="Being written right now"><span class="spinner" aria-hidden="true"></span>writing…</span>
						{/if}
					</span>
					<span class="c-size muted" role="cell">{size(e.size)}</span>
					<span class="c-date muted" role="cell">{when(e.mtime)}</span>
					<span class="c-act" role="cell">
						{#if isImage(e.name)}
							<button class="btn sm ghost" onclick={() => (viewing = imageEntries.indexOf(e))}>View</button>
						{/if}
						{#each op.slice(0, 1) as a}
							<a class="btn sm" href="/apps/{a.id}?root={root}&file={encodeURIComponent(fullPath(join(e.name)))}" title="Open in {a.name}">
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
						? 'Nothing here yet. Only you (and admins) can see this project’s folder. Agents save their work here; drop files to upload.'
						: root === 'shared'
							? 'Nothing shared yet. Everyone on the hub can see and change files here. Drop files or folders to upload.'
							: root === 'scratchpad'
								? 'Temporary files of this project’s agents appear here.'
								: 'No user folders yet.'}
				</p>
			</div>
		{/each}
	</div>
</div>

<ImageViewer images={viewerImages} bind:index={viewing} />
<svelte:window onpointerdown={closeMenu} onkeydown={closeMenu} />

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
	.upmenu {
		position: relative;
	}
	.menu {
		position: absolute;
		right: 0;
		top: calc(100% + 4px);
		z-index: 20;
		min-width: 190px;
		padding: 4px;
		background: var(--raised);
		border: 1px solid #555;
		border-radius: var(--radius);
		box-shadow: 0 10px 28px #000b;
		animation: pop var(--dur-fast) var(--ease-out);
		transform-origin: top right;
	}
	@keyframes pop {
		from {
			opacity: 0;
			transform: scale(0.97);
		}
	}
	.menu button {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
		padding: 7px 10px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--fg);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.menu button:hover,
	.menu button:focus-visible {
		background: var(--select);
		outline: none;
	}
	.menu p {
		margin: 4px 10px 2px;
		font-size: 11px;
		color: var(--fg-muted);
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
		grid-template-columns: minmax(0, 1fr) 80px 130px 290px;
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
