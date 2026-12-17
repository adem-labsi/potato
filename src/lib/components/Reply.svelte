<script lang="ts">
	// An agent's reply in the order it happened: thoughts, commands and tools between the paragraphs.
	import Markdown from './Markdown.svelte';
	import RunSteps from './RunSteps.svelte';
	import type { ChatMessage, Step } from '#lib/types.ts';

	let { msg }: { msg: ChatMessage } = $props();

	type Part = { steps: Step[] } | { text: string };
	let parts = $derived.by(() => {
		const out: Part[] = [];
		const text = msg.text;
		let pos = 0;
		const say = (to: number) => {
			const t = text.slice(pos, to).trim();
			pos = to;
			if (t) out.push({ text: t });
		};
		for (const s of msg.steps ?? []) {
			const at = Math.min(s.offset ?? 0, text.length);
			if (at > pos) say(at);
			const last = out.at(-1);
			if (last && 'steps' in last) last.steps.push(s);
			else out.push({ steps: [s] });
		}
		say(text.length);
		return out;
	});
	let lastPart = $derived(parts.at(-1));
</script>

<div class="reply">
{#each parts as p, i (i)}
	{#if 'steps' in p}
		<RunSteps steps={p.steps} live={!!msg.pending && i === parts.length - 1} />
	{:else}
		<Markdown text={p.text} />
	{/if}
{/each}
{#if msg.pending && !(lastPart && 'text' in lastPart)}
	<span class="thinking" aria-label="Thinking"><i></i><i></i><i></i></span>
{/if}
</div>

<style>
	.reply {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 8px;
	}
	.thinking {
		display: inline-flex;
		gap: 4px;
		padding: 4px 0;
	}
	.thinking i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--fg-muted);
		animation: pulse 1s ease-in-out infinite;
	}
	.thinking i:nth-child(2) {
		animation-delay: 0.15s;
	}
	.thinking i:nth-child(3) {
		animation-delay: 0.3s;
	}
</style>
