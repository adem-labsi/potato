<script lang="ts">
	import { enhance, type SubmitFunction } from '$app/forms';
	import { fly } from 'svelte/transition';
	import Icon from '#lib/components/Icon.svelte';
	import { useHub } from '#lib/hub.svelte.ts';
	import { fmtSize } from '#lib/components/FileChips.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const hub = useHub();
	const me = $derived(hub.state.me.username);

	type U = (typeof data.users)[number];
	let query = $state('');
	let shown = $derived(
		data.users.filter((u) => !query.trim() || u.username.includes(query.trim().toLowerCase()) || u.role.includes(query.trim().toLowerCase()))
	);
	let admins = $derived(data.users.filter((u) => u.role === 'admin').length);

	// ---------- dialogs
	let addDlg: HTMLDialogElement | undefined = $state();
	let pwDlg: HTMLDialogElement | undefined = $state();
	let delDlg: HTMLDialogElement | undefined = $state();
	let target: U | null = $state(null);
	let error = $state('');
	let busy = $state(false);

	// add-user form
	let newName = $state('');
	let newPw = $state('');
	let newRole: 'user' | 'admin' = $state('user');
	let showPw = $state(false);
	/** credentials to hand over after create / reset */
	let creds: { username: string; password: string; kind: 'created' | 'reset' } | null = $state(null);
	let copied = $state(false);

	const nameOk = $derived(/^[a-z0-9][a-z0-9_-]{1,31}$/.test(newName));
	const nameTaken = $derived(data.users.some((u) => u.username === newName));

	function generate() {
		// readable: no 0/O/1/l/I
		const abc = 'abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789';
		const r = crypto.getRandomValues(new Uint32Array(12));
		newPw = Array.from(r, (n) => abc[n % abc.length]).join('');
		showPw = true;
	}

	function open(d: HTMLDialogElement | undefined, u: U | null = null) {
		target = u;
		error = '';
		creds = null;
		copied = false;
		showPw = false;
		newPw = '';
		if (d === addDlg) {
			newName = '';
			newRole = 'user';
		}
		d?.showModal();
	}

	// ---------- toast
	let toast = $state('');
	let toastTimer: ReturnType<typeof setTimeout>;
	function say(msg: string) {
		toast = msg;
		clearTimeout(toastTimer);
		toastTimer = setTimeout(() => (toast = ''), 4000);
	}

	/** run a form action; on success show a toast (and maybe credentials), on failure keep the dialog open with the error */
	const submit =
		(opts: { dialog?: HTMLDialogElement; creds?: () => { username: string; password: string; kind: 'created' | 'reset' } }): SubmitFunction =>
		() => {
			busy = true;
			error = '';
			const c = opts.creds?.();
			return async ({ result, update }) => {
				busy = false;
				if (result.type === 'failure') {
					error = String((result.data as { error?: string })?.error ?? 'Something went wrong.');
					if (!opts.dialog) say(error);
					return;
				}
				if (result.type === 'success') {
					const msg = String((result.data as { ok?: string })?.ok ?? 'Done.');
					if (c) creds = c; // keep the dialog open to show the credentials
					else {
						opts.dialog?.close();
						say(msg);
					}
				}
				await update({ reset: false });
			};
		};

	async function copyCreds() {
		if (!creds) return;
		const text = `Agent Hub\n${location.origin}\nUsername: ${creds.username}\nPassword: ${creds.password}`;
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
		} catch {
			say('Copy failed: select the text and copy it manually.');
		}
	}

	// ---------- display helpers
	const COLORS = ['#4074e0', '#7a5af5', '#d9480f', '#2b8a3e', '#c2255c', '#0b7285', '#e67700', '#5f3dc4'];
	const colorOf = (n: string) => COLORS[[...n].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % COLORS.length];
	function ago(t: number | null) {
		if (!t) return 'Never';
		const m = Math.round((Date.now() - t) / 60_000);
		if (m < 1) return 'Just now';
		if (m < 60) return `${m} min ago`;
		const h = Math.round(m / 60);
		if (h < 24) return `${h} h ago`;
		const d = Math.round(h / 24);
		return d < 30 ? `${d} day${d === 1 ? '' : 's'} ago` : new Date(t).toLocaleDateString();
	}
	const day = (t: number) => new Date(t).toLocaleDateString([], { year: 'numeric', month: 'short', day: 'numeric' });
</script>

<svelte:head><title>Users · Agent Hub</title></svelte:head>

<div class="page">
	<header class="top">
		<div>
			<h1>Users</h1>
			<p>Everyone gets private chats and a private folder (<code>/users/&lt;name&gt;</code>). Admins also manage agents, apps and online services.</p>
		</div>
		<button class="btn primary" onclick={() => open(addDlg)}><Icon name="plus" size={14} />Add user</button>
	</header>

	<div class="stats" aria-label="Summary">
		<div class="stat"><span class="n">{data.users.length}</span><span class="l">accounts</span></div>
		<div class="stat"><span class="n">{admins}</span><span class="l">admin{admins === 1 ? '' : 's'}</span></div>
		<div class="stat"><span class="n">{fmtSize(data.users.reduce((s, u) => s + u.storage.bytes, 0))}</span><span class="l">in private folders</span></div>
		<label class="search">
			<Icon name="search" size={14} />
			<span class="visually-hidden">Search users</span>
			<input class="input" type="search" placeholder="Search users" bind:value={query} />
		</label>
	</div>

	<section class="panel list">
		<div class="panel-strip"><h2 class="panel-tab on">Accounts</h2></div>
		<div class="table" role="table" aria-label="Accounts">
			<div class="row head" role="row">
				<span role="columnheader">User</span>
				<span role="columnheader">Role</span>
				<span role="columnheader">Last sign-in</span>
				<span role="columnheader">Activity</span>
				<span role="columnheader"><span class="visually-hidden">Actions</span></span>
			</div>
			{#each shown as u (u.username)}
				{@const self = u.username === me}
				<div class="row" role="row">
					<span class="who" role="cell">
						<span class="avatar" style="--c:{colorOf(u.username)}" aria-hidden="true">{u.username.slice(0, 2).toUpperCase()}</span>
						<span class="nm">
							<span class="line"><b>{u.username}</b>{#if self}<span class="badge">you</span>{/if}</span>
							<span class="sub">since {day(u.createdAt)}</span>
						</span>
					</span>
					<span role="cell" class="c-role">
						{#if self}
							<span class="role-pill admin"><Icon name="shield" size={12} />Admin</span>
						{:else}
							<form method="POST" action="?/role" use:enhance={submit({})}>
								<input type="hidden" name="username" value={u.username} />
								<select name="role" class="input role-select" class:admin={u.role === 'admin'} aria-label="Role of {u.username}" onchange={(e) => e.currentTarget.form?.requestSubmit()}>
									<option value="user" selected={u.role === 'user'}>User</option>
									<option value="admin" selected={u.role === 'admin'}>Admin</option>
								</select>
							</form>
						{/if}
					</span>
					<span role="cell" class="muted" title={u.lastLogin ? new Date(u.lastLogin).toLocaleString() : ''}>{ago(u.lastLogin)}</span>
					<span role="cell" class="muted">{u.messages} msg · {u.storage.files} file{u.storage.files === 1 ? '' : 's'} · {fmtSize(u.storage.bytes)}</span>
					<span role="cell" class="acts">
						<button class="btn sm ghost" onclick={() => open(pwDlg, u)}><Icon name="key" size={14} />Reset password</button>
						{#if !self}
							<button class="btn sm ghost danger" onclick={() => open(delDlg, u)} aria-label="Delete {u.username}"><Icon name="trash" size={14} /><span class="hide-sm">Delete</span></button>
						{/if}
					</span>
				</div>
			{:else}
				<p class="empty">No user matches “{query}”.</p>
			{/each}
		</div>
		{#if data.users.length === 1}
			<p class="hint"><Icon name="user" size={14} />Only you so far. Add people with <b>Add user</b>; they sign in with the username and password you give them.</p>
		{/if}
	</section>
</div>

<!-- ======================= Add user ======================= -->
<dialog bind:this={addDlg} aria-labelledby="add-title" onclose={() => (creds = null)}>
	<header><h2 id="add-title">{creds ? 'User created' : 'Add a user'}</h2><button class="btn ghost icon-only" aria-label="Close" onclick={() => addDlg?.close()}><Icon name="x" /></button></header>
	{#if creds}
		{@render credentials()}
	{:else}
		<form method="POST" action="?/create" class="body" use:enhance={submit({ dialog: addDlg, creds: () => ({ username: newName, password: newPw, kind: 'created' }) })}>
			<div class="field">
				<label class="label" for="nu">Username</label>
				<input id="nu" name="username" class="input" required bind:value={newName} oninput={() => (newName = newName.toLowerCase())} autocomplete="off" autocapitalize="none" spellcheck="false" aria-invalid={!!newName && (!nameOk || nameTaken)} aria-describedby="nu-help" />
				<span id="nu-help" class="help" class:bad={!!newName && (!nameOk || nameTaken)}>
					{nameTaken ? 'That username is taken.' : newName && !nameOk ? '2–32 characters: lowercase letters, digits, - or _ (start with a letter or digit).' : 'Lowercase letters, digits, - or _. It also names their folder.'}
				</span>
			</div>
			{@render passwordField('np')}
			<fieldset class="field">
				<legend class="label">Role</legend>
				<div class="seg">
					<label class:on={newRole === 'user'}><input type="radio" name="role" value="user" bind:group={newRole} /><Icon name="user" size={14} /><span><b>User</b><small>Chats and files</small></span></label>
					<label class:on={newRole === 'admin'}><input type="radio" name="role" value="admin" bind:group={newRole} /><Icon name="shield" size={14} /><span><b>Admin</b><small>Also manages users, agents and apps</small></span></label>
				</div>
			</fieldset>
			{#if error}<p class="err" role="alert">{error}</p>{/if}
			<footer>
				<button type="button" class="btn ghost" onclick={() => addDlg?.close()}>Cancel</button>
				<button class="btn primary" type="submit" disabled={busy || !nameOk || nameTaken || newPw.length < 4}>{busy ? 'Adding…' : 'Add user'}</button>
			</footer>
		</form>
	{/if}
</dialog>

<!-- ======================= Reset password ======================= -->
<dialog bind:this={pwDlg} aria-labelledby="pw-title" onclose={() => (creds = null)}>
	<header><h2 id="pw-title">{creds ? 'Password changed' : `Reset password for ${target?.username ?? ''}`}</h2><button class="btn ghost icon-only" aria-label="Close" onclick={() => pwDlg?.close()}><Icon name="x" /></button></header>
	{#if creds}
		{@render credentials()}
	{:else if target}
		{@const t = target}
		<form method="POST" action="?/password" class="body" use:enhance={submit({ dialog: pwDlg, creds: () => ({ username: t.username, password: newPw, kind: 'reset' }) })}>
			<input type="hidden" name="username" value={t.username} />
			<p class="lead">{t.username === me ? 'You stay signed in here; your other sessions are signed out.' : `${t.username} is signed out everywhere and must use the new password.`}</p>
			{@render passwordField('rp')}
			{#if error}<p class="err" role="alert">{error}</p>{/if}
			<footer>
				<button type="button" class="btn ghost" onclick={() => pwDlg?.close()}>Cancel</button>
				<button class="btn primary" type="submit" disabled={busy || newPw.length < 4}>{busy ? 'Saving…' : 'Set password'}</button>
			</footer>
		</form>
	{/if}
</dialog>

<!-- ======================= Delete ======================= -->
<dialog bind:this={delDlg} aria-labelledby="del-title" class="danger-dlg">
	<header><h2 id="del-title">Delete {target?.username}?</h2><button class="btn ghost icon-only" aria-label="Close" onclick={() => delDlg?.close()}><Icon name="x" /></button></header>
	{#if target}
		<form method="POST" action="?/delete" class="body" use:enhance={submit({ dialog: delDlg })}>
			<input type="hidden" name="username" value={target.username} />
			<ul class="consequences">
				<li>They're signed out and can't sign in again.</li>
				<li>Their chat history ({target.messages} message{target.messages === 1 ? '' : 's'}) is removed.</li>
				<li>Their files ({target.storage.files}, {fmtSize(target.storage.bytes)}) stay in <code>/users/{target.username}</code>, under Files → All users.</li>
			</ul>
			{#if error}<p class="err" role="alert">{error}</p>{/if}
			<footer>
				<button type="button" class="btn ghost" onclick={() => delDlg?.close()}>Cancel</button>
				<button class="btn danger-solid" type="submit" disabled={busy}><Icon name="trash" size={14} />{busy ? 'Deleting…' : 'Delete user'}</button>
			</footer>
		</form>
	{/if}
</dialog>

{#snippet passwordField(id: string)}
	<div class="field">
		<label class="label" for={id}>Password</label>
		<div class="pw">
			<input {id} name="password" class="input" type={showPw ? 'text' : 'password'} required minlength="4" bind:value={newPw} autocomplete="new-password" spellcheck="false" aria-describedby="{id}-help" />
			<button type="button" class="btn ghost icon-only" aria-label={showPw ? 'Hide password' : 'Show password'} onclick={() => (showPw = !showPw)}><Icon name={showPw ? 'eyeoff' : 'eye'} size={14} /></button>
			<button type="button" class="btn" onclick={generate}><Icon name="refresh" size={14} />Generate</button>
		</div>
		<span id="{id}-help" class="help" class:bad={!!newPw && newPw.length < 4}>{newPw && newPw.length < 4 ? 'At least 4 characters.' : 'At least 4 characters. Generate makes a 12-character one you can copy afterwards.'}</span>
	</div>
{/snippet}

{#snippet credentials()}
	<div class="body">
		<p class="lead">
			<Icon name="check" size={14} />
			{creds?.kind === 'created' ? 'Share these sign-in details with the person.' : 'Share the new password with the person.'} You won't see the password again.
		</p>
		<div class="creds">
			<div><span>Address</span><code>{location.origin}</code></div>
			<div><span>Username</span><code>{creds?.username}</code></div>
			<div><span>Password</span><code>{creds?.password}</code></div>
		</div>
		<footer>
			<button class="btn" onclick={copyCreds}><Icon name={copied ? 'check' : 'copy'} size={14} />{copied ? 'Copied' : 'Copy details'}</button>
			<button class="btn primary" onclick={(e) => (e.currentTarget.closest('dialog') as HTMLDialogElement | null)?.close()}>Done</button>
		</footer>
	</div>
{/snippet}

{#if toast}
	<div class="toast" role="status" transition:fly={{ y: 8, duration: 160 }}><Icon name="check" size={14} />{toast}</div>
{/if}

<style>
	.page { height: 100%; overflow-y: auto; padding: var(--space-4); display: grid; align-content: start; gap: var(--space-3); max-width: 1080px; }
	.top { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--space-4); }
	h1 { font-size: var(--text-lg); }
	.top p { margin: var(--space-1) 0 0; color: var(--fg-muted); font-size: var(--text-sm); max-width: 70ch; }
	h2 { font-size: var(--text-sm); font-weight: 500; }

	.stats { display: flex; align-items: stretch; gap: var(--space-2); flex-wrap: wrap; }
	.stat { display: grid; padding: 8px 14px; background: var(--card); border: 1px solid #3a3a3a; border-radius: var(--radius); min-width: 110px; }
	.stat .n { font-size: 18px; font-weight: 600; font-variant-numeric: tabular-nums; }
	.stat .l { font-size: var(--text-xs); color: var(--fg-muted); }
	.search { margin-left: auto; align-self: center; position: relative; display: flex; align-items: center; width: 240px; }
	.search :global(svg) { position: absolute; left: 9px; color: var(--fg-muted); pointer-events: none; }
	.search .input { padding-left: 28px; height: 32px; }

	.list { border-radius: var(--radius); overflow: hidden; }
	.row { display: grid; grid-template-columns: minmax(200px, 1.4fr) 124px 110px minmax(170px, 1fr) 236px; align-items: center; gap: var(--space-3); padding: 8px var(--space-3); border-bottom: 1px solid var(--line); min-height: 52px; }
	.row:last-child { border-bottom: 0; }
	.row:not(.head):hover { background: color-mix(in srgb, var(--card) 70%, transparent); }
	.row.head { min-height: 30px; font-size: 11px; font-weight: 600; color: var(--fg-muted); text-transform: uppercase; letter-spacing: 0.05em; background: var(--surface); }
	.who { display: flex; align-items: center; gap: 10px; min-width: 0; }
	.avatar { flex: none; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: var(--c); color: #fff; font: 700 12px var(--font-body); letter-spacing: 0.02em; }
	.nm { display: grid; min-width: 0; }
	.line { display: flex; align-items: center; gap: 6px; min-width: 0; }
	.line b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { font-size: 11px; color: var(--fg-muted); }
	.muted { color: var(--fg-muted); font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
	.acts { display: flex; justify-content: flex-end; gap: 2px; }
	.role-select { width: 110px; padding: 3px 6px; }
	.role-select.admin { border-color: var(--accent); color: #c9d8ff; }
	.role-pill { display: inline-flex; align-items: center; gap: 4px; padding: 2px 8px; border-radius: 999px; font-size: var(--text-xs); font-weight: 600; background: var(--accent); color: #fff; }
	.empty { margin: 0; padding: var(--space-4); color: var(--fg-muted); text-align: center; }
	.hint { display: flex; align-items: center; gap: 8px; margin: 0; padding: var(--space-3); border-top: 1px solid var(--line); color: var(--fg-2); font-size: var(--text-sm); background: color-mix(in srgb, var(--accent) 8%, var(--surface)); }

	/* dialogs (ArtCraft style) */
	dialog { width: min(480px, calc(100vw - 32px)); padding: 0; background: var(--raised); color: var(--fg); border: 1px solid #555; border-radius: var(--radius-lg); box-shadow: 0 18px 48px #000c; }
	dialog[open] { animation: enter var(--dur-panel) var(--ease-out); }
	dialog::backdrop { background: rgb(0 0 0 / 0.6); }
	@keyframes enter { from { opacity: 0; transform: scale(0.96) translateY(6px); } }
	dialog > header { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 6px 6px 6px 16px; background: #4b4b4b; }
	dialog > header h2 { font-size: var(--text-md); font-weight: 600; }
	.body { display: grid; gap: var(--space-3); padding: var(--space-4); }
	.body footer { display: flex; justify-content: flex-end; gap: var(--space-2); padding-top: var(--space-2); border-top: 1px solid #4a4a4a; }
	.lead { display: flex; gap: 8px; align-items: flex-start; margin: 0; color: var(--fg-2); font-size: var(--text-sm); }
	.help.bad { color: #ffb1ab; }
	.err { margin: 0; padding: 6px 10px; border-radius: var(--radius-sm); background: color-mix(in srgb, var(--danger) 18%, transparent); color: #ffc7c2; font-size: var(--text-sm); }
	.pw { display: flex; gap: 4px; }
	.pw .input { flex: 1; font-family: var(--font-mono); }
	fieldset { border: 0; padding: 0; margin: 0; }
	legend { padding: 0; margin-bottom: 4px; }
	.seg { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
	.seg label { display: flex; align-items: flex-start; gap: 8px; padding: 8px 10px; border: 1px solid var(--line-strong); border-radius: var(--radius); background: var(--card); cursor: pointer; transition: border-color var(--dur-fast) var(--ease-out); }
	.seg label.on { border-color: var(--select); box-shadow: inset 0 0 0 1px var(--select); }
	.seg label:has(input:focus-visible) { outline: 2px solid var(--ring); outline-offset: 1px; }
	.seg input { position: absolute; opacity: 0; pointer-events: none; }
	.seg span { display: grid; }
	.seg small { color: var(--fg-muted); font-size: 11px; }
	.creds { display: grid; gap: 2px; padding: var(--space-3); background: var(--input); border: 1px solid #4a4a4a; border-radius: var(--radius); }
	.creds div { display: grid; grid-template-columns: 80px 1fr; align-items: center; }
	.creds span { font-size: var(--text-xs); color: var(--fg-muted); }
	.creds code { background: none; border: 0; padding: 0; font-size: var(--text-md); user-select: all; word-break: break-all; }
	.consequences { margin: 0; padding-left: 18px; display: grid; gap: 6px; color: var(--fg-2); font-size: var(--text-sm); }
	:global(.btn.danger-solid) { background: var(--danger); border-color: var(--danger); color: #fff; font-weight: 600; border-radius: 999px; padding: 0 14px; }
	:global(.btn.danger-solid:hover:not(:disabled)) { background: #f06a62; }

	.toast { position: fixed; right: var(--space-4); bottom: 36px; z-index: 60; display: flex; align-items: center; gap: 8px; padding: 10px 14px; background: var(--raised); border: 1px solid color-mix(in srgb, var(--ok) 55%, var(--line-strong)); border-radius: var(--radius); color: #c9f7df; box-shadow: 0 12px 32px #000a; max-width: min(460px, calc(100vw - 32px)); }

	@media (max-width: 820px) {
		.row.head { display: none; }
		.row { grid-template-columns: 1fr auto; grid-template-areas: 'who role' 'meta meta' 'acts acts'; row-gap: 6px; }
		.who { grid-area: who; }
		.c-role { grid-area: role; }
		.row > .muted:nth-of-type(3) { grid-area: meta; }
		.row > .muted:nth-of-type(4) { display: none; }
		.acts { grid-area: acts; justify-content: flex-start; }
		.search { margin-left: 0; flex: 1 1 100%; width: auto; }
		.stat { min-width: 0; flex: 1; }
		.page { padding: var(--space-3); }
		.top { flex-direction: column; }
	}
	@media (max-width: 480px) { .hide-sm { display: none; } .seg { grid-template-columns: 1fr; } }
</style>
