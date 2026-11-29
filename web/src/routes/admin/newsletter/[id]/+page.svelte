<script lang="ts">
	import { dt } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { adm, upload } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';

	let { data } = $props();

	type Block =
		| { type: 'heading'; text: string }
		| { type: 'text'; text: string }
		| { type: 'image'; url: string; alt: string; href?: string }
		| { type: 'product'; slug: string; title?: string; image?: string; price?: string }
		| { type: 'button'; text: string; url: string };
	type Campaign = {
		id?: string;
		subject: string;
		preheader: string;
		segment: string; // all | customers | operators | affiliates | rfm:<Segment>
		status: string;
		send_at: string | null;
		blocks: Block[];
	};

	const id = $derived(page.params.id ?? 'new');
	const isNew = $derived(id === 'new');
	let c = $state<Campaign | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let testTo = $state(untrack(() => data.me?.email ?? ''));
	let sendAt = $state('');
	let products = $state<{ id: string; slug: string; title: string }[]>([]);
	const locked = $derived(!!c && (c.status === 'sent' || c.status === 'sending'));

	$effect(() => {
		const cur = id;
		untrack(() => {
			if (cur === 'new') c = { subject: '', preheader: '', segment: 'all', status: 'draft', send_at: null, blocks: [{ type: 'heading', text: '' }, { type: 'text', text: '' }] };
			else
				load<Campaign>(`/campaigns/${cur}`, data.demo)
					.then((r) => (c = r))
					.catch((e) => (err = e.message));
			load<{ items: { id: string; slug: string; title: string }[] }>('/products', data.demo).then((r) => (products = r.items)).catch(() => {});
		});
	});

	const add = (t: Block['type']) => {
		const b: Block =
			t === 'heading' || t === 'text' ? { type: t, text: '' } : t === 'image' ? { type: 'image', url: '', alt: '' } : t === 'product' ? { type: 'product', slug: '' } : { type: 'button', text: 'Shop Now', url: 'https://southstar.com.au/shop' };
		c!.blocks.push(b);
	};
	const move = (i: number, d: -1 | 1) => {
		const b = c!.blocks;
		const j = i + d;
		if (j >= 0 && j < b.length) [b[i], b[j]] = [b[j], b[i]];
	};

	async function img(e: Event, b: Extract<Block, { type: 'image' }>) {
		const f = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!f) return;
		try {
			const r = await upload(f);
			b.url = r.url;
		} catch (x) {
			err = (x as Error).message;
		}
	}

	async function save(): Promise<string | null> {
		if (!c) return null;
		err = null;
		msg = null;
		try {
			if (isNew) {
				const r = await adm.post<{ id: string }>('/campaigns', c);
				goto(`/admin/newsletter/${r.id}`, { replaceState: true });
				msg = 'Saved';
				return r.id;
			}
			await adm.put(`/campaigns/${id}`, c);
			msg = 'Saved';
			return id;
		} catch (x) {
			err = (x as Error).message;
			return null;
		}
	}
	async function test() {
		const cid = await save();
		if (!cid) return;
		try {
			await adm.post(`/campaigns/${cid}/test`, { email: testTo });
			msg = `Test sent to ${testTo}`;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function send() {
		if (!c?.subject.trim()) {
			err = 'Subject is required.';
			return;
		}
		const when = sendAt ? new Date(sendAt) : null;
		if (!confirm(when ? `Schedule to “${c.segment}” for ${dt(when.toISOString())}?` : `Send now to “${c.segment}”? This can’t be undone.`)) return;
		const cid = await save();
		if (!cid) return;
		try {
			await adm.post(`/campaigns/${cid}/send`, { send_at: when?.toISOString() ?? null });
			c.status = when ? 'scheduled' : 'sending';
			msg = when ? 'Scheduled' : 'Sending…';
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label"><a href="/admin/newsletter">Newsletter</a> / {isNew ? 'New' : id}</p><h1>{c?.subject || 'New Campaign'}</h1></div>
		<div class="actions">
			{#if c}<span class="pill {c.status}">{c.status}</span>{/if}
			<button class="btn ghost a-btn" onclick={save} disabled={locked}>Save Draft</button>
		</div>
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	{#if c}
		<div class="cols">
			<div class="a-stack">
				<section class="a-card">
					<h2>Envelope</h2>
					<label class="field"><span>Subject</span><input bind:value={c.subject} disabled={locked} /><span class="counter" class:over={c.subject.length > 60}>{c.subject.length} / 60</span></label>
					<label class="field"><span>Preheader<Info term="preheader" /></span><input bind:value={c.preheader} disabled={locked} placeholder="Shown after the subject in inboxes" /></label>
					<label class="field">
						<span>Segment<Info term="nl_segment" /></span>
						<select bind:value={c.segment} disabled={locked}>
							<option value="all">All Subscribers</option>
							<option value="customers">Customers</option>
							<option value="operators">Commercial Operators</option>
							<option value="affiliates">Affiliates</option>
							<optgroup label="RFM Segments">
								{#each ['Champions', 'Loyal', 'Potential', 'New', 'At Risk', "Can't Lose", 'Lost'] as seg (seg)}<option value="rfm:{seg}">{seg}</option>{/each}
							</optgroup>
						</select>
					</label>
				</section>

				<section class="a-card">
					<h2>Content</h2>
					{#each c.blocks as b, i (i)}
						<div class="blk">
							<div class="bh">
								<span class="label">{b.type}</span>
								<span>
									<button type="button" onclick={() => move(i, -1)} aria-label="Up">↑</button>
									<button type="button" onclick={() => move(i, 1)} aria-label="Down">↓</button>
									<button type="button" onclick={() => c!.blocks.splice(i, 1)} aria-label="Delete">✕</button>
								</span>
							</div>
							{#if b.type === 'heading'}
								<input class="input" bind:value={b.text} placeholder="Heading" disabled={locked} />
							{:else if b.type === 'text'}
								<textarea class="input ta" bind:value={b.text} placeholder="Paragraph" disabled={locked}></textarea>
							{:else if b.type === 'image'}
								<div class="row">
									<input class="input" bind:value={b.url} placeholder="Image URL" disabled={locked} />
									<label class="btn ghost a-btn"><input type="file" accept="image/*" hidden onchange={(e) => img(e, b)} />Upload</label>
								</div>
								<input class="input" bind:value={b.alt} placeholder="Alt text" disabled={locked} />
								<input class="input" bind:value={b.href} placeholder="Link (optional)" disabled={locked} />
							{:else if b.type === 'product'}
								<select class="input" bind:value={b.slug} disabled={locked} onchange={() => (b.title = products.find((p) => p.slug === b.slug)?.title)}>
									<option value="">Choose a product…</option>
									{#each products as p (p.id)}<option value={p.slug}>{p.title}</option>{/each}
								</select>
							{:else if b.type === 'button'}
								<div class="row">
									<input class="input" bind:value={b.text} placeholder="Label" disabled={locked} />
									<input class="input" bind:value={b.url} placeholder="URL" disabled={locked} />
								</div>
							{/if}
						</div>
					{/each}
					{#if !locked}
						<div class="adds">
							{#each ['heading', 'text', 'image', 'product', 'button'] as const as t (t)}
								<button type="button" class="btn ghost a-btn" onclick={() => add(t)}>+ {t}</button>
							{/each}
						</div>
					{/if}
				</section>

				{#if !locked}
					<section class="a-card">
						<h2>Send</h2>
						<div class="row">
							<input class="input" type="email" bind:value={testTo} placeholder="test@example.com" />
							<button class="btn ghost a-btn" onclick={test} disabled={!testTo}>Send Test</button>
						</div>
						<label class="field"><span>Schedule (optional)</span><input type="datetime-local" bind:value={sendAt} /></label>
						<button class="btn" onclick={send}>{sendAt ? 'Schedule Campaign' : 'Send Now'}</button>
						<p class="hint">Unsubscribe link, physical address and List-Unsubscribe headers are added automatically. UTM tags<Info term="utm" /> are appended to links (utm_source=newsletter).</p>
					</section>
				{/if}
			</div>

			<aside class="preview" aria-label="Email preview">
				<p class="label">Preview</p>
				<div class="mail">
					<p class="pre">{c.preheader}</p>
					<div class="mh"><img src="/brand/logo_text_black.svg" alt="Southstar" height="12" /></div>
					{#each c.blocks as b, i (i)}
						{#if b.type === 'heading'}<h2>{b.text || 'Heading'}</h2>
						{:else if b.type === 'text'}<p>{b.text || 'Paragraph text…'}</p>
						{:else if b.type === 'image'}{#if b.url}<img src={b.url} alt={b.alt} />{:else}<div class="ph">Image</div>{/if}
						{:else if b.type === 'product'}<div class="prod"><div class="ph sm">Product</div><strong>{b.title ?? (b.slug || 'Choose a product')}</strong></div>
						{:else if b.type === 'button'}<p><span class="cta">{b.text}</span></p>{/if}
					{/each}
					<p class="foot">You’re receiving this because you joined the Southstar community. Unsubscribe · Southstar, Australia</p>
				</div>
			</aside>
		</div>
	{/if}
</div>

<style>
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 420px;
		gap: 20px;
		align-items: start;
	}
	.blk {
		border: 1px solid var(--grey-3);
		padding: 10px;
		display: grid;
		gap: 6px;
	}
	.bh {
		display: flex;
		justify-content: space-between;
	}
	.bh button {
		border: 0;
		background: none;
		cursor: pointer;
		padding: 0 4px;
	}
	.input {
		height: 38px;
	}
	.ta {
		height: 90px;
		padding: 10px;
	}
	.row {
		display: flex;
		gap: 6px;
		align-items: center;
	}
	.adds {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.preview {
		position: sticky;
		top: 20px;
	}
	.mail {
		background: var(--grey-1);
		padding: 20px;
		font-size: 14px;
	}
	.mail > * {
		background: var(--white);
		margin: 0;
		padding: 10px 20px;
	}
	.mail .pre {
		background: none;
		font-size: 11px;
		color: var(--grey-2);
		padding: 0 0 8px;
	}
	.mh {
		padding: 20px;
		border-bottom: 1px solid var(--grey-3);
	}
	.mh img {
		height: 12px;
		width: auto;
	}
	.mail h2 {
		font-size: 24px;
		padding-top: 20px;
	}
	.mail img {
		width: 100%;
		padding: 0;
	}
	.ph {
		height: 160px;
		background: var(--grey-3);
		display: grid;
		place-items: center;
		color: var(--grey-2);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
	}
	.ph.sm {
		height: 80px;
		width: 64px;
	}
	.prod {
		display: flex;
		gap: 12px;
		align-items: center;
	}
	.cta {
		display: inline-block;
		background: var(--ink);
		color: var(--white);
		padding: 12px 22px;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
	.foot {
		font-size: 10px;
		color: var(--grey-2);
		background: none !important;
		padding-top: 16px !important;
	}
	@media (max-width: 1100px) {
		.cols {
			grid-template-columns: 1fr;
		}
		.preview {
			position: static;
		}
	}
</style>
