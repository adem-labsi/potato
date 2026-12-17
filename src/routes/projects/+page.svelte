<script lang="ts">
	import { goto } from '$app/navigation';
	import Icon from '#lib/components/Icon.svelte';
	import { useHub } from '#lib/hub.svelte.ts';

	const hub = useHub();

	let name = $state('');
	let description = $state('');
	let repoUrl = $state('');
	let branch = $state('');
	let creating = $state(false);
	let err = $state('');

	let projects = $derived(hub.state.projects);

	async function create(e: Event) {
		e.preventDefault();
		if (!name.trim()) return;
		creating = true;
		err = '';
		const r = await hub.act({
			action: 'projectCreate',
			name,
			description,
			repoUrl,
			branch
		});
		creating = false;
		if (r.project) {
			name = description = repoUrl = branch = '';
			goto('/');
		} else err = r.error || 'Could not create the project.';
	}

	/** Select a project and go to its chat. */
	async function open(id: string) {
		const r = await hub.act({ action: 'projectSetActive', id });
		if (!r.error) goto('/');
	}

	async function remove(p: { id: string; name: string }) {
		if (!confirm(`Delete project "${p.name}" with its folder and chats? This cannot be undone.`)) return;
		await hub.act({ action: 'projectDelete', id: p.id });
	}

	async function rename(p: { id: string; name: string }) {
		const name = prompt('Project name', p.name);
		if (!name || !name.trim() || name.trim() === p.name) return;
		await hub.act({ action: 'projectRename', id: p.id, name: name.trim() });
	}
</script>

<svelte:head><title>Projects · Agent Hub</title></svelte:head>

<div class="page">
	<div class="box">
		<h1>{projects.length ? 'Select a project' : 'Create your first project'}</h1>

		{#if projects.length}
			<ul>
				{#each projects as p (p.id)}
					<li class:active={hub.state.activeProjectId === p.id}>
						<button class="pick" onclick={() => open(p.id)}>
							<Icon name={p.personal ? 'user' : 'folder'} size={18} />
							<span class="txt"><b>{p.name}</b>{#if p.description}<small>{p.description}</small>{/if}</span>
						</button>
						{#if !p.personal}
							<a class="btn ghost icon-only sm" href="/projects/{p.id}" title="Git" aria-label="Git of {p.name}"><Icon name="settings" size={14} /></a>
							<button class="btn ghost icon-only sm" title="Rename" aria-label="Rename {p.name}" onclick={() => rename(p)}><Icon name="newchat" size={14} /></button>
							<button class="btn ghost icon-only sm danger" title="Delete" aria-label="Delete {p.name}" onclick={() => remove(p)}><Icon name="trash" size={14} /></button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}

		<form onsubmit={create}>
			<div class="row">
				<input class="input" aria-label="New project name" bind:value={name} placeholder="New project name" required maxlength="100" />
				<button class="btn primary" type="submit" disabled={creating || !name.trim()}><Icon name="plus" size={14} />{creating ? 'Creating…' : 'Create'}</button>
			</div>
			<details>
				<summary>More options</summary>
				<input class="input" aria-label="Description" bind:value={description} placeholder="Description" />
				<input class="input" aria-label="Git repository to clone" bind:value={repoUrl} placeholder="Clone a git repository: https://github.com/user/repo.git" />
				{#if repoUrl.trim()}<input class="input" aria-label="Branch" bind:value={branch} placeholder="Branch (default: main branch)" />{/if}
			</details>
			{#if err}<p class="error" role="alert">{err}</p>{/if}
		</form>
	</div>
</div>

<style>
	.page {
		height: 100%;
		overflow-y: auto;
		padding: 10vh var(--space-4) var(--space-4);
	}
	.box {
		display: grid;
		gap: var(--space-3);
		width: min(520px, 100%);
		margin: 0 auto;
	}
	h1 {
		font-size: 18px;
		text-align: center;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 6px;
	}
	li {
		display: flex;
		align-items: center;
		gap: 2px;
		padding-right: var(--space-2);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
		background: var(--card);
	}
	li:hover,
	li.active {
		border-color: var(--select);
	}
	.pick {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-3);
		border: 0;
		background: none;
		color: var(--fg);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.txt {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.txt small {
		display: block;
		color: var(--fg-muted);
	}
	form,
	details[open] {
		display: grid;
		gap: var(--space-2);
	}
	.row {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	summary {
		cursor: pointer;
		color: var(--fg-muted);
		font-size: var(--text-sm);
	}
	details .input {
		margin-top: var(--space-2);
	}
	.error {
		margin: 0;
		color: #fca5a5;
		font-size: var(--text-sm);
		white-space: pre-wrap;
	}
</style>
