<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Star from '$lib/components/Star.svelte';
	import { call, ApiFail } from '$lib/client';
	import { ROLE_LABEL, type Role } from '$lib/admin/roles';

	type Info = { email: string; name: string | null; role: Role };

	const token = $derived(page.params.token ?? '');
	let info = $state<Info | null>(null);
	let invalid = $state(false);
	let name = $state('');
	let pw = $state('');
	let pw2 = $state('');
	let err = $state<string | null>(null);
	let busy = $state(false);

	onMount(async () => {
		try {
			info = await call<Info>('GET', `/api/admin/invite/${encodeURIComponent(token)}`);
			name = info.name ?? '';
		} catch {
			invalid = true;
		}
	});

	const long = $derived(pw.length >= 12);
	const match = $derived(pw.length > 0 && pw === pw2);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!long || !match) return;
		busy = true;
		err = null;
		try {
			const r = await call<{ totp_required: boolean }>('POST', `/api/admin/invite/${encodeURIComponent(token)}`, { password: pw, name: name || undefined });
			await goto(r.totp_required ? '/admin/security/totp' : '/admin', { invalidateAll: true, replaceState: true });
		} catch (x) {
			err = x instanceof ApiFail ? (x.status === 404 ? 'This invite link has expired or was already used. Ask a superadmin to resend it.' : x.message) : 'Something went wrong.';
			busy = false;
		}
	}
</script>

<svelte:head>
	<meta name="robots" content="noindex,nofollow" />
	<meta name="referrer" content="no-referrer" />
	<title>Accept Invite | Southstar</title>
</svelte:head>

<div class="wrap">
	<div class="box">
		<span class="star"><Star /></span>
		{#if invalid}
			<h1>Link Expired</h1>
			<p class="lede">This invite link has expired or has already been used. Ask a superadmin to send a new one.</p>
			<a class="btn ghost block" href="/admin">Go To Sign In</a>
		{:else if !info}
			<p class="label">Checking your invite…</p>
		{:else}
			<p class="label">Step 1 of 2 · Password</p>
			<h1>Welcome Aboard</h1>
			<p class="lede">You’ve been invited as <strong>{ROLE_LABEL[info.role]}</strong>. Set a password for <strong>{info.email}</strong>, then you’ll set up two-factor authentication.</p>
			<form onsubmit={submit}>
				<input type="email" value={info.email} autocomplete="username" hidden readonly />
				<label class="field"><span>Your Name</span><input bind:value={name} maxlength="80" autocomplete="name" /></label>
				<label class="field"><span>Password</span><input type="password" required minlength="12" autocomplete="new-password" bind:value={pw} /></label>
				<label class="field"><span>Confirm Password</span><input type="password" required autocomplete="new-password" bind:value={pw2} /></label>
				<ul class="rules" aria-live="polite">
					<li class:ok={long}>At least 12 characters</li>
					<li class:ok={match}>Passwords match</li>
				</ul>
				{#if err}<p class="notice err" role="alert">{err}</p>{/if}
				<button class="btn block" disabled={busy || !long || !match}>{busy ? 'Setting Up…' : 'Set Password & Continue'}</button>
			</form>
			<p class="step2">Next: scan a QR code with an authenticator app (1Password, Google Authenticator, Authy).</p>
		{/if}
	</div>
</div>

<style>
	.wrap {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 16px;
		background: var(--grey-1);
	}
	.box {
		width: min(420px, 100%);
		display: grid;
		gap: 14px;
		background: var(--white);
		padding: 32px;
	}
	.star {
		color: var(--accent);
		font-size: 24px;
	}
	h1 {
		font-size: 32px;
	}
	.lede {
		margin: 0;
		font-size: 14px;
		color: var(--grey-2);
	}
	.lede strong {
		color: var(--ink);
		font-weight: 600;
	}
	form {
		display: grid;
		gap: 14px;
		margin-top: 6px;
	}
	.rules {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
		font-size: 12px;
		color: var(--grey-2);
	}
	.rules li::before {
		content: '';
		display: inline-block;
		width: 8px;
		height: 8px;
		margin-right: 8px;
		border: 1px solid var(--grey-3);
		vertical-align: 1px;
	}
	.rules li.ok {
		color: var(--ink);
	}
	.rules li.ok::before {
		background: var(--ok);
		border-color: var(--ok);
	}
	.step2 {
		margin: 0;
		font-size: 12px;
		color: var(--grey-2);
		border-top: 1px solid var(--grey-3);
		padding-top: 14px;
	}
</style>
