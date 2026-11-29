<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';

	let { data } = $props();

	type Settings = {
		socials: { instagram: string; youtube: string; facebook: string; tiktok: string };
		abn: string;
		shipping: { standard_aud: number; express_aud: number; free_threshold_aud: number; operator_aud: number };
		welcome_discount_percent: number;
		affiliate_default_discount: number;
		affiliate_default_commission: number;
		refund_auto_approve_max_aud: number;
		refund_repeat_threshold: number;
		stripe_fee_pct: number;
		stripe_fee_fixed_aud: number;
		est_shipping_cost_aud: number;
		target_margin_pct: number;
		low_stock_email: string;
		admin_session_days: number;
		admin_idle_minutes: number | null;
		pause: { enabled: boolean; headline: string; message: string; newsletter: boolean };
	};
	let s = $state<Settings | null>(null);
	let err = $state<string | null>(null);
	let saved = $state(false);

	$effect(() => {
		load<Settings>('/settings', data.demo)
			.then((r) => (s = { ...r, pause: r.pause ?? { enabled: false, headline: 'Back Soon', message: '', newsletter: true } }))
			.catch((e) => (err = e.message));
	});

	const dollars = (c: number | null | undefined) => ((c ?? 0) / 100).toFixed(2);
	const cents = (v: string) => Math.round(Number(v) * 100);

	async function save(e: SubmitEvent) {
		e.preventDefault();
		err = null;
		saved = false;
		try {
			await adm.put('/settings', s);
			saved = true;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head"><div><p class="label">Store</p><h1>Settings</h1></div></header>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if saved}<p class="notice ok">Saved</p>{/if}
	{#if s}
		<form class="a-stack" onsubmit={save}>
			<section class="a-card pause" class:on={s.pause.enabled}>
				<h2>Pause Store<Info term="store_pause" /></h2>
				<label class="check"><input type="checkbox" bind:checked={s.pause.enabled} /> {s.pause.enabled ? 'Store Is Paused' : 'Pause The Store'}</label>
				<p class="hint">
					{s.pause.enabled
						? 'Shoppers see only the holding page below. Checkout and agent orders are closed. Signed-in admins still see the full site. Save to apply.'
						: 'Replaces the whole storefront with a holding page (statement + newsletter signup) and closes ordering. Signed-in admins still see the full site.'}
				</p>
				<div class="a-row">
					<label class="field"><span>Headline</span><input bind:value={s.pause.headline} maxlength="80" required /></label>
					<label class="check nl"><input type="checkbox" bind:checked={s.pause.newsletter} /> Show Newsletter Signup</label>
				</div>
				<label class="field"><span>Statement</span><textarea bind:value={s.pause.message} maxlength="600" style="min-height:80px" placeholder="We're getting the next drop ready…"></textarea></label>
			</section>
			<div class="two">
				<section class="a-card">
					<h2>Social Links</h2>
					<label class="field"><span>Instagram</span><input type="text" bind:value={s.socials.instagram} placeholder="https://instagram.com/…" /></label>
					<label class="field"><span>YouTube</span><input type="text" bind:value={s.socials.youtube} placeholder="https://youtube.com/@…" /></label>
					<label class="field"><span>Facebook</span><input type="text" bind:value={s.socials.facebook} placeholder="https://facebook.com/…" /></label>
					<label class="field"><span>TikTok</span><input type="text" bind:value={s.socials.tiktok} placeholder="https://tiktok.com/@…" /></label>
				</section>
				<section class="a-card">
					<h2>Shipping (AUD)</h2>
					<div class="a-row">
						<label class="field"><span>Standard</span><input inputmode="decimal" value={dollars(s.shipping.standard_aud)} onchange={(e) => (s!.shipping.standard_aud = cents(e.currentTarget.value))} /></label>
						<label class="field"><span>Express</span><input inputmode="decimal" value={dollars(s.shipping.express_aud)} onchange={(e) => (s!.shipping.express_aud = cents(e.currentTarget.value))} /></label>
					</div>
					<div class="a-row">
						<label class="field"><span>Free Over</span><input inputmode="decimal" value={dollars(s.shipping.free_threshold_aud)} onchange={(e) => (s!.shipping.free_threshold_aud = cents(e.currentTarget.value))} /></label>
						<label class="field"><span>Operator Rate<Info term="operator" /></span><input inputmode="decimal" value={dollars(s.shipping.operator_aud)} onchange={(e) => (s!.shipping.operator_aud = cents(e.currentTarget.value))} /></label>
					</div>
				</section>
				<section class="a-card">
					<h2>Business</h2>
					<label class="field"><span>ABN<Info term="abn" /></span><input bind:value={s.abn} /></label>
				</section>
				<section class="a-card">
					<h2>Programs</h2>
					<label class="field"><span>Welcome Code %<Info term="welcome_code" /></span><input type="number" min="0" max="100" bind:value={s.welcome_discount_percent} /></label>
					<div class="a-row">
						<label class="field"><span>Affiliate Buyer Discount %<Info term="buyer_discount" /></span><input type="number" min="0" max="100" bind:value={s.affiliate_default_discount} /></label>
						<label class="field"><span>Affiliate Commission %<Info term="commission" /></span><input type="number" min="0" max="100" bind:value={s.affiliate_default_commission} /></label>
					</div>
				</section>
				<section class="a-card">
					<h2>Refunds</h2>
					<label class="field"><span>Fulfilment Can Approve Up To (AUD)<Info term="refund_threshold" /></span><input inputmode="decimal" value={dollars(s.refund_auto_approve_max_aud)} onchange={(e) => (s!.refund_auto_approve_max_aud = cents(e.currentTarget.value))} /></label>
					<label class="field"><span>Flag Customer After N Refunds (12 mo)<Info term="refund_repeat" /></span><input type="number" min="1" bind:value={s.refund_repeat_threshold} /></label>
					<p class="hint">Above the limit, or for flagged customers, an owner must approve.</p>
				</section>
				<section class="a-card">
					<h2>Margin Assumptions<Info term="loss_check" /></h2>
					<div class="a-row">
						<label class="field"><span>Stripe Fee %<Info term="stripe_fee_est" /></span><input type="number" step="0.01" min="0" bind:value={s.stripe_fee_pct} /></label>
						<label class="field"><span>Stripe Fixed (AUD)</span><input inputmode="decimal" value={dollars(s.stripe_fee_fixed_aud)} onchange={(e) => (s!.stripe_fee_fixed_aud = cents(e.currentTarget.value))} /></label>
					</div>
					<div class="a-row">
						<label class="field"><span>Est. Shipping / Order (AUD)<Info term="est_shipping" /></span><input inputmode="decimal" value={dollars(s.est_shipping_cost_aud)} onchange={(e) => (s!.est_shipping_cost_aud = cents(e.currentTarget.value))} /></label>
						<label class="field"><span>Target Margin %<Info term="target_margin" /></span><input type="number" min="0" max="90" bind:value={s.target_margin_pct} /></label>
					</div>
					<p class="hint">Used by the sale loss check: below 0 = LOSS, below target = THIN.</p>
				</section>
				<section class="a-card">
					<h2>Admin Sessions<Info term="session" /></h2>
					<div class="a-row">
						<label class="field"><span>Stay Signed In (Days)</span><input type="number" min="1" max="90" required bind:value={s.admin_session_days} /></label>
						<label class="field"><span>Idle Timeout (Minutes)</span><input type="number" min="5" max="1440" placeholder="Off" bind:value={s.admin_idle_minutes} /></label>
					</div>
					<p class="hint">Rolling: each visit extends the session. Leave idle timeout empty for off. Sensitive actions still ask for an authenticator code every 12 hours. Force sign-outs live under Sessions.</p>
				</section>
				<section class="a-card">
					<h2>Inventory Alerts</h2>
					<label class="field"><span>Daily Low-Stock Email To<Info term="low_stock" /></span><input type="email" bind:value={s.low_stock_email} /></label>
				</section>
			</div>
			<div><button class="btn">Save Settings</button></div>
		</form>
	{/if}
</div>

<style>
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 20px;
	}
	@media (max-width: 900px) {
		.two {
			grid-template-columns: 1fr;
		}
	}
	.pause.on {
		border-color: var(--accent);
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.pause .hint {
		margin: 0;
		font-size: 13px;
		color: var(--grey-2);
	}
	.pause .nl {
		align-self: end;
		min-height: 40px;
	}
</style>
