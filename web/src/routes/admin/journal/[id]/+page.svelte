<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { adm, upload } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import RichText from '$lib/admin/RichText.svelte';
	import SeoFields from '$lib/admin/SeoFields.svelte';
	import History from '$lib/admin/History.svelte';
	import type { Image } from '$lib/types';

	let { data } = $props();

	type PostIn = {
		id?: string;
		slug: string;
		title: string;
		excerpt: string;
		body_html: string;
		body_json: unknown;
		cover: Image | null;
		tags: string[];
		author: string;
		status: 'draft' | 'published' | 'scheduled' | 'archived';
		publish_at: string | null;
		seo: { title: string; description: string; og_image: string | null };
	};

	const id = $derived(page.params.id ?? 'new');
	const isNew = $derived(id === 'new');
	let p = $state<PostIn | null>(null);
	let err = $state<string | null>(null);
	let saved = $state<string | null>(null);
	let saving = $state(false);

	$effect(() => {
		const cur = id;
		untrack(() => {
			err = null;
			if (cur === 'new') {
				p = { slug: '', title: '', excerpt: '', body_html: '', body_json: null, cover: null, tags: [], author: 'Southstar', status: 'draft', publish_at: null, seo: { title: '', description: '', og_image: null } };
			} else {
				load<PostIn>(`/posts/${cur}`, data.demo)
					.then((r) => (p = r))
					.catch((e) => (err = e.message));
			}
		});
	});

	const future = $derived(!!p?.publish_at && new Date(p.publish_at) > new Date());
	const STATUSES: { value: PostIn['status']; label: string }[] = [
		{ value: 'draft', label: 'Draft' },
		{ value: 'published', label: 'Published' },
		{ value: 'scheduled', label: 'Scheduled' },
		{ value: 'archived', label: 'Archived' }
	];

	const slugify = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
	// datetime-local wants local "YYYY-MM-DDTHH:mm"
	const toLocal = (iso: string | null) => (iso ? new Date(new Date(iso).getTime() - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 16) : '');

	async function onCover(e: Event) {
		const f = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!f || !p) return;
		try {
			const img = await upload(f);
			p.cover = { ...img, alt: img.alt || p.title };
		} catch (x) {
			err = (x as Error).message;
		}
	}

	async function save(status?: PostIn['status']) {
		if (!p) return;
		if (status) p.status = status;
		if (p.status === 'scheduled' && !p.publish_at) {
			err = 'Pick a publish date to schedule.';
			return;
		}
		if (p.status === 'archived' && (!p.publish_at || new Date(p.publish_at) > new Date())) {
			err = 'Only posts with a past publish date can be archived.';
			return;
		}
		if (p.cover && !p.cover.alt.trim()) {
			err = 'Cover image needs alt text.';
			return;
		}
		saving = true;
		err = null;
		saved = null;
		try {
			const body = { ...p, slug: p.slug || slugify(p.title) };
			const r = isNew ? await adm.post<{ id: string }>('/posts', body) : await adm.put<{ id: string }>(`/posts/${id}`, body);
			saved = { published: 'Published', scheduled: 'Scheduled', archived: 'Saved — archived (still live at its URL)', draft: 'Draft saved' }[p.status];
			if (isNew && r?.id) goto(`/admin/journal/${r.id}`, { replaceState: true });
		} catch (x) {
			err = (x as Error).message;
		} finally {
			saving = false;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div>
			<p class="label"><a href="/admin/journal">Journal</a> / {isNew ? 'New' : id}</p>
			<h1>{p?.title || 'New Post'}</h1>
		</div>
		<div class="actions">
			<button class="btn ghost a-btn" disabled={saving} onclick={() => save('draft')}>Save Draft</button>
			{#if p?.status === 'archived'}
				<button class="btn a-btn" disabled={saving} onclick={() => save('archived')}>Save</button>
			{:else}
				<button class="btn a-btn" disabled={saving} onclick={() => save(future ? 'scheduled' : 'published')}>{future ? 'Schedule' : 'Publish'}</button>
			{/if}
		</div>
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if saved}<p class="notice ok" role="status">{saved}</p>{/if}

	{#if p}
		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<label class="field"><span>Title</span><input class="big" bind:value={p.title} /></label>
					<label class="field"><span>Excerpt</span><textarea bind:value={p.excerpt} style="min-height:70px"></textarea></label>
					<div class="field"><span>Body</span><RichText bind:html={p.body_html} bind:json={p.body_json} /></div>
				</section>
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Publishing</h2>
					<label class="field">
						<span>Status<Info term="archived_post" /></span>
						<select bind:value={p.status}>
							{#each STATUSES as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
						</select>
					</label>
					{#if p.status === 'archived'}
						<p class="hint">Stays live at <a href="/journal/{p.slug || slugify(p.title)}" target="_blank" rel="noopener">/journal/{p.slug || slugify(p.title)}</a> with an “archived” note; leaves the main Journal list, home page and RSS.</p>
					{/if}
					<label class="field">
						<span>Publish At (leave empty for now)</span>
						<input type="datetime-local" value={toLocal(p.publish_at)} onchange={(e) => (p!.publish_at = e.currentTarget.value ? new Date(e.currentTarget.value).toISOString() : null)} />
					</label>
					<label class="field"><span>Slug<Info term="slug" /></span><input bind:value={p.slug} placeholder={slugify(p.title)} /></label>
					<label class="field"><span>Author</span><input bind:value={p.author} /></label>
					<label class="field">
						<span>Tags (comma separated)</span>
						<input value={p.tags.join(', ')} onchange={(e) => (p!.tags = e.currentTarget.value.split(',').map((t) => t.trim()).filter(Boolean))} />
					</label>
				</section>
				<section class="a-card">
					<h2>Cover Image</h2>
					{#if p.cover}
						<img class="cover" src={p.cover.url} alt="" />
						<input class="input" bind:value={p.cover.alt} placeholder="Alt text (required)" />
						<button class="btn ghost a-btn" onclick={() => (p!.cover = null)}>Remove</button>
					{/if}
					<label class="btn ghost a-btn up">
						<input type="file" accept="image/*" hidden onchange={onCover} />
						{p.cover ? 'Replace' : 'Upload'}
					</label>
				</section>
				<SeoFields bind:seo={p.seo} fallbackTitle={p.title} />
				{#if !isNew}<History entityType="post" entityId={id} demo={data.demo} />{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	.big {
		font-family: var(--font-head);
		font-size: 22px !important;
		font-weight: 600;
	}
	.cover {
		width: 100%;
		aspect-ratio: 3/2;
		object-fit: cover;
	}
	.up {
		cursor: pointer;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: -4px 0 12px;
	}
	.hint a {
		text-decoration: underline;
	}
	p {
		margin: 0;
	}
</style>
