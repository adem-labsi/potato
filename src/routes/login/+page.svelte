<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { PageProps } from './$types';

	let { form }: PageProps = $props();
</script>

<svelte:head><title>Sign in · Agent Hub</title></svelte:head>

<div class="wrap">
	<form method="POST" class="card">
		<header><span class="logo"><Icon name="bot" size={16} /></span><h1>Agent Hub</h1></header>
		<div class="field">
			<label class="label" for="user">Username</label>
			<!-- svelte-ignore a11y_autofocus -->
			<input id="user" name="username" class="input" autocomplete="username" autocapitalize="none" spellcheck="false" required autofocus value={form?.username ?? ''} />
		</div>
		<div class="field">
			<label class="label" for="pw">Password</label>
			<input id="pw" name="password" type="password" class="input" autocomplete="current-password" required aria-invalid={!!form?.error} aria-describedby={form?.error ? 'pw-err' : undefined} />
			{#if form?.error}<span id="pw-err" class="err" role="alert">{form.error}</span>{/if}
		</div>
		<button class="btn primary" type="submit">Sign in</button>
	</form>
</div>

<style>
	.wrap {
		flex: 1;
		display: grid;
		place-items: center;
		padding: var(--space-4);
	}
	.card {
		width: min(340px, 100%);
		display: grid;
		gap: var(--space-4);
		padding: var(--space-5);
		background: var(--card);
		border: 1px solid #3a3a3a;
		border-radius: var(--radius-lg);
	}
	header {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	h1 {
		font-size: var(--text-lg);
	}
	.logo {
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border-radius: 6px;
		background: var(--accent);
		color: #fff;
	}
	.err {
		color: #ff9b94;
		font-size: var(--text-xs);
	}
</style>
