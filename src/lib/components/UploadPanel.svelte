<script lang="ts">
	import { fly } from 'svelte/transition';
	import Icon from './Icon.svelte';
	import { fmtSize } from './FileChips.svelte';
	import { useUploads } from '#lib/uploads.svelte.ts';

	const q = useUploads();
	let open = $state(false);
	let t = $derived(q.totals);
	let busy = $derived(q.pending.length > 0);

	// keep the panel out of the way once everything finished cleanly
	$effect(() => {
		if (busy || t.failed || !t.count) return;
		const id = setTimeout(() => q.clearFinished(), 8000);
		return () => clearTimeout(id);
	});
</script>

{#if t.count}
	<section class="up" aria-label="Uploads" transition:fly={{ y: 8, duration: 160 }}>
		<header>
			<button class="head" aria-expanded={open} onclick={() => (open = !open)}>
				{#if busy}<span class="spinner" aria-hidden="true"></span>{:else if t.failed}<Icon name="alert" size={14} />{:else}<Icon name="check" size={14} />{/if}
				<span class="title">
					{busy ? `Uploading ${t.done + 1} of ${t.count}` : t.failed ? `${t.failed} upload${t.failed === 1 ? '' : 's'} failed` : `Uploaded ${t.done} file${t.done === 1 ? '' : 's'}`}
				</span>
				<span class="pct">{t.percent}%</span>
				<span class="chev" class:up={open}><Icon name="up" size={14} /></span>
			</button>
			{#if busy}
				<button class="btn ghost icon-only sm" aria-label="Cancel all uploads" title="Cancel all" onclick={() => q.cancelAll()}><Icon name="x" size={14} /></button>
			{:else}
				<button class="btn ghost icon-only sm" aria-label="Close" onclick={() => q.clearFinished()}><Icon name="x" size={14} /></button>
			{/if}
		</header>
		<div class="bar" aria-hidden="true"><i style="width:{t.percent}%" class:err={!busy && t.failed}></i></div>
		<p class="sub">{fmtSize(t.loaded)} of {fmtSize(t.size)}{busy ? ' · you can keep working' : ''}</p>
		{#if open}
			<ul>
				{#each q.items as it (it.id)}
					<li class={it.status}>
						<span class="nm" title="{it.root === 'shared' ? '/shared' : 'My files'}/{it.path}">{it.name}</span>
						{#if it.status === 'uploading'}
							<span class="mini"><i style="width:{it.size ? (it.loaded / it.size) * 100 : 0}%"></i></span>
						{:else}
							<span class="st">{it.status === 'error' ? (it.error ?? 'failed') : it.status === 'done' ? fmtSize(it.size) : it.status}</span>
						{/if}
						{#if it.status === 'uploading' || it.status === 'queued'}
							<button class="btn ghost icon-only sm" aria-label="Cancel {it.name}" onclick={() => q.cancel(it.id)}><Icon name="x" size={12} /></button>
						{:else if it.status === 'error' || it.status === 'canceled'}
							<button class="btn ghost icon-only sm" aria-label="Retry {it.name}" onclick={() => q.retry(it.id)}><Icon name="refresh" size={12} /></button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</section>
{/if}

<style>
	.up {
		position: fixed;
		right: var(--space-4);
		bottom: 36px;
		z-index: 40;
		width: min(360px, calc(100vw - 24px));
		background: var(--raised);
		border: 1px solid #555;
		border-radius: var(--radius-lg);
		box-shadow: 0 14px 36px #000b;
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: center;
		gap: 2px;
		padding: 4px 4px 0 0;
	}
	.head {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 6px 4px 12px;
		background: none;
		border: 0;
		color: var(--fg);
		font: 600 var(--text-sm) var(--font-body);
		text-align: left;
		cursor: pointer;
	}
	.title {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.pct {
		font-variant-numeric: tabular-nums;
		color: var(--fg-2);
	}
	.chev {
		display: grid;
		transform: rotate(180deg);
		transition: transform var(--dur-fast) var(--ease-out);
	}
	.chev.up {
		transform: none;
	}
	.bar,
	.mini {
		height: 4px;
		background: var(--input);
		border-radius: 2px;
		overflow: hidden;
	}
	.bar {
		margin: 4px 12px 0;
	}
	.bar i,
	.mini i {
		display: block;
		height: 100%;
		background: var(--accent);
		transition: width 200ms linear;
	}
	.bar i.err {
		background: var(--danger);
	}
	.sub {
		margin: 4px 12px 10px;
		font-size: var(--text-xs);
		color: var(--fg-muted);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 4px;
		max-height: 260px;
		overflow-y: auto;
		border-top: 1px solid #4a4a4a;
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 90px 24px;
		align-items: center;
		gap: 8px;
		padding: 3px 4px 3px 8px;
		font-size: var(--text-xs);
	}
	.nm {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.st {
		color: var(--fg-muted);
		text-align: right;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	li.error .st {
		color: #ffb1ab;
	}
	li.done .st {
		color: #9ff0c9;
	}
	li.canceled .nm {
		text-decoration: line-through;
		color: var(--fg-muted);
	}
</style>
