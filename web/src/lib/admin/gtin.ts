// GTIN-8/12/13/14 check (PLAN 39) — mirrors api/src/gtin.rs so the editor validates as you type.
// The api re-validates on save; this is only for instant feedback.

export type GtinCheck = { state: 'empty' | 'valid' | 'invalid' | 'typing'; message: string; normalized: string };

const KIND: Record<number, string> = { 8: 'GTIN-8 (EAN-8)', 12: 'GTIN-12 (UPC-A)', 13: 'GTIN-13 (EAN-13)', 14: 'GTIN-14' };

export function checkDigit(body: string): number {
	let sum = 0;
	for (let i = 0; i < body.length; i++) {
		const d = Number(body[body.length - 1 - i]);
		sum += i % 2 === 0 ? d * 3 : d;
	}
	return (10 - (sum % 10)) % 10;
}

export function gtinCheck(raw: string): GtinCheck {
	const s = raw.replace(/[\s-]/g, '');
	if (!s) return { state: 'empty', message: 'Not Set', normalized: '' };
	if (!/^\d+$/.test(s)) return { state: 'invalid', message: 'Digits only', normalized: s };
	if (s.length < 8 || (s.length > 8 && s.length < 12)) return { state: s.length < 12 ? 'typing' : 'invalid', message: `${s.length} digits — needs 8, 12, 13 or 14`, normalized: s };
	if (s.length > 14) return { state: 'invalid', message: 'Too long — max 14 digits', normalized: s };
	if (/^0+$/.test(s)) return { state: 'invalid', message: "Can't be all zeros", normalized: s };
	const ok = checkDigit(s.slice(0, -1)) === Number(s[s.length - 1]);
	return ok
		? { state: 'valid', message: `✓ ${KIND[s.length]}`, normalized: s }
		: { state: 'invalid', message: 'Check digit wrong — typo?', normalized: s };
}
