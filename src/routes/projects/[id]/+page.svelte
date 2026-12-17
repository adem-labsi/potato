<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import Icon from '#lib/components/Icon.svelte';
	import FileBrowser from '#lib/components/FileBrowser.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import type { GitCommit, GitStatus } from '#lib/types.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const hub = useHub();

	let id = $derived(page.params.id ?? '');
	let project = $derived(hub.state.projects.find((p) => p.id === id && !p.personal) ?? null);

	let status: GitStatus | null = $state(null);
	let commits: GitCommit[] = $state([]);
	let diff = $state('');
	let stagedDiff = $state('');
	let message = $state('');
	let branchName = $state('');
	let busy = $state(false);
	let tab = $state<'changes' | 'diff' | 'history'>('changes');
	let err = $state('');

	const act = async (body: Record<string, unknown>) => {
		err = '';
		const r = await hub.act(body);
		if (r.error) err = r.error;
		return r;
	};

	async function refresh() {
		if (!id) return;
		const [s, l, d] = await Promise.all([
			hub.act({ action: 'projectStatus', id }),
			hub.act({ action: 'projectLog', id }),
			hub.act({ action: 'projectDiff', id })
		]);
		if (s.status) status = s.status;
		if (l.commits) commits = l.commits;
		if (d.diff !== undefined) {
			diff = d.diff;
			stagedDiff = d.cached ?? '';
		}
	}

	async function commit() {
		if (!message.trim()) return;
		busy = true;
		await act({ action: 'projectCommit', id, message });
		busy = false;
		message = '';
		await refresh();
	}
	async function checkout(create: boolean) {
		if (!branchName.trim()) return;
		busy = true;
		await act({ action: 'projectCheckout', id, branch: branchName.trim(), create });
		busy = false;
		branchName = '';
		await refresh();
	}
	async function pull() {
		busy = true;
		await act({ action: 'projectPull', id });
		busy = false;
		await refresh();
	}
	async function activate() {
		await hub.act({ action: 'projectSetActive', id: selected ? null : id });
	}
	async function rename() {
		if (!project) return;
		const name = prompt('Project name', project.name);
		if (!name || !name.trim() || name.trim() === project.name) return;
		err = '';
		const r = await hub.act({ action: 'projectRename', id, name: name.trim() });
		if (r.error) err = r.error;
	}
	async function remove() {
		if (!project || !confirm(`Delete project "${project.name}" with its folder and chats? This cannot be undone.`)) return;
		await hub.act({ action: 'projectDelete', id });
		location.href = '/projects';
	}

	onMount(() => {
		void refresh();
	});
	$effect(() => {
		void hub.filesVersion;
		if (id) void refresh();
	});
	let selected = $derived(hub.state.activeProjectId === id);
	let fileVersion = $derived(hub.filesVersion + (project?.updatedAt ?? 0));
</script>

<svelte:head><title>{project?.name ?? 'Project'} · Agent Hub</title></svelte:head>

{#if !project}
	<div class="missing">
		<Icon name="folder" size={32} />
		<h1>Project not found</h1>
		<p>It may have been deleted. <a href="/projects">Back to projects</a></p>
	</div>
{:else}
	<div class="page">
		<header class="panel">
			<div class="head">
				<div>
					<h1>{project.name}</h1>
					{#if project.description}<p class="desc">{project.description}</p>{/if}
					<p class="meta">
						<code>/users/{hub.state.me.username}/projects/{project.slug}</code>
						{#if project.repoUrl} · {project.repoUrl}{/if}
					</p>
				</div>
				<div class="actions">
					<button class="btn sm" class:primary={!selected} onclick={activate}>
						<Icon name={selected ? 'check' : 'bot'} size={14} />
						{selected ? 'Selected' : 'Select project'}
					</button>
					<button class="btn sm" onclick={rename}><Icon name="settings" size={14} />Rename</button>
					<button class="btn sm" onclick={() => location.reload()}><Icon name="refresh" size={14} />Reload</button>
					<button class="btn ghost sm danger" onclick={remove}><Icon name="trash" size={14} />Delete</button>
				</div>
			</div>
			{#if err}<p class="error" role="alert">{err}</p>{/if}
		</header>

		<div class="layout">
			<section class="files panel">
				<div class="panel-strip"><h2 class="panel-tab on">Files &amp; filesystem</h2></div>
				<div class="browser">
					{#if selected}
						<FileBrowser version={fileVersion} apps={data.apps} basePath={`projects/${project.slug}`} locked />
					{:else}
						<div class="closed"><p>Select this project to open its files, chat and apps.</p><button class="btn primary sm" onclick={activate}>Select project</button></div>
					{/if}
				</div>
			</section>

			<section class="git panel">
				<div class="panel-strip">
					<button class="panel-tab" class:on={tab === 'changes'} onclick={() => (tab = 'changes')}>Git status</button>
					<button class="panel-tab" class:on={tab === 'diff'} onclick={() => (tab = 'diff')}>Diff</button>
					<button class="panel-tab" class:on={tab === 'history'} onclick={() => (tab = 'history')}>History</button>
					<button class="btn ghost sm refresh" onclick={refresh}><Icon name="refresh" size={14} /></button>
				</div>

				<div class="git-head">
					{#if status?.initialized}
						<span class="branch"><Icon name="folder" size={13} /><code>{status.branch ?? 'HEAD'}</code></span>
						{#if status.upstream}
							<span class="muted">→ {status.upstream} · ↑{status.ahead} ↓{status.behind}</span>
						{/if}
						<span class="muted">{status.clean ? 'clean' : `${status.files.length} change${status.files.length === 1 ? '' : 's'}`}</span>
					{:else}
						<span class="muted">Git repository not initialized</span>
					{/if}
				</div>

				{#if tab === 'changes'}
					<div class="pane">
						{#if status?.files.length}
							<ul class="changes">
								{#each status.files as f (f.path)}
									<li><span class="st">{f.status}</span><code>{f.path}</code></li>
								{/each}
							</ul>
						{:else}
							<p class="empty">Working tree is clean.</p>
						{/if}
						<div class="field commit">
							<label class="label" for="commit-msg">Commit message</label>
							<div class="row">
								<input id="commit-msg" class="input" bind:value={message} placeholder="Describe the change" />
								<button class="btn primary" disabled={busy || !message.trim() || !status?.files.length} onclick={commit}>Commit all</button>
							</div>
						</div>
						<div class="field">
							<label class="label" for="branch-name">Branch</label>
							<div class="row">
								<input id="branch-name" class="input" bind:value={branchName} placeholder="new-branch" />
								<button class="btn" disabled={busy || !branchName.trim()} onclick={() => checkout(true)}>Create &amp; switch</button>
								<button class="btn" disabled={busy || !branchName.trim()} onclick={() => checkout(false)}>Switch</button>
								<button class="btn" disabled={busy} onclick={pull} title="git pull --ff-only">Pull</button>
							</div>
						</div>
					</div>
				{:else if tab === 'diff'}
					<div class="pane">
						{#if stagedDiff}
							<h3>Staged</h3>
							<pre class="diff">{stagedDiff}</pre>
						{/if}
						<h3>Working tree</h3>
						{#if diff}
							<pre class="diff">{diff}</pre>
						{:else}
							<p class="empty">No unstaged changes.</p>
						{/if}
					</div>
				{:else}
					<div class="pane">
						{#each commits as c (c.hash)}
							<article class="commit-item">
								<code>{c.hash}</code>
								<span class="subject">{c.subject}</span>
								<span class="muted">{c.author} · {new Date(c.date).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</span>
							</article>
						{:else}
							<p class="empty">No commits yet.</p>
						{/each}
					</div>
				{/if}
			</section>
		</div>
	</div>
{/if}

<style>
	.page {
		height: 100%;
		min-height: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		padding: var(--space-3);
	}
	.missing {
		height: 100%;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: var(--space-2);
		color: var(--fg-muted);
		text-align: center;
	}
	.missing h1 {
		color: var(--fg);
	}
	.head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: var(--space-3);
		flex-wrap: wrap;
		padding: var(--space-3);
	}
	h1 {
		font-size: var(--text-md);
	}
	.desc {
		margin: var(--space-1) 0 0;
		color: var(--fg-2);
		font-size: var(--text-sm);
		white-space: pre-wrap;
	}
	.meta {
		margin: var(--space-1) 0 0;
		color: var(--fg-muted);
		font-size: var(--text-xs);
		overflow-wrap: anywhere;
	}
	.actions {
		display: flex;
		gap: var(--space-2);
		flex-wrap: wrap;
	}
	.error {
		margin: 0 var(--space-3) var(--space-3);
		color: #fca5a5;
		font-size: var(--text-sm);
		white-space: pre-wrap;
	}
	.layout {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(340px, 0.8fr);
		gap: var(--space-3);
	}
	@media (max-width: 960px) {
		.layout {
			grid-template-columns: 1fr;
			grid-auto-rows: minmax(380px, auto);
			overflow-y: auto;
		}
	}
	.files,
	.git {
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	.browser {
		flex: 1;
		min-height: 0;
	}
	.closed {
		height: 100%;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: var(--space-2);
		color: var(--fg-muted);
	}
	.browser :global(.fb) {
		border: 0;
	}
	.git .panel-tab {
		cursor: pointer;
	}
	.refresh {
		margin-left: auto;
	}
	.git-head {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-2) var(--space-3);
		border-bottom: 1px solid var(--line);
		font-size: var(--text-xs);
		flex-wrap: wrap;
	}
	.branch {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.muted {
		color: var(--fg-muted);
	}
	.pane {
		overflow-y: auto;
		padding: var(--space-3);
		display: grid;
		gap: var(--space-3);
		align-content: start;
		font-size: var(--text-sm);
	}
	.changes {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
	}
	.changes li {
		display: flex;
		gap: var(--space-2);
		align-items: baseline;
	}
	.st {
		font: 600 11px var(--font-mono);
		color: var(--warn);
		min-width: 2ch;
	}
	.changes code {
		overflow-wrap: anywhere;
	}
	.row {
		display: flex;
		gap: var(--space-2);
		align-items: center;
		flex-wrap: wrap;
	}
	.row .input {
		flex: 1;
		min-width: 120px;
	}
	.empty {
		margin: 0;
		color: var(--fg-muted);
		font-size: var(--text-sm);
	}
	.diff {
		margin: 0;
		padding: var(--space-2);
		background: var(--bg);
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		font: 11px/1.5 var(--font-mono);
		white-space: pre;
		overflow-x: auto;
		max-height: 360px;
		overflow-y: auto;
	}
	h3 {
		margin: 0;
		font-size: var(--text-xs);
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--fg-muted);
	}
	.commit-item {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 2px var(--space-2);
		padding: var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--card);
	}
	.commit-item .muted {
		grid-column: 1 / -1;
		font-size: 11px;
	}
	.subject {
		font-weight: 500;
	}
</style>
