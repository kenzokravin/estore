<script lang="ts">
	import type { Snippet } from 'svelte';
	import { methodName, methodKind, expiry, type SavedMethod } from '$lib/payments';

	let { m, actions, selectable = false, selected = false, onselect }: {
		m: SavedMethod;
		actions?: Snippet;
		selectable?: boolean;
		selected?: boolean;
		onselect?: () => void;
	} = $props();
</script>

{#snippet body()}
	<span class="mark" aria-hidden="true">{m.type === 'au_becs_debit' ? 'BANK' : m.type === 'link' ? 'LINK' : (m.brand ?? 'card').slice(0, 4).toUpperCase()}</span>
	<span class="info">
		<span class="name">{methodName(m)}{#if m.last4}<span class="digits">{` •••• ${m.last4}`}</span>{/if}</span>
		<span class="meta label">
			{methodKind(m)}{#if expiry(m)}{` · Exp ${expiry(m)}`}{/if}
		</span>
	</span>
	<span class="tags">
		{#if m.is_default}<span class="tag">Default</span>{/if}
		{#if m.expired}<span class="tag warn">Expired</span>{:else if m.expiring}<span class="tag warn">Expiring Soon</span>{/if}
		{#if m.mandate_failed_at}<span class="tag warn" title={m.mandate_failure ?? ''}>Debit Failed</span>{/if}
	</span>
{/snippet}

{#if selectable}
	<button type="button" class="tile sel" class:on={selected} aria-pressed={selected} disabled={m.expired} onclick={onselect}>
		<span class="radio" aria-hidden="true"></span>
		{@render body()}
	</button>
{:else}
	<div class="tile">
		{@render body()}
		{#if actions}<span class="acts">{@render actions()}</span>{/if}
	</div>
{/if}

<style>
	.tile {
		display: flex;
		align-items: center;
		gap: 16px;
		width: 100%;
		padding: 16px;
		border: var(--rule);
		background: var(--white);
		text-align: left;
		font: inherit;
		color: inherit;
		flex-wrap: wrap;
	}
	.sel {
		cursor: pointer;
		transition: border-color var(--dur-fast) var(--ease);
	}
	.sel:hover:not(:disabled) {
		border-color: var(--ink);
	}
	.sel.on {
		border-color: var(--ink);
		box-shadow: inset 0 0 0 1px var(--ink);
	}
	.sel:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}
	.radio {
		flex: none;
		width: 16px;
		height: 16px;
		border: 1px solid var(--ink);
		border-radius: 50%;
	}
	.sel.on .radio {
		background: radial-gradient(circle, var(--ink) 0 4px, transparent 5px);
	}
	.mark {
		flex: none;
		display: grid;
		place-items: center;
		width: 52px;
		height: 34px;
		background: var(--ink);
		color: var(--white);
		font-size: 10px;
		font-weight: 700;
		letter-spacing: 0.08em;
	}
	.info {
		display: grid;
		gap: 2px;
		min-width: 0;
		flex: 1 1 150px;
	}
	.name {
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.digits {
		font-weight: 400;
	}
	.meta {
		color: var(--grey-2);
	}
	.tags {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
		justify-content: flex-end;
		margin-left: auto;
	}
	.tag {
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		padding: 3px 8px;
		border: 1px solid var(--ink);
	}
	.tag.warn {
		border-color: var(--danger);
		color: var(--danger);
	}
	.acts {
		display: flex;
		gap: 8px;
		flex: none;
	}
	@media (max-width: 560px) {
		.tile {
			flex-wrap: wrap;
		}
		.acts {
			width: 100%;
		}
		.tags {
			justify-content: flex-start;
		}
	}
</style>
