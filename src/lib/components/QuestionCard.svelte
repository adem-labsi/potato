<script lang="ts">
	import Icon from './Icon.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import type { ChatMessage } from '#lib/types.ts';

	/** `open`: the questions can still be answered (the agent is done and nothing was sent since) */
	let { msg, agentId, open }: { msg: ChatMessage; agentId: string; open: boolean } = $props();
	const hub = useHub();
	let questions = $derived(msg.questions ?? []);
	let picked: Record<number, string[]> = $state({});
	let typed: Record<number, string> = $state({});
	let sending = $state(false);

	const answerOf = (i: number) => [...(picked[i] ?? []), (typed[i] ?? '').trim()].filter(Boolean).join(', ');
	let ready = $derived(questions.every((_, i) => answerOf(i)));

	function pick(i: number, label: string, multi?: boolean) {
		const now = picked[i] ?? [];
		const on = now.includes(label);
		if (multi) picked[i] = on ? now.filter((x) => x !== label) : [...now, label];
		else {
			picked[i] = on ? [] : [label];
			typed[i] = '';
		}
	}
	async function submit(e: Event) {
		e.preventDefault();
		if (!ready || sending || !open) return;
		sending = true;
		await hub.act({ action: 'answer', id: agentId, messageId: msg.id, answers: questions.map((_, i) => answerOf(i)) });
		sending = false;
	}
</script>

<form class="ask" class:open onsubmit={submit}>
	{#each questions as q, i}
		<fieldset disabled={!open || sending}>
			<legend>{#if q.header}<span class="head">{q.header}</span>{/if}{q.question}</legend>
			{#if q.options.length}
				<div class="opts">
					{#each q.options as o}
						{@const on = !!picked[i]?.includes(o.label)}
						<button type="button" class="opt" class:on aria-pressed={on} onclick={() => pick(i, o.label, q.multi)}>
							<span class="mark" class:multi={q.multi}>{#if on}<Icon name="check" size={11} />{/if}</span>
							<span><b>{o.label}</b>{#if o.description}<small>{o.description}</small>{/if}</span>
						</button>
					{/each}
				</div>
			{/if}
			{#if open}
				<input
					class="input"
					type="text"
					aria-label="Your own answer to: {q.question}"
					placeholder={q.options.length ? 'Or type your own answer…' : 'Type your answer…'}
					bind:value={typed[i]}
					oninput={() => !q.multi && typed[i]?.trim() && (picked[i] = [])}
				/>
			{/if}
		</fieldset>
	{/each}
	{#if open}
		<button type="submit" class="btn primary sm" disabled={!ready || sending}><Icon name="send" size={13} />Send answer{questions.length > 1 ? 's' : ''}</button>
	{:else}
		<p class="state">{msg.answered ? 'Answered' : msg.pending ? 'You can answer as soon as the agent finishes this turn…' : 'Not answered here'}</p>
	{/if}
</form>

<style>
	.ask {
		display: grid;
		gap: var(--space-3);
		margin-top: 8px;
		padding: var(--space-3);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
		background: var(--surface);
		white-space: normal;
	}
	.ask.open {
		border-color: var(--select);
	}
	fieldset {
		display: grid;
		gap: 6px;
		min-width: 0;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		padding: 0;
		margin-bottom: 6px;
		font-weight: 600;
		white-space: pre-wrap;
	}
	.head {
		margin-right: 6px;
		padding: 1px 6px;
		border-radius: 999px;
		background: var(--muted);
		color: var(--fg-2);
		font-size: 11px;
		font-weight: 500;
	}
	.opts {
		display: grid;
		gap: 4px;
	}
	.opt {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		padding: 6px 10px;
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-sm);
		background: var(--card);
		color: var(--fg);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.opt:hover:enabled {
		background: var(--muted);
	}
	.opt:disabled {
		cursor: default;
		opacity: 0.7;
	}
	.opt.on {
		border-color: var(--select);
		background: color-mix(in srgb, var(--select) 18%, var(--card));
	}
	.opt b {
		font-weight: 500;
	}
	.opt small {
		display: block;
		color: var(--fg-muted);
		font-size: var(--text-xs);
	}
	.mark {
		display: grid;
		place-items: center;
		flex: none;
		width: 15px;
		height: 15px;
		margin-top: 2px;
		border: 1px solid var(--fg-muted);
		border-radius: 50%;
	}
	.mark.multi {
		border-radius: 3px;
	}
	.on .mark {
		border-color: var(--select);
		background: var(--select);
		color: #fff;
	}
	.ask > .btn {
		justify-self: start;
	}
	.state {
		margin: 0;
		color: var(--fg-muted);
		font-size: var(--text-xs);
	}
</style>
