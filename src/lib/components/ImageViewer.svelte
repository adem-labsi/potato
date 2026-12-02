<script lang="ts" module>
	export interface ViewerImage {
		/** URL the image loads from */
		src: string;
		name: string;
		size?: number;
		/** download URL */
		download?: string;
		/** where "Open in …" goes, e.g. /apps/photocraft?root=me&file=… */
		openHref?: string;
		openLabel?: string;
		openIcon?: string | null;
	}
</script>

<script lang="ts">
	import Icon from './Icon.svelte';

	let { images, index = $bindable(null) }: { images: ViewerImage[]; index: number | null } = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let stage: HTMLDivElement | undefined = $state();
	let zoom = $state(1); // 1 = fit to the stage
	let x = $state(0);
	let y = $state(0);
	let natural = $state({ w: 0, h: 0 });
	let fit = $state(1); // scale that fits the image in the stage
	let loading = $state(true);
	let failed = $state(false);
	let drag: { x: number; y: number; ox: number; oy: number } | null = null;

	let cur = $derived(index !== null ? images[index] : null);
	let percent = $derived(Math.round(fit * zoom * 100));

	$effect(() => {
		if (!dialog) return;
		if (index !== null && !dialog.open) dialog.showModal();
		else if (index === null && dialog.open) dialog.close();
	});
	// reset the view for every new image
	$effect(() => {
		void cur?.src;
		zoom = 1;
		x = y = 0;
		loading = true;
		failed = false;
	});

	function measure(img: HTMLImageElement) {
		natural = { w: img.naturalWidth, h: img.naturalHeight };
		const r = stage?.getBoundingClientRect();
		fit = r && natural.w ? Math.min(1, (r.width - 32) / natural.w, (r.height - 32) / natural.h) : 1;
		loading = false;
	}
	const step = (d: number) => {
		if (index === null || images.length < 2) return;
		index = (index + d + images.length) % images.length;
	};
	const setZoom = (z: number) => {
		zoom = Math.min(20 / fit, Math.max(0.1, z));
		if (zoom <= 1) x = y = 0;
	};
	const actual = () => setZoom(1 / fit); // 100 %

	function onKey(e: KeyboardEvent) {
		if (index === null) return;
		if (e.key === 'ArrowRight') step(1);
		else if (e.key === 'ArrowLeft') step(-1);
		else if (e.key === '+' || e.key === '=') setZoom(zoom * 1.25);
		else if (e.key === '-') setZoom(zoom / 1.25);
		else if (e.key === '0') setZoom(1);
		else if (e.key === '1') actual();
		else return;
		e.preventDefault();
	}
	function onWheel(e: WheelEvent) {
		e.preventDefault();
		setZoom(zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15));
	}
	function down(e: PointerEvent) {
		if (zoom <= 1) return;
		drag = { x: e.clientX, y: e.clientY, ox: x, oy: y };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function move(e: PointerEvent) {
		if (!drag) return;
		x = drag.ox + e.clientX - drag.x;
		y = drag.oy + e.clientY - drag.y;
	}
	const size = (n?: number) => (n === undefined ? '' : n < 1048576 ? `${(n / 1024).toFixed(0)} KB` : `${(n / 1048576).toFixed(1)} MB`);
</script>

<svelte:window onkeydown={onKey} />

<dialog bind:this={dialog} class="viewer" aria-label="Image viewer" onclose={() => (index = null)}>
	{#if cur}
		<header>
			<div class="title">
				<b>{cur.name}</b>
				<span class="meta">
					{natural.w ? `${natural.w} × ${natural.h}` : ''}{cur.size !== undefined ? ` · ${size(cur.size)}` : ''}{images.length > 1 ? ` · ${(index ?? 0) + 1} of ${images.length}` : ''}
				</span>
			</div>
			<div class="tools">
				<button class="btn ghost icon-only sm" aria-label="Zoom out (-)" onclick={() => setZoom(zoom / 1.25)}>−</button>
				<button class="btn ghost sm pct" title="Fit (0) / 100 % (1)" onclick={() => (zoom === 1 ? actual() : setZoom(1))}>{percent}%</button>
				<button class="btn ghost icon-only sm" aria-label="Zoom in (+)" onclick={() => setZoom(zoom * 1.25)}><Icon name="plus" size={14} /></button>
				<span class="sep"></span>
				{#if cur.openHref}
					<a class="btn sm" href={cur.openHref}>{#if cur.openIcon}<img src={cur.openIcon} alt="" width="14" height="14" />{/if}{cur.openLabel ?? 'Open'}</a>
				{/if}
				<a class="btn ghost sm" href={cur.src} target="_blank" rel="noopener"><Icon name="external" size={14} />New tab</a>
				{#if cur.download}<a class="btn ghost icon-only sm" href={cur.download} aria-label="Download {cur.name}"><Icon name="download" size={14} /></a>{/if}
				<button class="btn ghost icon-only" aria-label="Close" onclick={() => dialog?.close()}><Icon name="x" /></button>
			</div>
		</header>
		<div
			class="stage"
			class:grab={zoom > 1}
			bind:this={stage}
			role="presentation"
			onwheel={onWheel}
			onpointerdown={down}
			onpointermove={move}
			onpointerup={() => (drag = null)}
			ondblclick={() => (zoom === 1 ? actual() : setZoom(1))}
		>
			{#if loading && !failed}<span class="spinner big" aria-hidden="true"></span>{/if}
			{#if failed}
				<p class="fail">This image can't be shown in the browser.{cur.openHref ? ' Try opening it in its app.' : ''}</p>
			{:else}
				<img
					src={cur.src}
					alt={cur.name}
					draggable="false"
					onload={(e) => measure(e.currentTarget as HTMLImageElement)}
					onerror={() => ((failed = true), (loading = false))}
					style="width:{natural.w * fit}px; transform: translate({x}px, {y}px) scale({zoom});"
				/>
			{/if}
			{#if images.length > 1}
				<button class="nav prev" aria-label="Previous image (←)" onclick={() => step(-1)}><Icon name="back" size={18} /></button>
				<button class="nav next" aria-label="Next image (→)" onclick={() => step(1)}><Icon name="right" size={18} /></button>
			{/if}
		</div>
	{/if}
</dialog>

<style>
	.viewer {
		width: 100vw;
		height: 100dvh;
		max-width: none;
		max-height: none;
		margin: 0;
		padding: 0;
		border: 0;
		background: rgb(14 14 14 / 0.97);
		color: var(--fg);
	}
	.viewer[open] {
		display: flex;
		flex-direction: column;
		animation: fade var(--dur-panel) var(--ease-out);
	}
	.viewer::backdrop {
		background: transparent;
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		padding: 6px var(--space-3);
		background: var(--surface);
		border-bottom: 1px solid var(--line);
	}
	.title {
		display: grid;
		min-width: 0;
	}
	.title b {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meta {
		font-size: var(--text-xs);
		color: var(--fg-muted);
		font-variant-numeric: tabular-nums;
	}
	.tools {
		display: flex;
		align-items: center;
		gap: 2px;
		flex: none;
	}
	.tools img {
		border-radius: 3px;
	}
	.pct {
		min-width: 54px;
		font-variant-numeric: tabular-nums;
	}
	.sep {
		width: 1px;
		height: 18px;
		background: var(--line-strong);
		margin: 0 6px;
	}
	.stage {
		position: relative;
		flex: 1;
		min-height: 0;
		display: grid;
		place-items: center;
		overflow: hidden;
		touch-action: none;
		background:
			conic-gradient(#1c1c1c 25%, #242424 0 50%, #1c1c1c 0 75%, #242424 0) 0 0 / 24px 24px;
	}
	.stage.grab {
		cursor: grab;
	}
	.stage.grab:active {
		cursor: grabbing;
	}
	.stage img {
		max-width: none;
		transform-origin: center;
		transition: transform 90ms var(--ease-out);
		user-select: none;
		box-shadow: 0 8px 40px #000a;
	}
	.spinner.big {
		position: absolute;
		width: 28px;
		height: 28px;
		border-width: 3px;
	}
	.fail {
		color: var(--fg-muted);
	}
	.nav {
		position: absolute;
		top: 50%;
		translate: 0 -50%;
		width: 44px;
		height: 44px;
		border-radius: 50%;
		border: 1px solid var(--line-strong);
		background: rgb(36 36 36 / 0.85);
		color: var(--fg);
		display: grid;
		place-items: center;
		cursor: pointer;
	}
	.nav:hover {
		background: var(--muted);
	}
	.prev {
		left: var(--space-3);
	}
	.next {
		right: var(--space-3);
	}
	@media (max-width: 720px) {
		header {
			flex-wrap: wrap;
		}
		.tools {
			flex-wrap: wrap;
		}
	}
</style>
