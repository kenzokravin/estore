<script lang="ts">
	let { class: cls = '', label = '' }: { class?: string; label?: string } = $props();
</script>

<svg
	class={cls}
	xmlns="http://www.w3.org/2000/svg"
	viewBox="0 0 18.1 18.7"
	fill="currentColor"
	role={label ? 'img' : 'presentation'}
	aria-label={label || undefined}
	aria-hidden={label ? undefined : 'true'}
>
	<path
		d="M7.25,18.7,8,11.25,2,15.65l-2-3.5,6.8-2.9L.05,6.45,1.9,3.1,8,7.45,7.2,0h3.85L10.2,7.45,16.25,3.1,18.1,6.4,11.3,9.3l6.8,2.9-1.85,3.4L10.2,11.25,11,18.7Z"
	/>
</svg>

<style>
	svg {
		display: inline-block;
		width: 1em;
		height: 1em;
		vertical-align: -0.125em;
	}
</style>
