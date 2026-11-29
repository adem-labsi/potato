<script lang="ts" module>
	export interface SelectOption {
		value: string;
		label: string;
		hint?: string;
	}
</script>

<script lang="ts">
	import { tick } from 'svelte';

	let {
		options,
		value = $bindable(''),
		placeholder = 'Select…',
		loading = false,
		disabled = false,
		searchable,
		onchange
	}: {
		options: SelectOption[];
		value?: string;
		placeholder?: string;
		loading?: boolean;
		disabled?: boolean;
		searchable?: boolean;
		onchange?: (value: string) => void;
	} = $props();

	let open = $state(false);
	let query = $state('');
	let hi = $state(0);
	let root: HTMLDivElement;
	let list: HTMLUListElement | undefined = $state();
	let search: HTMLInputElement | undefined = $state();
	const uid = Math.random().toString(36).slice(2, 8);

	let canSearch = $derived(searchable ?? options.length > 6);
	let selected = $derived(options.find((o) => o.value === value));
	let filtered = $derived(
		query
			? options.filter((o) => `${o.label} ${o.value} ${o.hint ?? ''}`.toLowerCase().includes(query.toLowerCase()))
			: options
	);

	async function show() {
		if (disabled) return;
		open = true;
		query = '';
		hi = Math.max(0, options.findIndex((o) => o.value === value));
		await tick();
		search?.focus();
		scrollHi();
	}

	function hide(refocus = true) {
		open = false;
		if (refocus) root?.querySelector<HTMLButtonElement>('.trigger')?.focus();
	}

	function pick(o: SelectOption) {
		const changed = o.value !== value;
		value = o.value;
		hide();
		if (changed) onchange?.(o.value);
	}

	async function scrollHi() {
		await tick();
		list?.querySelector(`[data-i="${hi}"]`)?.scrollIntoView({ block: 'nearest' });
	}

	function onKey(e: KeyboardEvent) {
		if (!open) {
			if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
				e.preventDefault();
				show();
			}
			return;
		}
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			hi = Math.min(filtered.length - 1, hi + 1);
			scrollHi();
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			hi = Math.max(0, hi - 1);
			scrollHi();
		} else if (e.key === 'Enter') {
			e.preventDefault();
			if (filtered[hi]) pick(filtered[hi]);
		} else if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			hide();
		} else if (e.key === 'Tab') {
			hide(false);
		}
	}
</script>

<svelte:window onpointerdown={(e) => open && !root.contains(e.target as Node) && hide(false)} />

<div class="select" class:open bind:this={root} onkeydown={onKey} role="presentation">
	<button
		type="button"
		class="trigger"
		{disabled}
		aria-haspopup="listbox"
		aria-expanded={open}
		aria-controls="sel-{uid}"
		onclick={() => (open ? hide() : show())}
	>
		<span class="value" class:placeholder={!selected && !value}>
			{#if loading}Loading…{:else if selected}{selected.label}{:else}{value || placeholder}{/if}
		</span>
		{#if selected?.hint && !loading}<span class="hint">{selected.hint}</span>{/if}
		<svg class="chev" viewBox="0 0 20 20" width="14" height="14" aria-hidden="true">
			<path d="M5 7.5l5 5 5-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
		</svg>
	</button>

	{#if open}
		<div class="pop">
			{#if canSearch}
				<input
					class="search"
					bind:this={search}
					bind:value={query}
					oninput={() => (hi = 0)}
					placeholder="Filter…"
					aria-label="Filter options"
				/>
			{/if}
			<ul id="sel-{uid}" role="listbox" bind:this={list} tabindex="-1">
				{#each filtered as o, i (o.value)}
					<li
						role="option"
						data-i={i}
						aria-selected={o.value === value}
						class:hi={i === hi}
						class:sel={o.value === value}
						onpointerenter={() => (hi = i)}
						onclick={() => pick(o)}
						onkeydown={() => {}}
					>
						<span class="check">{o.value === value ? '✓' : ''}</span>
						<span class="label">{o.label}</span>
						{#if o.hint}<span class="hint">{o.hint}</span>{/if}
					</li>
				{:else}
					<li class="none">{loading ? 'Loading…' : 'No matches'}</li>
				{/each}
			</ul>
		</div>
	{/if}
</div>

<style>
	.select { position: relative; width: 100%; }
	.trigger {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 8px;
		background: var(--bg);
		color: var(--fg);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-sm);
		padding: 8px 10px;
		font: inherit;
		font-weight: 500;
		text-align: left;
		cursor: pointer;
	}
	.trigger:hover:not(:disabled), .open .trigger { border-color: var(--accent); }
	.trigger:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
	.value { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.placeholder { color: var(--fg-muted); }
	.hint { color: var(--fg-muted); font-size: 12px; white-space: nowrap; }
	.chev { flex: none; color: var(--fg-muted); transition: transform var(--dur-fast) var(--ease-out); }
	.open .chev { transform: rotate(180deg); }
	.pop {
		position: absolute;
		animation: pop var(--dur-fast) var(--ease-out);
		transform-origin: top center;
		z-index: 20;
		top: calc(100% + 4px);
		left: 0;
		right: 0;
		background: var(--bg);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
		box-shadow: 0 12px 32px #0008;
		overflow: hidden;
	}
	.search {
		width: 100%;
		border: 0;
		border-bottom: 1px solid var(--line-strong);
		border-radius: 0;
		background: transparent;
		color: var(--fg);
		padding: 8px 10px;
		font: inherit;
		outline: none;
	}
	ul { list-style: none; margin: 0; padding: 4px; max-height: 260px; overflow-y: auto; }
	li {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 7px 8px;
		border-radius: 5px;
		cursor: pointer;
	}
	li.hi { background: var(--muted); }
	li.sel .label { color: var(--accent); font-weight: 600; }
	.check { width: 12px; color: var(--accent); flex: none; }
	.label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	li.none { color: var(--fg-muted); cursor: default; }
	@keyframes pop {
		from {
			opacity: 0;
			transform: scale(0.97) translateY(-4px);
		}
	}
	.pop { background: var(--card); }
</style>
