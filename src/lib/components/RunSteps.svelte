<script lang="ts">
	import Icon from './Icon.svelte';
	import { elapsed, useHub } from '#lib/hub.svelte.ts';
	import type { Step } from '#lib/types.ts';

	/** `live`: the run is at these steps right now */
	let { steps, live = false }: { steps: Step[]; live?: boolean } = $props();
	const hub = useHub();
	let thoughts = $derived(steps.filter((s) => s.kind === 'thought').length);
	let commands = $derived(steps.filter((s) => s.kind === 'command').length);
	let others = $derived(steps.length - thoughts - commands);
	let failed = $derived(steps.filter((s) => s.status === 'error').length);
	let renders = $derived(steps.filter((s) => s.kind === 'render').length);
	let total = $derived((live ? hub.now : Math.max(...steps.map((s) => s.endedAt ?? s.startedAt))) - Math.min(...steps.map((s) => s.startedAt)));
	const n = (k: number, word: string) => (k ? [`${k} ${word}${k === 1 ? '' : 's'}`] : []);
	let summary = $derived([...n(thoughts, 'thought'), ...n(commands, 'command'), ...n(others, 'step')].join(' · '));
	const isShell = (s: Step) => s.kind === 'command' || (s.kind === 'render' && !s.input?.startsWith('{'));
</script>

{#snippet line(s: Step)}
	<span class="st" aria-label={s.status}>
		{#if s.status === 'running'}<span class="spinner"></span>
		{:else if s.status === 'error'}<Icon name="x" size={12} />
		{:else if s.kind === 'thought'}<i class="bullet"></i>
		{:else}<Icon name="check" size={12} />{/if}
	</span>
	<span class="lbl">
		{s.label}
		{#if s.kind === 'thought'}<span class="peek">{s.input}</span>
		{:else if s.detail}<span class="det">{s.detail}</span>{/if}
	</span>
	{#if s.kind !== 'thought'}<span class="dur">{elapsed((s.endedAt ?? hub.now) - s.startedAt)}</span>{/if}
{/snippet}

{#if steps.length}
	<details class="steps" open={live}>
		<summary class="sum">
			<Icon name="right" size={12} />
			<span>{summary}</span>
			{#if renders}<span class="tag render">{renders} render{renders === 1 ? '' : 's'}</span>{/if}
			{#if failed}<span class="tag err">{failed} failed</span>{/if}
			<span class="dur">{elapsed(total)}</span>
		</summary>
		<ol>
			{#each steps as s (s.id)}
				<li class="{s.status} {s.kind}">
					{#if s.input || s.output}
						<details class="step">
							<summary class="row">{@render line(s)}</summary>
							{#if s.kind === 'thought'}<div class="thought-text">{s.input}</div>
							{:else}
								{#if s.input}<pre class:shell={isShell(s)}>{s.input}</pre>{/if}
								{#if s.output}<pre class="out">{s.output}</pre>{:else if s.status !== 'running'}<p class="none">No output</p>{/if}
							{/if}
						</details>
					{:else}<div class="row">{@render line(s)}</div>{/if}
				</li>
			{/each}
		</ol>
	</details>
{/if}

<style>
	.steps {
		margin: 0;
		font-size: var(--text-xs);
		color: var(--fg-2);
		white-space: normal;
	}
	.sum {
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
	.sum > :global(svg) {
		transition: transform var(--dur-fast) var(--ease-out);
	}
	.steps[open] > .sum > :global(svg) {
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
		max-height: 420px;
		overflow-y: auto;
	}
	li {
		min-width: 0;
	}
	.row {
		display: flex;
		align-items: flex-start;
		gap: 6px;
		padding: 2px 6px;
		border-radius: 3px;
		list-style: none;
	}
	summary.row {
		cursor: pointer;
	}
	summary.row:hover {
		background: var(--muted);
	}
	.bullet {
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: var(--relay);
	}
	.thought .lbl {
		color: var(--fg-muted);
		font-style: italic;
	}
	.peek {
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
		font-style: normal;
	}
	.step[open] .det,
	.step[open] .peek {
		display: none;
	}
	.thought-text {
		margin: 2px 6px 6px 26px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		color: var(--fg-2);
	}
	pre {
		margin: 2px 6px 4px 26px;
		padding: 6px 8px;
		max-height: 260px;
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--input);
		color: var(--fg);
		font: 11.5px/1.5 var(--font-mono);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	pre.shell::before {
		content: '$ ';
		color: var(--ok);
	}
	pre.out {
		color: var(--fg-2);
	}
	li.error pre.out {
		border-color: color-mix(in srgb, var(--danger) 50%, transparent);
	}
	.none {
		margin: 0 6px 4px 26px;
		color: var(--fg-muted);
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
