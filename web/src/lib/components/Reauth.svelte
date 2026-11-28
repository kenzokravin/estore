<script lang="ts">
	// S21: sensitive account changes need a password (or email-link) proof from the last 15 minutes.
	import { call, ApiFail } from '$lib/client';

	let { email, next = '/account', ondone, oncancel }: { email: string; next?: string; ondone: () => void; oncancel: () => void } = $props();

	let pw = $state('');
	let busy = $state(false);
	let msg = $state<{ ok: boolean; text: string } | null>(null);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		msg = null;
		try {
			await call('POST', '/api/account/reauth', { password: pw });
			pw = '';
			ondone();
		} catch (err) {
			if (err instanceof ApiFail && err.code === 'use_magic_link') {
				await call('POST', '/api/account/magic-link', { email, next }).catch(() => {});
				msg = { ok: true, text: 'We’ve emailed you a sign-in link — open it, then try again.' };
			} else msg = { ok: false, text: err instanceof ApiFail ? err.message : 'Something went wrong.' };
		} finally {
			busy = false;
		}
	}
</script>

<form class="reauth" onsubmit={submit}>
	<p><strong>Confirm It’s You.</strong> For your security, enter your password to continue.</p>
	<label class="field"><span>Password</span><input type="password" autocomplete="current-password" required bind:value={pw} /></label>
	{#if msg}<p class="notice" class:ok={msg.ok} class:err={!msg.ok} role="status">{msg.text}</p>{/if}
	<div class="row">
		<button class="btn" disabled={busy}>{busy ? 'Checking…' : 'Confirm'}</button>
		<button type="button" class="btn ghost" onclick={oncancel}>Cancel</button>
	</div>
</form>

<style>
	.reauth {
		padding: 20px;
		background: var(--grey-1);
		display: grid;
		gap: 14px;
	}
	.reauth p {
		margin: 0;
	}
	.row {
		display: flex;
		gap: 8px;
	}
</style>
