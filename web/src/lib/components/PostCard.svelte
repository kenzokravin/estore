<script lang="ts">
	import type { PostSummary } from '$lib/types';
	let { post, large = false }: { post: PostSummary; large?: boolean } = $props();
	const date = $derived(
		new Date(post.published_at).toLocaleDateString('en-AU', { day: '2-digit', month: 'short', year: 'numeric' })
	);
</script>

<a class="post" class:large href="/journal/{post.slug}">
	<div class="media">
		{#if post.cover}
			<img src={post.cover.url} alt={post.cover.alt} width={post.cover.width} height={post.cover.height} loading="lazy" decoding="async" />
		{/if}
	</div>
	<p class="label"><time datetime={post.published_at}>{date}</time>{#if post.tags[0]}&nbsp;· {post.tags[0]}{/if}</p>
	<h3>{post.title}</h3>
	<p class="ex">{post.excerpt}</p>
</a>

<style>
	.post {
		display: block;
	}
	.media {
		aspect-ratio: 3 / 2;
		overflow: hidden;
		background: var(--grey-1);
		margin-bottom: 16px;
	}
	.large .media {
		aspect-ratio: 16 / 9;
	}
	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		transition: transform var(--dur-slow) var(--ease);
	}
	.post:hover img {
		transform: scale(1.02);
	}
	.label {
		margin-bottom: 8px;
	}
	h3 {
		margin-bottom: 8px;
	}
	.large h3 {
		font-size: clamp(28px, 3vw, 44px);
		line-height: 1;
	}
	.ex {
		color: var(--grey-2);
		font-size: 15px;
		margin: 0;
	}
</style>
