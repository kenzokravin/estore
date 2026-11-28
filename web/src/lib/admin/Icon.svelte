<script lang="ts">
	import { ICONS, type IconName } from './icons';

	let { name, size = 16, label }: { name: IconName; size?: number; label?: string } = $props();
</script>

<svg
	class="ico"
	width={size}
	height={size}
	viewBox="0 0 16 16"
	fill="none"
	stroke="currentColor"
	stroke-width="1.5"
	stroke-linecap="round"
	stroke-linejoin="round"
	role={label ? 'img' : undefined}
	aria-label={label}
	aria-hidden={label ? undefined : 'true'}
	focusable="false"><path d={ICONS[name]} /></svg
>

<style>
	.ico {
		flex: none;
		display: block;
	}
</style>
