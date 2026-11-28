// Formatting for the Data section. Money is AUD cents; bucket labels are Sydney wall time ("YYYY-MM-DDTHH:MM:SS").

export function fmtValue(v: number, unit: 'aud' | 'count'): string {
	if (unit === 'count') return Math.round(v).toLocaleString('en-AU');
	const d = v / 100;
	return (d < 0 ? '−$' : '$') + Math.abs(d).toLocaleString('en-AU', { minimumFractionDigits: Math.abs(d) >= 1000 ? 0 : 2, maximumFractionDigits: Math.abs(d) >= 1000 ? 0 : 2 });
}

export function fmtAxis(v: number, unit: 'aud' | 'count'): string {
	const d = unit === 'aud' ? v / 100 : v;
	const a = Math.abs(d);
	const s = a >= 1e6 ? `${+(a / 1e6).toFixed(1)}M` : a >= 1e3 ? `${+(a / 1e3).toFixed(1)}k` : `${+a.toFixed(unit === 'aud' && a < 10 ? 1 : 0)}`;
	return (d < 0 ? '−' : '') + (unit === 'aud' ? '$' : '') + s;
}

const MON = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const DOW = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

/** `long` = tooltip/table form. */
export function fmtBucket(t: string | undefined, grain: string, long = false): string {
	if (!t) return '';
	const [date, time = '00:00:00'] = t.split('T');
	const [y, m, d] = date.split('-').map(Number);
	const mon = MON[m - 1];
	if (grain === 'hour') {
		const h = Number(time.slice(0, 2));
		const hh = `${h % 12 || 12}${h < 12 ? 'am' : 'pm'}`;
		return long ? `${DOW[new Date(Date.UTC(y, m - 1, d)).getUTCDay()]} ${d} ${mon} · ${hh}` : h === 0 ? `${d} ${mon}` : hh;
	}
	if (grain === 'month') return long ? `${mon} ${y}` : m === 1 ? `${mon} ${String(y).slice(2)}` : mon;
	if (grain === 'week') return long ? `Week of ${d} ${mon} ${y}` : `${d} ${mon}`;
	return long ? `${DOW[new Date(Date.UTC(y, m - 1, d)).getUTCDay()]} ${d} ${mon} ${y}` : `${d} ${mon}`;
}

export function fmtDelta(p: number | null | undefined): string {
	if (p === null || p === undefined) return '—';
	return `${p > 0 ? '+' : ''}${p.toFixed(1)}%`;
}
