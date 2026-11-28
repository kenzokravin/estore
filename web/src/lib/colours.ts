// Swatch fills for colour option values. Unknown names fall back to a neutral tile.
const SWATCH: Record<string, string> = {
	white: '#ffffff',
	salt: '#ecebe4',
	navy: '#1b2a41',
	ocean: '#2d6e8e',
	black: '#0a0a0a',
	ink: '#0a0a0a',
	slate: '#6b7682',
	'signal orange': '#ff4f1f',
	'star print': 'repeating-linear-gradient(135deg, #1b2a41 0 3px, #ffffff 3px 6px)',
	'sky stripe': 'repeating-linear-gradient(90deg, #8fb8de 0 3px, #ffffff 3px 6px)',
	'blue stripe': 'repeating-linear-gradient(90deg, #5b86c5 0 3px, #ffffff 3px 6px)'
};

export const swatch = (name: string) => SWATCH[name.trim().toLowerCase()] ?? '#d9d9d5';

/** Light swatches need a visible edge on white. */
export const isLight = (name: string) => ['white', 'salt'].includes(name.trim().toLowerCase());

export const isColourOption = (name: string) => /^colou?r$/i.test(name.trim());
