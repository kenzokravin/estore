<script lang="ts">
	type Name = 'search' | 'bag' | 'bag-plus' | 'user' | 'menu' | 'close' | 'arrow' | 'instagram' | 'youtube' | 'facebook' | 'tiktok' | 'plus' | 'minus';
	let { name, size = 20 }: { name: Name; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
	{#if name === 'search'}
		<circle cx="11" cy="11" r="6.5" /><path d="M16 16l4.5 4.5" />
	{:else if name === 'bag'}
		<path d="M5 8h14l-1 12H6L5 8z" /><path d="M9 8V6a3 3 0 016 0v2" />
	{:else if name === 'bag-plus'}
		<path d="M5 8h14l-1 12H6L5 8z" /><path d="M9 8V6a3 3 0 016 0v2" /><path d="M12 11.5v5M9.5 14h5" />
	{:else if name === 'user'}
		<circle cx="12" cy="8.5" r="3.5" /><path d="M5 20c1.2-3.5 3.8-5 7-5s5.8 1.5 7 5" />
	{:else if name === 'menu'}
		<path d="M3 8h18M3 16h18" />
	{:else if name === 'close'}
		<path d="M5 5l14 14M19 5L5 19" />
	{:else if name === 'arrow'}
		<path d="M4 12h15M14 7l5 5-5 5" />
	{:else if name === 'plus'}
		<path d="M12 5v14M5 12h14" />
	{:else if name === 'minus'}
		<path d="M5 12h14" />
	{:else if name === 'instagram'}
		<rect x="3.5" y="3.5" width="17" height="17" rx="4.5" /><circle cx="12" cy="12" r="4" /><circle cx="17.2" cy="6.8" r=".6" fill="currentColor" />
	{:else if name === 'youtube'}
		<rect x="2.5" y="5.5" width="19" height="13" rx="3.5" /><path d="M10 9.2v5.6l4.8-2.8z" fill="currentColor" />
	{:else if name === 'facebook'}
		<path d="M14 21v-8h2.7l.4-3.2H14V7.9c0-.9.3-1.6 1.6-1.6h1.6V3.5c-.3 0-1.3-.1-2.4-.1-2.4 0-4 1.4-4 4.1v2.3H8.2V13h2.6v8" />
	{:else if name === 'tiktok'}
		<path d="M14.5 3v11.5a3.5 3.5 0 11-3.5-3.5" /><path d="M14.5 3c.4 2.6 2.1 4.3 4.8 4.6" />
	{/if}
</svg>
