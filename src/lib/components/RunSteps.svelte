<script lang="ts">
	import Icon from './Icon.svelte';
	import { elapsed, useHub } from '#lib/hub.svelte.ts';
	import type { ChatMessage } from '#lib/types.ts';

	let { msg }: { msg: ChatMessage } = $props();
	const hub = useHub();
	let steps = $derived(msg.steps ?? []);
	let failed = $derived(steps.filter((s) => s.status === 'error').length);
	let renders = $derived(steps.filter((s) => s.kind === 'render').length);
	let total = $derived((msg.endedAt ?? hub.now) - msg.at);
</script>

{#if steps.length}
	<details class="steps" open={msg.pending}>
		<summary>
			<Icon name="right" size={12} />
			<span>{steps.length} step{steps.length === 1 ? '' : 's'}</span>
			{#if renders}<span class="tag render">{renders} render{renders === 1 ? '' : 's'}</span>{/if}
			{#if failed}<span class="tag err">{failed} failed</span>{/if}
			<span class="dur">{elapsed(total)}</span>
		</summary>
		<ol>
			{#each steps as s (s.id)}
				<li class={s.status} class:render={s.kind === 'render'}>
					<span class="st" aria-label={s.status}>
						{#if s.status === 'running'}<span class="spinner"></span>
						{:else if s.status === 'error'}<Icon name="x" size={12} />
						{:else}<Icon name="check" size={12} />{/if}
					</span>
					<span class="lbl">
						{s.label}
						{#if s.detail}<span class="det">{s.detail}</span>{/if}
					</span>
					<span class="dur">{elapsed((s.endedAt ?? hub.now) - s.startedAt)}</span>
				</li>
			{/each}
		</ol>
	</details>
{/if}

<style>
	.steps {
		margin: 0 0 6px;
		font-size: var(--text-xs);
		color: var(--fg-2);
		white-space: normal;
	}
	summary {
		display: flex;
		align-items: center;
		gap: 6px;
		cursor: pointer;
		list-style: none;
		color: var(--fg-muted);
		user-select: none;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary :global(svg) {
		transition: transform var(--dur-fast) var(--ease-out);
	}
	details[open] summary :global(svg) {
		transform: rotate(90deg);
	}
	.tag {
		padding: 0 6px;
		border-radius: 999px;
		border: 1px solid var(--line-strong);
		font-size: 11px;
	}
	.tag.render {
		border-color: color-mix(in srgb, var(--warn) 60%, transparent);
		color: #ffd18a;
	}
	.tag.err {
		border-color: color-mix(in srgb, var(--danger) 60%, transparent);
		color: #ffb1ab;
	}
	.dur {
		margin-left: auto;
		color: var(--fg-muted);
		font-variant-numeric: tabular-nums;
	}
	ol {
		list-style: none;
		margin: 6px 0 0;
		padding: 0 0 0 4px;
		border-left: 1px solid var(--line-strong);
		display: grid;
		gap: 2px;
		max-height: 220px;
		overflow-y: auto;
	}
	li {
		display: flex;
		align-items: flex-start;
		gap: 6px;
		padding: 2px 6px;
	}
	.st {
		display: grid;
		place-items: center;
		width: 14px;
		height: 16px;
		color: var(--ok);
	}
	li.error .st {
		color: var(--danger);
	}
	li.running .lbl {
		color: var(--fg);
	}
	li.render .lbl {
		color: #ffd18a;
	}
	.lbl {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.det {
		display: block;
		color: var(--fg-muted);
		font-family: var(--font-mono);
		font-size: 11px;
	}
</style>
