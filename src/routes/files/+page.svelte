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
		<h1>{hub.project?.name} · Files</h1>
	</header>
	<div class="body"><FileBrowser basePath={hub.projectPath} version={hub.filesVersion} apps={data.apps} locked /></div>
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
	.body {
		flex: 1;
		min-height: 0;
	}
</style>
