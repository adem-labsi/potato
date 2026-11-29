<script lang="ts">
	import { enhance } from '$app/forms';
	import { useHub } from '#lib/hub.svelte.ts';
	import type { PageProps } from './$types';

	let { form }: PageProps = $props();
	const hub = useHub();
</script>

<svelte:head><title>Account · Agent Hub</title></svelte:head>

<div class="page">
	<h1>Account</h1>
	<p class="who">Signed in as <b>{hub.state.me.username}</b> ({hub.state.me.role}). Your private folder is <code>/users/{hub.state.me.username}</code>.</p>
	<section class="panel">
		<div class="panel-strip"><h2 class="panel-tab on">Change password</h2></div>
		<form method="POST" use:enhance class="form">
			{#if form?.error}<p class="msg err" role="alert">{form.error}</p>{/if}
			{#if form?.ok}<p class="msg ok" role="status">{form.ok}</p>{/if}
			<div class="field"><label class="label" for="cur">Current password</label><input id="cur" name="current" type="password" class="input" required autocomplete="current-password" /></div>
			<div class="field"><label class="label" for="nx">New password</label><input id="nx" name="next" type="password" class="input" required minlength="4" autocomplete="new-password" /></div>
			<div class="field"><label class="label" for="cf">Repeat new password</label><input id="cf" name="confirm" type="password" class="input" required minlength="4" autocomplete="new-password" /></div>
			<button class="btn primary" type="submit">Change password</button>
		</form>
	</section>
</div>

<style>
	.page { padding: var(--space-4); display: grid; gap: var(--space-3); max-width: 480px; align-content: start; }
	h1 { font-size: var(--text-lg); }
	h2 { font-size: var(--text-sm); font-weight: 500; }
	.who { margin: 0; color: var(--fg-2); }
	.form { display: grid; gap: var(--space-3); padding: var(--space-3); }
	.form .btn { justify-self: start; }
	.msg { margin: 0; padding: var(--space-2) var(--space-3); border-radius: var(--radius); font-size: var(--text-sm); }
	.msg.err { background: color-mix(in srgb, var(--danger) 15%, var(--surface)); color: #ffc7c2; }
	.msg.ok { background: color-mix(in srgb, var(--ok) 12%, var(--surface)); color: #b8f5d6; }
</style>
