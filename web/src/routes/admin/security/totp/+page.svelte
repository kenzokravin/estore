<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { onMount } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { adm } from '$lib/admin/api';
	import Star from '$lib/components/Star.svelte';

	let { data } = $props();

	let secret = $state<string | null>(null);
	let qr = $state<string | null>(null);
	let code = $state('');
	let err = $state<string | null>(null);
	let busy = $state(false);

	// Re-enrolment (TOTP already on): the api needs a fresh code from the current device before it
	// issues a new secret, so a hijacked session alone can't move 2FA to another phone.
	const reenrol = $derived(!!data.me?.totp_enabled);
	let current = $state('');
	let starting = $state(false);

	async function start(body: { current_code?: string }) {
		starting = true;
		err = null;
		try {
			const r = await adm.post<{ secret: string; otpauth_url: string }>('/totp/setup', body);
			secret = r.secret;
			// Generated locally as a data: URL — the secret never leaves the browser and CSP img-src allows data:.
			const QR = await import('qrcode');
			qr = await QR.toDataURL(r.otpauth_url, { margin: 1, width: 220, color: { dark: '#0A0A0A', light: '#FFFFFF' } });
		} catch (e) {
			err = data.demo ? 'Demo mode — the api is needed to generate a secret.' : (e as Error).message;
		} finally {
			starting = false;
		}
	}

	onMount(() => {
		if (!data.me?.totp_enabled) start({});
	});

	function confirmCurrent(e: SubmitEvent) {
		e.preventDefault();
		start({ current_code: current.replace(/\s/g, '') });
	}

	async function verify(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		err = null;
		try {
			await adm.post('/totp/verify', { code: code.replace(/\s/g, '') });
			await invalidateAll();
			await goto('/admin');
		} catch (x) {
			err = (x as Error).message || 'That code didn’t match. Check your device clock and try the next code.';
		} finally {
			busy = false;
		}
	}
	const grouped = $derived(secret?.replace(/(.{4})/g, '$1 ').trim() ?? '');
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label"><a href="/admin/security">Security</a> / Authenticator</p><h1>{reenrol ? 'Re-Enrol 2FA' : 'Set Up 2FA'}</h1></div>
	</header>
	{#if data.me?.totp_required}<p class="notice err" role="alert">Two-factor authentication is required for every admin account. Finish setup to continue.</p>{/if}
	{#if reenrol && !secret}
		<form class="a-card current" onsubmit={confirmCurrent}>
			<h2>Confirm Current Authenticator</h2>
			<p>2FA is already on. Enter the 6-digit code from your current authenticator to set up a new device. The old device keeps working until the new one is confirmed.</p>
			<label class="field">
				<span>Current 6-Digit Code</span>
				<input class="code mono" inputmode="numeric" autocomplete="one-time-code" pattern={'[0-9 ]{6,7}'} maxlength="7" required bind:value={current} />
			</label>
			{#if err}<p class="notice err" role="alert">{err}</p>{/if}
			<button class="btn" disabled={starting}>{starting ? 'Checking…' : 'Continue'}</button>
			<p class="hint">Each code can be used once — if you just signed in with this code, wait for the next one.</p>
		</form>
	{:else}
	<div class="steps">
		<section class="a-card">
			<h2>1 · Scan<Info term="totp" /></h2>
			<p>Open Google Authenticator, 1Password, Authy or similar and scan this code.</p>
			<div class="qr">
				{#if qr}<img src={qr} alt="QR code for your authenticator app" width="220" height="220" />{:else}<span class="star"><Star /></span>{/if}
			</div>
			{#if secret}
				<p class="label">Can’t scan? Enter this key</p>
				<p class="secret mono">{grouped}</p>
			{/if}
		</section>
		<form class="a-card" onsubmit={verify}>
			<h2>2 · Confirm</h2>
			<label class="field">
				<span>6-Digit Code</span>
				<input class="code mono" inputmode="numeric" autocomplete="one-time-code" pattern={'[0-9 ]{6,7}'} maxlength="7" required bind:value={code} />
			</label>
			{#if err}<p class="notice err" role="alert">{err}</p>{/if}
			<button class="btn" disabled={busy || !secret}>{busy ? 'Checking…' : reenrol ? 'Switch Authenticator' : 'Turn On 2FA'}</button>
			<p class="hint">{reenrol ? 'Confirming replaces your old authenticator and signs out your other sessions.' : 'Turning this on signs out your other sessions.'}</p>
		</form>
	</div>
	{/if}
</div>

<style>
	.steps {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 20px;
		max-width: 900px;
	}
	p {
		margin: 0;
	}
	.qr {
		width: 220px;
		height: 220px;
		display: grid;
		place-items: center;
		border: 1px solid var(--grey-3);
	}
	.star {
		color: var(--accent);
		font-size: 32px;
	}
	.secret {
		font-size: 15px;
		letter-spacing: 0.08em;
		word-break: break-all;
	}
	.code {
		font-size: 24px !important;
		letter-spacing: 0.3em;
		text-align: center;
	}
	.current {
		max-width: 440px;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
	}
	@media (max-width: 800px) {
		.steps {
			grid-template-columns: 1fr;
		}
	}
</style>
