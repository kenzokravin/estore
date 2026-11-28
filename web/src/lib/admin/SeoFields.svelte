<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	let {
		seo = $bindable({ title: '', description: '', og_image: null }),
		fallbackTitle = ''
	}: { seo: { title: string; description: string; og_image: string | null }; fallbackTitle?: string } = $props();
</script>

<section class="a-card">
	<h2>SEO</h2>
	<label class="field">
		<span>SEO Title<Info term="seo_title" /></span>
		<input bind:value={seo.title} placeholder={fallbackTitle} />
		<span class="counter" class:over={(seo.title || fallbackTitle).length > 60}>{(seo.title || fallbackTitle).length} / 60</span>
	</label>
	<label class="field">
		<span>Meta Description<Info term="meta_description" /></span>
		<textarea bind:value={seo.description} rows="3" style="min-height:80px"></textarea>
		<span class="counter" class:over={seo.description.length > 160}>{seo.description.length} / 160</span>
	</label>
	<label class="field">
		<span>OG Image URL<Info term="og_image" /></span>
		<input bind:value={seo.og_image} placeholder="Auto from cover / first image" />
	</label>
	<div class="preview" aria-label="Search preview">
		<p class="t">{seo.title || fallbackTitle || 'Untitled'} | Southstar</p>
		<p class="d">{seo.description || 'No description — search engines will pick text from the page.'}</p>
	</div>
</section>

<style>
	.preview {
		padding: 12px;
		background: var(--grey-1);
	}
	.preview p {
		margin: 0;
	}
	.t {
		color: #1a0dab;
		font-size: 16px;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.d {
		font-size: 13px;
		color: #4d5156;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
</style>
