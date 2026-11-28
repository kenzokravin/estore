<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { CURRENCIES } from '$lib/currency';

	let { value, id = 'currency' }: { value: string; id?: string } = $props();

	async function change(e: Event) {
		const v = (e.currentTarget as HTMLSelectElement).value;
		document.cookie = `ss_cur=${v}; path=/; max-age=31536000; samesite=lax`;
		await invalidateAll();
	}
</script>

<label class="cur" for={id}>
	<span class="visually-hidden">Currency</span>
	<select {id} {value} onchange={change}>
		{#each CURRENCIES as c (c)}<option value={c}>{c}</option>{/each}
	</select>
</label>

<style>
	.cur select {
		appearance: none;
		background: transparent;
		border: 0;
		padding: 4px 14px 4px 0;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		color: inherit;
		cursor: pointer;
		background-image: linear-gradient(45deg, transparent 50%, currentColor 50%),
			linear-gradient(135deg, currentColor 50%, transparent 50%);
		background-position:
			calc(100% - 5px) 55%,
			100% 55%;
		background-size: 5px 5px;
		background-repeat: no-repeat;
	}
	.cur option {
		color: var(--ink);
	}
</style>
