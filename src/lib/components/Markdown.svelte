<script lang="ts" module>
	import { Lexer, type Token, type Tokens } from 'marked';

	const ENTITIES: Record<string, string> = { '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'", '&nbsp;': ' ', '&amp;': '&' };
	const plain = (s: string) => s.replace(/&(lt|gt|quot|#39|nbsp|amp);/g, (m) => ENTITIES[m]);
	const lex = (s: string): Token[] => {
		try {
			return new Lexer({ gfm: true, breaks: true }).lex(s);
		} catch {
			return [{ type: 'text', raw: s, text: s } as Token];
		}
	};
</script>

<script lang="ts">
	// Agents' Markdown, rendered as Svelte elements: raw HTML in a reply is shown as text, never injected.
	import Icon from './Icon.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import { linkify, safeHref } from '#lib/links.ts';

	let { text }: { text: string } = $props();
	const hub = useHub();
	let me = $derived(hub.state.me.username);
	let tokens = $derived(lex(text));
	let copied = $state('');

	async function copy(code: string) {
		try {
			await navigator.clipboard.writeText(code);
		} catch {
			// the clipboard API needs HTTPS; hubs on a local network are often plain http
			const t = document.createElement('textarea');
			t.value = code;
			t.style.position = 'fixed';
			t.style.opacity = '0';
			document.body.append(t);
			t.select();
			document.execCommand('copy');
			t.remove();
		}
		copied = code;
		setTimeout(() => (copied = ''), 1500);
	}
</script>

{#snippet str(s: string)}{#each linkify(s, me) as seg}{#if seg.href}<a href={seg.href} target="_blank" rel="noopener">{seg.t}</a>{:else}{seg.t}{/if}{/each}{/snippet}

{#snippet inline(list: Token[] | undefined)}{#each list ?? [] as t}{#if t.type === 'strong'}<strong>{@render inline(t.tokens)}</strong>{:else if t.type === 'em'}<em>{@render inline(t.tokens)}</em>{:else if t.type === 'del'}<del>{@render inline(t.tokens)}</del>{:else if t.type === 'codespan'}<code>{@render str(t.text)}</code>{:else if t.type === 'br'}<br />{:else if t.type === 'link'}{@const href = safeHref(t.href, me)}{#if href}<a {href} target="_blank" rel="noopener noreferrer">{@render inline(t.tokens)}</a>{:else}{@render inline(t.tokens)}{/if}{:else if t.type === 'image'}{@const href = safeHref(t.href, me)}{#if href?.startsWith('/api/')}<a {href} target="_blank" rel="noopener"><img src={href} alt={t.text} loading="lazy" /></a>{:else if href}<a {href} target="_blank" rel="noopener noreferrer">{t.text || t.href}</a>{:else}{t.text}{/if}{:else if t.type === 'escape'}{t.text}{:else if t.type === 'checkbox'}<input type="checkbox" checked={t.checked} disabled />{' '}{:else if t.type === 'html'}{t.raw}{:else if 'tokens' in t && t.tokens}{@render inline(t.tokens)}{:else}{@render str(plain('text' in t ? t.text : t.raw))}{/if}{/each}{/snippet}

{#snippet blocks(list: Token[])}
	{#each list as t}
		{#if t.type === 'heading'}
			<svelte:element this={`h${Math.min(6, t.depth + 2)}`} class="h h{t.depth}">{@render inline(t.tokens)}</svelte:element>
		{:else if t.type === 'paragraph'}
			<p>{@render inline(t.tokens)}</p>
		{:else if t.type === 'code'}
			<div class="code">
				<div class="bar">
					<span>{t.lang?.split(/\s/)[0] || 'text'}</span>
					<button type="button" class="btn ghost sm" onclick={() => copy(t.text)}><Icon name={copied === t.text ? 'check' : 'copy'} size={12} />{copied === t.text ? 'Copied' : 'Copy'}</button>
				</div>
				<pre><code>{t.text}</code></pre>
			</div>
		{:else if t.type === 'list'}
			<svelte:element this={t.ordered ? 'ol' : 'ul'} start={t.ordered ? t.start || 1 : undefined}>
				{#each (t as Tokens.List).items as item}<li class:task={item.task}>{@render blocks(item.tokens)}</li>{/each}
			</svelte:element>
		{:else if t.type === 'blockquote'}
			<blockquote>{@render blocks(t.tokens ?? [])}</blockquote>
		{:else if t.type === 'table'}
			<div class="table">
				<table>
					<thead><tr>{#each (t as Tokens.Table).header as c}<th style:text-align={c.align}>{@render inline(c.tokens)}</th>{/each}</tr></thead>
					<tbody>{#each (t as Tokens.Table).rows as r}<tr>{#each r as c}<td style:text-align={c.align}>{@render inline(c.tokens)}</td>{/each}</tr>{/each}</tbody>
				</table>
			</div>
		{:else if t.type === 'hr'}<hr />
		{:else if t.type === 'html'}<p class="raw">{t.raw.trim()}</p>
		{:else if t.type !== 'space' && t.type !== 'def'}{@render inline([t])}{/if}
	{/each}
{/snippet}

<div class="md">{@render blocks(tokens)}</div>

<style>
	.md {
		white-space: normal;
		overflow-wrap: anywhere;
	}
	.md :global(> :first-child) {
		margin-top: 0;
	}
	.md :global(> :last-child) {
		margin-bottom: 0;
	}
	p,
	ul,
	ol,
	blockquote,
	.code,
	.table {
		margin: 0 0 8px;
	}
	.raw {
		white-space: pre-wrap;
	}
	ul,
	ol {
		padding-left: 20px;
	}
	li {
		margin: 2px 0;
	}
	li > :global(p:last-child),
	li > :global(ul),
	li > :global(ol) {
		margin-bottom: 0;
	}
	li.task {
		list-style: none;
		margin-left: -18px;
	}
	.h {
		margin: 14px 0 6px;
		font-size: var(--text-md);
		font-weight: 600;
		line-height: 1.35;
	}
	.h1,
	.h2 {
		font-size: var(--text-lg);
	}
	a {
		color: var(--accent-soft);
	}
	code {
		padding: 1px 4px;
		border-radius: 3px;
		background: var(--input);
		font: 12px var(--font-mono);
	}
	.code {
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-sm);
		background: var(--input);
		overflow: hidden;
	}
	.bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 2px 4px 2px 10px;
		border-bottom: 1px solid var(--line);
		color: var(--fg-muted);
		font-size: 11px;
	}
	pre {
		margin: 0;
		padding: 8px 10px;
		overflow-x: auto;
		overflow-wrap: normal;
		line-height: 1.5;
	}
	pre code {
		padding: 0;
		border: 0;
		background: none;
		white-space: pre;
	}
	blockquote {
		padding-left: 10px;
		border-left: 3px solid var(--line-strong);
		color: var(--fg-2);
	}
	.table {
		overflow-x: auto;
	}
	table {
		border-collapse: collapse;
		overflow-wrap: normal;
	}
	th,
	td {
		padding: 4px 8px;
		border: 1px solid var(--line-strong);
		text-align: left;
		vertical-align: top;
	}
	th {
		background: var(--muted);
		font-weight: 600;
	}
	hr {
		border: 0;
		border-top: 1px solid var(--line-strong);
		margin: 12px 0;
	}
	img {
		display: block;
		max-width: 100%;
		max-height: 320px;
		border-radius: var(--radius-sm);
	}
</style>
