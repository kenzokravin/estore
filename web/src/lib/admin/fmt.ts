import { formatMoney } from '$lib/currency';

/** AUD cents → "$1,234.56". Negative shown with a leading minus. */
export const aud = (c: number | null | undefined) => (c == null ? '—' : (c < 0 ? '−' : '') + formatMoney(Math.abs(c), 'AUD'));
export const pct = (n: number | null | undefined, dp = 1) => (n == null ? '—' : `${n.toFixed(dp)}%`);
export const num = (n: number | null | undefined) => (n == null ? '—' : n.toLocaleString('en-AU'));
export const dollars = (c: number | null | undefined) => (c == null ? '' : (c / 100).toFixed(2));
export const cents = (v: string) => (v.trim() === '' ? null : Math.round(Number(v) * 100));
export const date = (iso: string | null | undefined) => (iso ? new Date(iso).toLocaleDateString('en-AU', { timeZone: 'Australia/Sydney' }) : '—');
export const dt = (iso: string | null | undefined) =>
	iso ? new Date(iso).toLocaleString('en-AU', { timeZone: 'Australia/Sydney', dateStyle: 'medium', timeStyle: 'short' }) : '—';
/** Change vs prior as % (null if no prior). */
export const delta = (cur: number, prior: number | null | undefined) => (prior ? ((cur - prior) / Math.abs(prior)) * 100 : null);

/** datetime-local value (Sydney wall time) ⇄ ISO. Sydney offset resolved via Intl so AEST/AEDT is right. */
function sydOffsetMinutes(at: Date): number {
	const p = new Intl.DateTimeFormat('en-AU', { timeZone: 'Australia/Sydney', timeZoneName: 'longOffset' }).formatToParts(at);
	const tz = p.find((x) => x.type === 'timeZoneName')?.value ?? 'GMT+10:00';
	const m = tz.match(/GMT([+-])(\d{2}):?(\d{2})?/);
	return m ? (m[1] === '-' ? -1 : 1) * (Number(m[2]) * 60 + Number(m[3] ?? 0)) : 600;
}
export function sydToIso(local: string): string | null {
	if (!local) return null;
	const guess = new Date(`${local}:00Z`);
	return new Date(guess.getTime() - sydOffsetMinutes(guess) * 60000).toISOString();
}
export function isoToSyd(iso: string | null): string {
	if (!iso) return '';
	const d = new Date(iso);
	return new Date(d.getTime() + sydOffsetMinutes(d) * 60000).toISOString().slice(0, 16);
}
export const sydZone = (iso: string | null) => {
	const d = iso ? new Date(iso) : new Date();
	return sydOffsetMinutes(d) === 660 ? 'AEDT' : 'AEST';
};
