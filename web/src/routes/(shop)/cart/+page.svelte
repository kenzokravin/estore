<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { cart } from '$lib/cart.svelte';
	import CartSuggestions from '$lib/components/CartSuggestions.svelte';

	let code = $state('');
	let codeError = $state<string | null>(null);

	async function apply(e: SubmitEvent) {
		e.preventDefault();
		codeError = null;
		try {
			await cart.applyCode(code.trim());
			code = '';
		} catch {
			codeError = cart.error;
			cart.error = null;
		}
	}
</script>

<Seo title="Cart" noindex />

<PageHead title="Cart" />

<div class="wrap">
	{#if !cart.cart || cart.cart.items.length === 0}
		<div class="empty">
			<p>Your cart is empty.</p>
			<a class="btn" href="/shop">Shop Now</a>
		</div>
		<div class="sg"><CartSuggestions reveal={false} /></div>
	{:else}
		<div class="layout">
			<div class="main">
			<table class="items">
				<thead class="label"><tr><th>Product</th><th>Qty</th><th class="r">Total</th></tr></thead>
				<tbody>
					{#each cart.cart.items as it (it.id)}
						<tr>
							<td class="prod">
								<a href="/products/{it.product_slug}" class="thumb">
									{#if it.image}<img src={it.image.url} alt={it.image.alt} width="96" height="120" />{/if}
								</a>
								<div>
									<a href="/products/{it.product_slug}"><strong>{it.title}</strong></a>
									<p class="label">{Object.values(it.options).join(' / ')}</p>
									<p class="mono unit">{it.unit.formatted}</p>
								</div>
							</td>
							<td class="ctl">
								<div class="qty">
									<button aria-label="Decrease" disabled={cart.busy} onclick={() => cart.setQty(it.id, it.qty - 1)}><Icon name="minus" size={14} /></button>
									<span class="mono">{it.qty}</span>
									<button aria-label="Increase" disabled={cart.busy} onclick={() => cart.setQty(it.id, it.qty + 1)}><Icon name="plus" size={14} /></button>
								</div>
								<button class="rm label" onclick={() => cart.setQty(it.id, 0)}>Remove</button>
							</td>
							<td class="r mono">{it.line.formatted}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<div class="sg"><CartSuggestions reveal={false} /></div>
			</div>

			<aside class="sum">
				<h2 class="h">Summary</h2>
				{#if cart.cart.code}
					<div class="row code">
						<span class="label">Code <strong class="mono">{cart.cart.code}</strong></span>
						<button class="rm label" onclick={() => cart.removeCode()}>Remove</button>
					</div>
				{:else}
					<form class="codeform" onsubmit={apply}>
						<label class="visually-hidden" for="code">Discount code</label>
						<input id="code" class="input" placeholder="Discount Code" bind:value={code} autocomplete="off" />
						<button class="btn ghost" disabled={!code.trim() || cart.busy}>Apply</button>
					</form>
					<p class="hint">One code per order.</p>
				{/if}
				{#if codeError}<p class="notice err" role="alert">{codeError}</p>{/if}
				<div class="row"><span class="label">Subtotal</span><span class="mono">{cart.cart.subtotal.formatted}</span></div>
				{#if cart.cart.discount}<div class="row"><span class="label">Discount</span><span class="mono">−{cart.cart.discount.formatted}</span></div>{/if}
				<div class="row"><span class="label">Shipping</span><span class="hint">{cart.cart.shipping_note}</span></div>
				<div class="row total"><span class="label">Total</span><span class="mono">{cart.cart.total.formatted}</span></div>
				<a class="btn block" href="/checkout">Checkout</a>
				<p class="hint">AU shipping only. <a href="/contact?topic=international">International order?</a></p>
			</aside>
		</div>
	{/if}
</div>

<style>
	.empty {
		display: grid;
		gap: 20px;
		justify-items: start;
		padding: 32px 0;
		border-top: var(--rule-ink);
	}
	.layout {
		display: grid;
		grid-template-columns: 1fr 380px;
		gap: clamp(24px, 4vw, 64px);
		align-items: start;
	}
	.items {
		width: 100%;
		border-collapse: collapse;
	}
	th {
		text-align: left;
		font-weight: 400;
		padding: 12px 0;
		border-top: var(--rule-ink);
		border-bottom: var(--rule);
	}
	td {
		padding: 20px 0;
		border-bottom: var(--rule);
		vertical-align: top;
	}
	.r {
		text-align: right;
	}
	.prod {
		display: flex;
		gap: 16px;
	}
	.thumb {
		width: 88px;
		aspect-ratio: 4 / 5;
		background: var(--grey-1);
		flex: none;
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.prod .label {
		margin: 4px 0;
	}
	.unit {
		font-size: 13px;
	}
	.qty {
		display: inline-flex;
		align-items: center;
		border: var(--rule);
	}
	.qty button {
		width: 32px;
		height: 32px;
		border: 0;
		background: none;
		display: grid;
		place-items: center;
		cursor: pointer;
	}
	.qty span {
		min-width: 24px;
		text-align: center;
		font-size: 13px;
	}
	.rm {
		display: block;
		border: 0;
		background: none;
		padding: 8px 0 0;
		cursor: pointer;
		text-decoration: underline;
	}
	.sum {
		position: sticky;
		top: calc(var(--header-h) + 24px);
		display: grid;
		gap: 14px;
		padding: 24px;
		background: var(--grey-1);
	}
	.sum h2 {
		font-size: 22px;
	}
	.codeform {
		display: flex;
		gap: 6px;
	}
	.codeform .btn {
		height: 48px;
		padding: 0 16px;
	}
	.row {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		align-items: baseline;
	}
	.total {
		padding-top: 14px;
		border-top: var(--rule-ink);
		font-size: 18px;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.hint a {
		text-decoration: underline;
	}
	.main {
		min-width: 0;
	}
	.sg {
		margin-top: 32px;
		min-width: 0;
	}
	.prod strong {
		font-weight: 500;
	}
	@media (max-width: 900px) {
		.layout {
			grid-template-columns: 1fr;
			gap: 32px;
		}
		.sum {
			position: static;
		}
	}
	/* Phones / portrait: each line becomes a card-like row — image + details on top, qty/remove and the
	   line total underneath — instead of a squeezed three-column table. */
	@media (max-width: 720px), (orientation: portrait) and (max-width: 900px) {
		.items thead {
			display: none;
		}
		.items,
		.items tbody {
			display: block;
		}
		.items tbody {
			border-top: var(--rule-ink);
		}
		.items tr {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-areas:
				'prod prod'
				'ctl total';
			align-items: center;
			gap: 14px 12px;
			padding: 18px 0;
			border-bottom: var(--rule);
		}
		.items td {
			display: block;
			padding: 0;
			border: 0;
		}
		.items td.prod {
			grid-area: prod;
			display: flex;
			gap: 14px;
		}
		.thumb {
			width: 84px;
		}
		.prod strong {
			font-size: 15px;
			line-height: 1.3;
		}
		.items td.ctl {
			grid-area: ctl;
			display: flex;
			align-items: center;
			gap: 18px;
			padding-left: 98px; /* line up under the details, not the image */
		}
		.qty button {
			width: 40px;
			height: 40px;
		}
		.qty span {
			min-width: 28px;
			font-size: 14px;
		}
		.rm {
			padding: 0;
		}
		td.r {
			grid-area: total;
			font-size: 15px;
		}
		.sum {
			padding: 20px;
			gap: 16px;
		}
		.codeform .input {
			min-width: 0;
			flex: 1;
		}
		.sg {
			margin-right: calc(-1 * var(--gutter)); /* swipe row bleeds to the screen edge */
		}
	}
</style>
