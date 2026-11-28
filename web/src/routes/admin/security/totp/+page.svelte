<script lang="ts">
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

	onMount(async () => {
		try {
			const r = await adm.post<{ secret: string; otpauth_url: string }>('/totp/setup', {});
			secret = r.secret;
			// Generated locally as a data: URL — the secret never leaves the browser and CSP img-src allows data:.
			const QR = await import('qrcode');
			qr = await QR.toDataURL(r.otpauth_url, { margin: 1, width: 220, color: { dark: '#0A0A0A', light: '#FFFFFF' } });
		} catch (e) {
			err = data.demo ? 'Demo mode — the api is needed to generate a secret.' : (e as Error).message;
		}
	});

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
		<div><p class="label"><a href="/admin/security">Security</a> / Authenticator</p><h1>Set Up 2FA</h1></div>
	</header>
	{#if data.me?.totp_required}<p class="notice err" role="alert">Your role requires two-factor authentication. Finish setup to continue.</p>{/if}
	<div class="steps">
		<section class="a-card">
			<h2>1 · Scan</h2>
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
			<button class="btn" disabled={busy || !secret}>{busy ? 'Checking…' : 'Turn On 2FA'}</button>
			<p class="hint">Turning this on signs out your other sessions.</p>
		</form>
	</div>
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
