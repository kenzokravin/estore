<script lang="ts">
	import { tick } from 'svelte';
	import { call, ApiFail } from '$lib/client';
	import { stepUp, resolveStepUp } from './step-up.svelte';
	import Icon from './Icon.svelte';

	let code = $state('');
	let busy = $state(false);
	let input = $state<HTMLInputElement | null>(null);

	$effect(() => {
		if (stepUp.open) {
			code = '';
			tick().then(() => input?.focus());
		}
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		stepUp.error = null;
		try {
			// Direct call (not adm): a failed code must not loop back into another step-up.
			await call('POST', '/api/admin/step-up', { code: code.replace(/\s/g, '') });
			resolveStepUp(true);
		} catch (x) {
			stepUp.error = x instanceof ApiFail ? x.message : 'Something went wrong.';
		} finally {
			busy = false;
		}
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && stepUp.open) resolveStepUp(false);
	}
</script>

<svelte:window onkeydown={onKey} />

{#if stepUp.open}
	<button class="a-modal-scrim" aria-label="Cancel" onclick={() => resolveStepUp(false)}></button>
	<div class="a-modal su" role="dialog" aria-modal="true" aria-labelledby="su-h">
	<form class="su-f" onsubmit={submit}>
		<span class="ic"><Icon name="shield" size={20} /></span>
		<h2 id="su-h">Confirm It’s You</h2>
		<p class="lede">This action needs a fresh code from your authenticator (asked at most every 12 hours).</p>
		<label class="field"><span>Authenticator Code</span>
			<input bind:this={input} bind:value={code} inputmode="numeric" autocomplete="one-time-code" pattern={'[0-9 ]{6,7}'} maxlength="7" required />
		</label>
		{#if stepUp.error}<p class="notice err" role="alert">{stepUp.error}</p>{/if}
		<div class="acts">
			<button class="btn a-btn" disabled={busy || code.replace(/\s/g, '').length !== 6}>{busy ? 'Checking…' : 'Confirm'}</button>
			<button type="button" class="btn ghost a-btn" onclick={() => resolveStepUp(false)}>Cancel</button>
		</div>
	</form>
	</div>
{/if}

<style>
	.su {
		width: min(400px, calc(100vw - 32px));
	}
	.su-f {
		display: grid;
		gap: 14px;
	}
	.ic {
		color: var(--accent);
	}
	.lede {
		margin: 0;
		font-size: 13px;
		color: var(--grey-2);
	}
	.su input {
		font-size: 22px;
		letter-spacing: 0.3em;
		font-variant-numeric: tabular-nums;
		text-align: center;
	}
	.acts {
		display: flex;
		gap: 8px;
	}
</style>
