<script lang="ts">
	import { call, ApiFail } from '$lib/client';
	import { markSubscribed } from '$lib/newsletter';

	let { source, tone = 'light', compact = false, onDone }: { source: string; tone?: 'light' | 'dark'; compact?: boolean; onDone?: () => void } =
		$props();

	let email = $state('');
	let phase = $state<'idle' | 'busy' | 'done' | 'error'>('idle');
	let msg = $state('');
	const uid = $props.id();
	// SECURITY.md S13: bots fill the hidden field and submit instantly; the api rejects hp != '' or t < 3000.
	let hp = $state('');
	const started = Date.now();

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		phase = 'busy';
		try {
			await call('POST', '/api/subscribe', { email, source, hp, t: Date.now() - started });
			phase = 'done';
			msg = 'Check your inbox to confirm. Your 10% code arrives once you do.';
			markSubscribed();
			onDone?.();
		} catch (err) {
			phase = 'error';
			msg = err instanceof ApiFail ? err.message : 'Something went wrong.';
		}
	}
</script>

{#if phase === 'done'}
	<p class="done {tone}" role="status">{msg}</p>
{:else}
	<form class="nl {tone}" class:compact onsubmit={submit}>
		<div class="hp" aria-hidden="true"><label>Leave this empty<input tabindex="-1" autocomplete="off" name="company_website" bind:value={hp} /></label></div>
		<label class="visually-hidden" for="nl-{uid}">Email address</label>
		<input id="nl-{uid}" type="email" required autocomplete="email" placeholder="Email Address" bind:value={email} />
		<button class="btn" class:light={tone === 'dark'} type="submit" disabled={phase === 'busy'}>
			{phase === 'busy' ? 'Joining…' : 'Join'}
		</button>
	</form>
	{#if phase === 'error'}<p class="err" role="alert">{msg}</p>{/if}
	<p class="fine">By joining you agree to receive emails from Southstar. Unsubscribe anytime.</p>
{/if}

<style>
	.hp {
		position: absolute;
		left: -10000px;
		width: 1px;
		height: 1px;
		overflow: hidden;
	}
	.nl {
		display: flex;
		gap: 0;
		border-bottom: 1px solid currentColor;
	}
	.nl input {
		flex: 1;
		min-width: 0;
		height: 52px;
		border: 0;
		background: transparent;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 13px;
		letter-spacing: 0.04em;
		padding: 0;
	}
	.nl input::placeholder {
		color: var(--grey-2);
		text-transform: uppercase;
	}
	.nl .btn {
		height: 40px;
		align-self: center;
	}
	.dark input {
		color: var(--white);
	}
	.fine {
		margin: 10px 0 0;
		font-size: 11px;
		color: var(--grey-2);
	}
	.err {
		color: var(--danger);
		font-size: 13px;
		margin: 8px 0 0;
	}
	.done {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 13px;
		padding: 16px 0;
		border-bottom: 1px solid currentColor;
	}
</style>
