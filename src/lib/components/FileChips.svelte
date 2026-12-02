<script lang="ts" module>
	import type { FileRef } from '#lib/types.ts';

	export const rawUrl = (f: Pick<FileRef, 'root' | 'path'>, download = false) =>
		`/api/files/raw?root=${f.root}&path=${encodeURIComponent(f.path)}${download ? '&download' : ''}`;

	export function fmtSize(n: number) {
		if (n < 1024) return `${n} B`;
		const u = ['KB', 'MB', 'GB'];
		let i = -1;
		do {
			n /= 1024;
			i++;
		} while (n >= 1024 && i < u.length - 1);
		return `${n.toFixed(n < 10 ? 1 : 0)} ${u[i]}`;
	}

	const IMG = /\.(png|jpe?g|gif|webp|svg)$/i;
	const VIDEO = /\.(mp4|webm|mov|m4v)$/i;
	const AUDIO = /\.(mp3|wav|m4a|ogg|aac)$/i;
	export const kindOf = (name: string) => (IMG.test(name) ? 'image' : VIDEO.test(name) ? 'video' : AUDIO.test(name) ? 'audio' : 'file');
</script>

<script lang="ts">
	import Icon from './Icon.svelte';
	import ImageViewer, { type ViewerImage } from './ImageViewer.svelte';
	import { appsFor, isImage, type AppStatus } from '#lib/artcraft.ts';

	let { files, apps = [], compact = false }: { files: FileRef[]; apps?: AppStatus[]; compact?: boolean } = $props();
	let preview: FileRef | null = $state(null);
	let viewing: number | null = $state(null);
	let images = $derived(files.filter((f) => isImage(f.name)));
	let viewerImages: ViewerImage[] = $derived(
		images.map((f) => {
			const app = openers(f)[0];
			return {
				src: rawUrl(f),
				name: f.name,
				size: f.size,
				download: rawUrl(f, true),
				openHref: app ? `/apps/${app.id}?root=${f.root}&file=${encodeURIComponent(f.path)}` : undefined,
				openLabel: app ? `Open in ${app.name}` : undefined,
				openIcon: app?.icon
			};
		})
	);
	const view = (f: FileRef) => (viewing = images.indexOf(f));

	const openers = (f: FileRef) => {
		const can = new Set(appsFor(f.name).map((a) => a.id));
		return apps.filter((a) => a.webInstalled && can.has(a.id));
	};
	const where = (f: FileRef) => (f.root === 'shared' ? '/shared' : '~') + '/' + f.path.split('/').slice(0, -1).join('/');
</script>

{#if files.length}
	<ul class="chips" class:compact aria-label="Files">
		{#each files as f (f.root + f.path)}
			{@const k = kindOf(f.name)}
			{@const op = openers(f)}
			<li class="chip">
				{#if k === 'image'}
					<button class="thumb" onclick={() => view(f)} aria-label="View {f.name}">
						<img src={rawUrl(f)} alt="" loading="lazy" />
					</button>
				{:else}
					<span class="ico"><Icon name="file" size={16} /></span>
				{/if}
				<span class="meta">
					<a class="name" href={rawUrl(f)} target="_blank" rel="noopener" title="{where(f)}{f.name}">{f.name}</a>
					<span class="sub">{fmtSize(f.size)} · {f.root === 'shared' ? 'Shared' : 'My files'}</span>
				</span>
				<span class="acts">
					{#if k === 'video' || k === 'audio'}
						<button class="btn sm ghost" onclick={() => (preview = preview === f ? null : f)}>Play</button>
					{:else if k === 'image'}
						<button class="btn sm ghost" onclick={() => view(f)}>View</button>
					{:else}
						<a class="btn sm ghost" href={rawUrl(f)} target="_blank" rel="noopener">View</a>
					{/if}
					{#each op.slice(0, 1) as a}
						<a class="btn sm ghost" href="/apps/{a.id}?root={f.root}&file={encodeURIComponent(f.path)}" title="Open in {a.name}">
							{#if a.icon}<img src={a.icon} alt="" width="14" height="14" />{/if}{a.name}
						</a>
					{/each}
					<a class="btn sm ghost icon-only" href={rawUrl(f, true)} aria-label="Download {f.name}" title="Download"><Icon name="download" size={14} /></a>
				</span>
			</li>
		{/each}
	</ul>
	<ImageViewer images={viewerImages} bind:index={viewing} />
	{#if preview}
		{@const k = kindOf(preview.name)}
		<div class="preview">
			{#if k === 'image'}<img src={rawUrl(preview)} alt={preview.name} />
			{:else if k === 'video'}<!-- svelte-ignore a11y_media_has_caption --><video src={rawUrl(preview)} controls autoplay></video>
			{:else if k === 'audio'}<audio src={rawUrl(preview)} controls autoplay></audio>{/if}
			<button class="btn sm ghost icon-only close" aria-label="Close preview" onclick={() => (preview = null)}><Icon name="x" size={14} /></button>
		</div>
	{/if}
{/if}

<style>
	.chips {
		list-style: none;
		margin: 8px 0 2px;
		padding: 0;
		display: grid;
		gap: 4px;
		white-space: normal;
	}
	.chip {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 4px 6px;
		background: color-mix(in srgb, var(--bg) 70%, transparent);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
		min-width: 0;
	}
	.thumb {
		flex: none;
		width: 36px;
		height: 36px;
		padding: 0;
		border: 0;
		border-radius: 3px;
		overflow: hidden;
		background: var(--input);
		cursor: zoom-in;
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.ico {
		flex: none;
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: 3px;
		background: var(--input);
		color: var(--accent-soft);
	}
	.meta {
		display: grid;
		min-width: 0;
		flex: 1;
	}
	.name {
		color: var(--fg);
		font-weight: 500;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-decoration: none;
	}
	.name:hover {
		text-decoration: underline;
	}
	.sub {
		font-size: 11px;
		color: var(--fg-muted);
	}
	.acts {
		display: flex;
		align-items: center;
		gap: 2px;
		flex: none;
	}
	.acts img {
		border-radius: 3px;
	}
	.compact .chip {
		padding: 2px 6px;
	}
	.compact .thumb,
	.compact .ico {
		width: 26px;
		height: 26px;
	}
	.preview {
		position: relative;
		margin-top: 6px;
		border-radius: var(--radius);
		overflow: hidden;
		background: #000;
	}
	.preview img,
	.preview video {
		display: block;
		max-width: 100%;
		max-height: 420px;
		margin: 0 auto;
	}
	.preview audio {
		width: 100%;
	}
	.close {
		position: absolute;
		top: 4px;
		right: 4px;
		background: #000a;
	}
</style>
