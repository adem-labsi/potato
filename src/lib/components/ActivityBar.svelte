<script lang="ts">
	import { elapsed, useHub } from '#lib/hub.svelte.ts';
	import type { Activity } from '#lib/types.ts';

	let { activity, steps = 0 }: { activity: Activity; steps?: number } = $props();
	const hub = useHub();
	let render = $derived(activity.kind === 'render');
</script>

<div class="activity" class:render role="status" aria-live="polite">
	<span class="spinner" aria-hidden="true"></span>
	<span class="label">{activity.label}</span>
	<span class="meta">
		{#if activity.phase === 'working'}{elapsed(hub.now - activity.stepStartedAt)} · {/if}{steps} step{steps === 1 ? '' : 's'} · {elapsed(hub.now - activity.startedAt)} total
	</span>
	<span class="bar" aria-hidden="true"></span>
</div>

<style>
	.activity {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 5px var(--space-3);
		background: color-mix(in srgb, var(--info) 10%, var(--surface));
		border-bottom: 1px solid var(--line);
		font-size: var(--text-xs);
		color: var(--fg);
		overflow: hidden;
	}
	.label {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 500;
	}
	.meta {
		color: var(--fg-muted);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.bar {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		height: 2px;
		background: linear-gradient(90deg, transparent 0 30%, var(--info) 30% 60%, transparent 60%) 0 0 / 200% 100%;
		animation: slide 1.4s linear infinite;
	}
	.render {
		background: color-mix(in srgb, var(--warn) 12%, var(--surface));
	}
	.render .bar {
		height: 3px;
		background-image: linear-gradient(90deg, transparent 0 30%, var(--warn) 30% 60%, transparent 60%);
	}
	@keyframes slide {
		from {
			background-position: 100% 0;
		}
		to {
			background-position: -100% 0;
		}
	}
</style>
