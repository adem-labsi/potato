<script lang="ts">
	import FileBrowser from '#lib/components/FileBrowser.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const hub = useHub();
</script>

<svelte:head><title>Files · Agent Hub</title></svelte:head>

<div class="page">
	<header>
		<h1>Files</h1>
		<p>
			<b>My files</b> is private to you (<code>/users/{hub.state.me.username}</code>): agents save their work for you there.
			<b>Shared</b> (<code>/shared</code>) is visible to everyone on the hub.
		</p>
	</header>
	<div class="body"><FileBrowser version={hub.filesVersion} apps={data.apps} admin={hub.state.me.role === 'admin'} /></div>
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		height: 100%;
		min-height: 0;
		padding: var(--space-3);
		gap: var(--space-2);
	}
	h1 {
		font-size: var(--text-lg);
	}
	header p {
		margin: var(--space-1) 0 0;
		color: var(--fg-muted);
		font-size: var(--text-sm);
		max-width: 80ch;
	}
	header b {
		color: var(--fg-2);
		font-weight: 600;
	}
	.body {
		flex: 1;
		min-height: 0;
	}
</style>
