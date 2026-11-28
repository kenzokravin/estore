<script lang="ts" module>
	/** Regular n-point star polygon centred on (cx, cy). */
	function star(cx: number, cy: number, r: number, n = 5, inner = 0.42): string {
		const pts: string[] = [];
		for (let i = 0; i < n * 2; i++) {
			const rad = i % 2 ? r * inner : r;
			const a = (Math.PI / n) * i - Math.PI / 2;
			pts.push(`${(cx + rad * Math.cos(a)).toFixed(2)},${(cy + rad * Math.sin(a)).toFixed(2)}`);
		}
		return pts.join(' ');
	}

	// Southern Cross positions on a 16×12 field (AU: + epsilon).
	const CROSS_AU: [number, number, number][] = [
		[12, 9.9, 0.95],
		[9.9, 5.8, 0.9],
		[12, 2.1, 0.85],
		[14, 5, 0.85],
		[12.9, 6.9, 0.5]
	];
	const CROSS_NZ: [number, number, number][] = [
		[12, 9.9, 1],
		[9.9, 5.7, 0.95],
		[12, 2.1, 0.85],
		[14, 4.9, 0.8]
	];
	const EU_STARS = Array.from({ length: 12 }, (_, i) => {
		const a = (Math.PI / 6) * i;
		return star(8 + 3.6 * Math.sin(a), 6 - 3.6 * Math.cos(a), 0.62);
	});
	const SG_STARS = Array.from({ length: 5 }, (_, i) => {
		const a = ((Math.PI * 2) / 5) * i;
		return star(5.3 + 1.05 * Math.sin(a), 3 - 1.05 * Math.cos(a), 0.34);
	});
	// Maple leaf, symmetrical about x = 8.
	const LEAF_R = [
		[8, 2.3], [8.65, 3.55], [9.45, 3.15], [9.15, 5.1], [10.4, 4.15], [10.7, 4.85], [11.75, 4.65],
		[11.35, 6], [11.75, 6.3], [9.85, 7.75], [10.05, 8.35], [8.25, 8.15], [8.25, 9.7]
	];
	const LEAF = [...LEAF_R, ...LEAF_R.slice(1).reverse().map(([x, y]) => [16 - x, y])]
		.map(([x, y]) => `${x},${y}`)
		.join(' ');
	const US_STARS = Array.from({ length: 20 }, (_, i) => {
		const row = Math.floor(i / 5);
		const col = i % 5;
		return [0.75 + col * 1.25 + (row % 2) * 0.62, 0.8 + row * 1.5] as const;
	}).filter(([x]) => x < 6.4);
	// Philippines: sun rays (8) around (3.6, 6) and three stars at the triangle's corners.
	const PH_RAYS = Array.from({ length: 8 }, (_, i) => (360 / 8) * i);
	const PH_STARS = [star(1.2, 1.6, 0.62), star(1.2, 10.4, 0.62), star(8.9, 6, 0.62)];
	// Taiwan: 12-ray white sun in the blue canton.
	const TW_SUN = star(4, 3, 2.15, 12, 0.6);
	// Malaysia: 14-point federal star.
	const MY_STAR = star(6.15, 3.43, 1.45, 14, 0.45);
</script>

<script lang="ts">
	import type { Currency } from '$lib/currency';

	let { currency, label }: { currency: Currency | string; label?: string } = $props();
	const uid = $props.id();
</script>

<!-- Inline SVG flags (Windows doesn't render regional-indicator emoji). 16×12, 1px subtle keyline. -->
<svg
	class="flag"
	width="16"
	height="12"
	viewBox="0 0 16 12"
	role={label ? 'img' : undefined}
	aria-label={label}
	aria-hidden={label ? undefined : 'true'}
	focusable="false"
>
	{#snippet jack(w: number, h: number)}
		<!-- Union Jack in a w×h box at the origin (2:1 artwork, centred + cropped). -->
		<svg x="0" y="0" width={w} height={h} viewBox="0 0 60 30" preserveAspectRatio="xMidYMid slice" overflow="hidden">
			<rect width="60" height="30" fill="#012169" />
			<path d="M0,0 L60,30 M60,0 L0,30" stroke="#fff" stroke-width="6" />
			<clipPath id="{uid}-t"><path d="M30,15 h30 v15 z v15 h-30 z h-30 v-15 z v-15 h30 z" /></clipPath>
			<path d="M0,0 L60,30 M60,0 L0,30" clip-path="url(#{uid}-t)" stroke="#C8102E" stroke-width="4" />
			<path d="M30,0 V30 M0,15 H60" stroke="#fff" stroke-width="10" />
			<path d="M30,0 V30 M0,15 H60" stroke="#C8102E" stroke-width="6" />
		</svg>
	{/snippet}

	{#if currency === 'AUD'}
		<rect width="16" height="12" fill="#012169" />
		{@render jack(8, 6)}
		<polygon points={star(4, 9.1, 1.6, 7, 0.45)} fill="#fff" />
		{#each CROSS_AU as [x, y, r] (x + y)}<polygon points={star(x, y, r, 7, 0.45)} fill="#fff" />{/each}
	{:else if currency === 'NZD'}
		<rect width="16" height="12" fill="#012169" />
		{@render jack(8, 6)}
		{#each CROSS_NZ as [x, y, r] (x + y)}
			<polygon points={star(x, y, r)} fill="#C8102E" stroke="#fff" stroke-width="0.35" stroke-linejoin="round" />
		{/each}
	{:else if currency === 'JPY'}
		<rect width="16" height="12" fill="#fff" />
		<circle cx="8" cy="6" r="3.6" fill="#BC002D" />
	{:else if currency === 'SGD'}
		<rect width="16" height="6" fill="#EF3340" />
		<rect y="6" width="16" height="6" fill="#fff" />
		<circle cx="3.6" cy="3" r="2.15" fill="#fff" />
		<circle cx="4.45" cy="3" r="2" fill="#EF3340" />
		{#each SG_STARS as pts (pts)}<polygon points={pts} fill="#fff" />{/each}
	{:else if currency === 'HKD'}
		<rect width="16" height="12" fill="#DE2910" />
		{#each [0, 72, 144, 216, 288] as a (a)}
			<path d="M8,6 C6.4,4.9 6.6,2.6 8.4,2.1 C8.1,3.3 9.2,4.2 8,6 Z" fill="#fff" transform="rotate({a} 8 6)" />
		{/each}
	{:else if currency === 'KRW'}
		<rect width="16" height="12" fill="#fff" />
		<g transform="rotate(33.7 8 6)">
			<path d="M5,6 A3,3 0 0 1 11,6 A1.5,1.5 0 0 1 8,6 A1.5,1.5 0 0 0 5,6 Z" fill="#CD2E3A" />
			<path d="M5,6 A3,3 0 0 0 11,6 A1.5,1.5 0 0 0 8,6 A1.5,1.5 0 0 1 5,6 Z" fill="#0047A0" />
		</g>
		<g stroke="#000" stroke-width="0.45">
			<g transform="rotate(-56.3 2.9 2.6)"><path d="M1.9,2 H3.9 M1.9,2.6 H3.9 M1.9,3.2 H3.9" /></g>
			<g transform="rotate(56.3 13.1 2.6)"><path d="M12.1,2 H14.1 M12.1,2.6 H12.95 M13.25,2.6 H14.1 M12.1,3.2 H14.1" /></g>
			<g transform="rotate(56.3 2.9 9.4)"><path d="M1.9,8.8 H3.9 M1.9,9.4 H2.75 M3.05,9.4 H3.9 M1.9,10 H3.9" /></g>
			<g transform="rotate(-56.3 13.1 9.4)"><path d="M12.1,8.8 H12.95 M13.25,8.8 H14.1 M12.1,9.4 H12.95 M13.25,9.4 H14.1 M12.1,10 H12.95 M13.25,10 H14.1" /></g>
		</g>
	{:else if currency === 'EUR'}
		<rect width="16" height="12" fill="#003399" />
		{#each EU_STARS as pts (pts)}<polygon points={pts} fill="#FFCC00" />{/each}
	{:else if currency === 'USD'}
		<rect width="16" height="12" fill="#B22234" />
		{#each [1, 3, 5, 7, 9, 11] as i (i)}<rect y={(i * 12) / 13} width="16" height={12 / 13} fill="#fff" />{/each}
		<rect width="6.4" height={(7 * 12) / 13} fill="#3C3B6E" />
		{#each US_STARS as [x, y] (x * 100 + y)}<circle cx={x} cy={y} r="0.28" fill="#fff" />{/each}
	{:else if currency === 'CAD'}
		<rect width="16" height="12" fill="#D80621" />
		<rect x="4" width="8" height="12" fill="#fff" />
		<polygon points={LEAF} fill="#D80621" />
	{:else if currency === 'GBP'}
		{@render jack(16, 12)}
	{:else if currency === 'THB'}
		<rect width="16" height="12" fill="#A51931" />
		<rect y="2" width="16" height="8" fill="#F4F5F8" />
		<rect y="4" width="16" height="4" fill="#2D2A4A" />
	{:else if currency === 'MYR'}
		<rect width="16" height="12" fill="#fff" />
		{#each Array.from({ length: 7 }, (_, i) => i * 2) as i (i)}<rect y={(i * 12) / 14} width="16" height={12 / 14} fill="#CC0001" />{/each}
		<rect width="8" height={(8 * 12) / 14} fill="#010066" />
		<circle cx="3.25" cy="3.43" r="2.35" fill="#FFCC00" />
		<circle cx="3.85" cy="3.43" r="1.95" fill="#010066" />
		<polygon points={MY_STAR} fill="#FFCC00" />
	{:else if currency === 'IDR'}
		<rect width="16" height="6" fill="#CE1126" />
		<rect y="6" width="16" height="6" fill="#fff" />
	{:else if currency === 'PHP'}
		<rect width="16" height="6" fill="#0038A8" />
		<rect y="6" width="16" height="6" fill="#CE1126" />
		<polygon points="0,0 10.39,6 0,12" fill="#fff" />
		<g fill="#FCD116">
			{#each PH_RAYS as a (a)}<path d="M3.6,6 L3.35,3.9 L3.6,3.55 L3.85,3.9 Z" transform="rotate({a} 3.6 6)" />{/each}
			<circle cx="3.6" cy="6" r="1.05" />
			{#each PH_STARS as pts (pts)}<polygon points={pts} />{/each}
		</g>
	{:else if currency === 'TWD'}
		<rect width="16" height="12" fill="#FE0000" />
		<rect width="8" height="6" fill="#000095" />
		<polygon points={TW_SUN} fill="#fff" />
		<circle cx="4" cy="3" r="1.2" fill="#000095" />
		<circle cx="4" cy="3" r="1" fill="#fff" />
	{:else}
		<rect width="16" height="12" fill="#d9d9d5" />
	{/if}
	<rect x="0.5" y="0.5" width="15" height="11" fill="none" stroke="#0a0a0a" stroke-opacity="0.16" />
</svg>

<style>
	.flag {
		display: block;
		flex: none;
		width: 16px;
		height: 12px;
	}
</style>
