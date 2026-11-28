<script lang="ts">
	import { untrack } from 'svelte';
	import { call, ApiFail } from '$lib/client';

	type Field = {
		name: string;
		label: string;
		type?: 'text' | 'email' | 'tel' | 'url' | 'textarea' | 'select' | 'password';
		required?: boolean;
		options?: [string, string][];
		autocomplete?: string;
		placeholder?: string;
		half?: boolean;
	};

	let {
		endpoint,
		fields,
		submit = 'Submit',
		success = 'Thanks — we’ll be in touch.',
		initial = {},
		validate
	}: {
		endpoint: string;
		fields: Field[];
		submit?: string;
		success?: string;
		initial?: Record<string, string>;
		/** Client-side check before submit; return a message to block (the api re-validates). */
		validate?: (values: Record<string, string>) => string | null;
	} = $props();

	let values = $state<Record<string, string>>({ ...untrack(() => initial) });
	let phase = $state<'idle' | 'busy' | 'done' | 'error'>('idle');
	let msg = $state('');
	const uid = $props.id();
	// SECURITY.md S13: bots fill the hidden field and submit instantly; the api rejects hp != '' or t < 3000.
	let hp = $state('');
	const started = Date.now();

	async function onsubmit(e: SubmitEvent) {
		e.preventDefault();
		const problem = validate?.(values);
		if (problem) {
			phase = 'error';
			msg = problem;
			return;
		}
		phase = 'busy';
		try {
			await call('POST', endpoint, { ...values, hp, t: Date.now() - started });
			phase = 'done';
		} catch (err) {
			phase = 'error';
			msg = err instanceof ApiFail ? err.message : 'Something went wrong.';
		}
	}
</script>

{#if phase === 'done'}
	<p class="notice ok" role="status">{success}</p>
{:else}
	<form class="form" {onsubmit}>
		<div class="hp" aria-hidden="true"><label>Leave this empty<input tabindex="-1" autocomplete="off" name="company_website" bind:value={hp} /></label></div>
		{#each fields as f (f.name)}
			<label class="field" class:half={f.half} for="{uid}-{f.name}">
				<span>{f.label}{#if f.required}<span class="req" aria-hidden="true">*</span>{/if}</span>
				{#if f.type === 'textarea'}
					<textarea id="{uid}-{f.name}" name={f.name} required={f.required} bind:value={values[f.name]}></textarea>
				{:else if f.type === 'select'}
					<select id="{uid}-{f.name}" name={f.name} required={f.required} bind:value={values[f.name]}>
						<option value="" disabled>Select…</option>
						{#each f.options ?? [] as [v, l] (v)}<option value={v}>{l}</option>{/each}
					</select>
				{:else}
					<input
						id="{uid}-{f.name}"
						name={f.name}
						type={f.type ?? 'text'}
						required={f.required}
						autocomplete={(f.autocomplete ?? 'on') as AutoFill}
						placeholder={f.placeholder}
						bind:value={values[f.name]}
					/>
				{/if}
			</label>
		{/each}
		{#if phase === 'error'}<p class="notice err full" role="alert">{msg}</p>{/if}
		<div class="full"><button class="btn" type="submit" disabled={phase === 'busy'}>{phase === 'busy' ? 'Sending…' : submit}</button></div>
	</form>
{/if}

<style>
	.hp {
		position: absolute;
		left: -10000px;
		width: 1px;
		height: 1px;
		overflow: hidden;
	}
	.form {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 18px 16px;
	}
	.field {
		grid-column: 1 / -1;
	}
	.field.half {
		grid-column: auto;
	}
	.full {
		grid-column: 1 / -1;
	}
	@media (max-width: 560px) {
		.field.half {
			grid-column: 1 / -1;
		}
	}
</style>
