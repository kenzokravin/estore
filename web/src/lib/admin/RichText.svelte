<script lang="ts">
	import { onMount, onDestroy } from 'svelte';
	import type { Editor } from '@tiptap/core';
	import { upload } from './api';

	let {
		html = $bindable(''),
		json = $bindable<unknown>(null),
		placeholder = 'Start writing…'
	}: { html?: string; json?: unknown; placeholder?: string } = $props();

	let el = $state<HTMLDivElement | null>(null);
	let editor = $state<Editor | null>(null);
	let tick = $state(0); // bump to refresh toolbar active states
	let fileInput = $state<HTMLInputElement | null>(null);
	let uploadErr = $state<string | null>(null);

	onMount(async () => {
		const [{ Editor }, { default: StarterKit }, { default: Image }, { default: Link }, { default: Youtube }] = await Promise.all([
			import('@tiptap/core'),
			import('@tiptap/starter-kit'),
			import('@tiptap/extension-image'),
			import('@tiptap/extension-link'),
			import('@tiptap/extension-youtube')
		]);
		editor = new Editor({
			element: el!,
			extensions: [
				StarterKit.configure({ heading: { levels: [2, 3] } }),
				Image.configure({ HTMLAttributes: { loading: 'lazy' } }),
				Link.configure({ openOnClick: false, HTMLAttributes: { rel: 'noopener' } }),
				Youtube.configure({ nocookie: true, width: 640, height: 360 })
			],
			content: (json as object | null) ?? html ?? '',
			editorProps: { attributes: { class: 'prose rt-body', 'data-placeholder': placeholder } },
			onUpdate: ({ editor: e }) => {
				html = e.getHTML();
				json = e.getJSON();
			},
			onTransaction: () => tick++
		});
	});
	onDestroy(() => editor?.destroy());

	const is = (name: string, attrs?: Record<string, unknown>) => (void tick, editor?.isActive(name, attrs) ?? false);
	const chain = () => editor!.chain().focus();

	function link() {
		const prev = editor?.getAttributes('link').href ?? '';
		const url = prompt('Link URL', prev);
		if (url === null) return;
		if (!url) chain().unsetLink().run();
		else chain().extendMarkRange('link').setLink({ href: url }).run();
	}
	function youtube() {
		const url = prompt('YouTube URL');
		if (url) editor?.commands.setYoutubeVideo({ src: url });
	}
	function product() {
		const slug = prompt('Product slug (e.g. offshore-fishing-shirt)');
		// Rendered as a product card by the api when it sanitises/renders HTML.
		if (slug) chain().insertContent(`<p>[[product:${slug.trim()}]]</p>`).run();
	}
	async function onFile(e: Event) {
		const f = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!f) return;
		uploadErr = null;
		const alt = prompt('Alt text (required for SEO + accessibility)');
		if (!alt) {
			uploadErr = 'Image not added — alt text is required.';
			return;
		}
		try {
			const img = await upload(f);
			chain().setImage({ src: img.url, alt }).run();
		} catch (x) {
			uploadErr = (x as Error).message;
		} finally {
			if (fileInput) fileInput.value = '';
		}
	}
</script>

<div class="rt">
	<div class="bar" role="toolbar" aria-label="Formatting">
		<button type="button" class:on={is('heading', { level: 2 })} onclick={() => chain().toggleHeading({ level: 2 }).run()}>H2</button>
		<button type="button" class:on={is('heading', { level: 3 })} onclick={() => chain().toggleHeading({ level: 3 }).run()}>H3</button>
		<button type="button" class:on={is('bold')} onclick={() => chain().toggleBold().run()}><b>B</b></button>
		<button type="button" class:on={is('italic')} onclick={() => chain().toggleItalic().run()}><i>I</i></button>
		<span class="sep"></span>
		<button type="button" class:on={is('bulletList')} onclick={() => chain().toggleBulletList().run()}>• List</button>
		<button type="button" class:on={is('orderedList')} onclick={() => chain().toggleOrderedList().run()}>1. List</button>
		<button type="button" class:on={is('blockquote')} onclick={() => chain().toggleBlockquote().run()}>Quote</button>
		<span class="sep"></span>
		<button type="button" class:on={is('link')} onclick={link}>Link</button>
		<button type="button" onclick={() => fileInput?.click()}>Image</button>
		<button type="button" onclick={youtube}>YouTube</button>
		<button type="button" onclick={product}>Product</button>
		<span class="sep"></span>
		<button type="button" onclick={() => chain().undo().run()} aria-label="Undo">↶</button>
		<button type="button" onclick={() => chain().redo().run()} aria-label="Redo">↷</button>
		<input bind:this={fileInput} type="file" accept="image/*" hidden onchange={onFile} />
	</div>
	<div bind:this={el} class="area"></div>
	{#if uploadErr}<p class="notice err">{uploadErr}</p>{/if}
</div>

<style>
	.rt {
		border: 1px solid var(--grey-3);
	}
	.bar {
		display: flex;
		flex-wrap: wrap;
		gap: 2px;
		padding: 6px;
		border-bottom: 1px solid var(--grey-3);
		background: var(--grey-1);
		position: sticky;
		top: 0;
		z-index: 2;
	}
	.bar button {
		height: 30px;
		padding: 0 10px;
		border: 1px solid transparent;
		background: transparent;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		cursor: pointer;
	}
	.bar button:hover {
		border-color: var(--grey-3);
		background: var(--white);
	}
	.bar button.on {
		background: var(--ink);
		color: var(--white);
	}
	.sep {
		width: 1px;
		background: var(--grey-3);
		margin: 4px 4px;
	}
	.area :global(.rt-body) {
		min-height: 280px;
		padding: 16px 20px;
		outline: none;
		max-width: none;
		font-size: 16px;
	}
	.area :global(.rt-body p.is-editor-empty:first-child::before) {
		content: attr(data-placeholder);
		color: var(--grey-2);
		float: left;
		height: 0;
		pointer-events: none;
	}
	.area :global(img.ProseMirror-selectednode) {
		outline: 2px solid var(--accent);
	}
</style>
