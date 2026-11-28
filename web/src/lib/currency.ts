import type { Money } from './types';

export const CURRENCIES = ['AUD', 'NZD', 'JPY', 'SGD', 'HKD', 'KRW', 'EUR', 'USD', 'CAD', 'GBP', 'THB', 'MYR', 'IDR', 'PHP', 'TWD'] as const;
export type Currency = (typeof CURRENCIES)[number];

export const CURRENCY_NAMES: Record<Currency, string> = {
	AUD: 'Australian Dollar',
	NZD: 'New Zealand Dollar',
	JPY: 'Japanese Yen',
	SGD: 'Singapore Dollar',
	HKD: 'Hong Kong Dollar',
	KRW: 'South Korean Won',
	EUR: 'Euro',
	USD: 'US Dollar',
	CAD: 'Canadian Dollar',
	GBP: 'British Pound',
	THB: 'Thai Baht',
	MYR: 'Malaysian Ringgit',
	IDR: 'Indonesian Rupiah',
	PHP: 'Philippine Peso',
	TWD: 'New Taiwan Dollar'
};
export const DEFAULT_CURRENCY: Currency = 'AUD';

const ZERO_DECIMAL = new Set(['JPY', 'KRW']);
/** Stripe charges these in whole units although they have 2 decimals in the API (PLAN 50). */
export const WHOLE_UNITS = new Set(['IDR', 'TWD']);
/** Minor units per major unit (JPY/KRW have none). */
export const minorPerMajor = (currency: string) => (ZERO_DECIMAL.has(currency) ? 1 : 100);

export function isCurrency(c: string | null | undefined): c is Currency {
	return !!c && (CURRENCIES as readonly string[]).includes(c.toUpperCase());
}

/** Region → currency for Accept-Language defaulting. */
const REGION: Record<string, Currency> = {
	AU: 'AUD', NZ: 'NZD', JP: 'JPY', SG: 'SGD', HK: 'HKD', KR: 'KRW', US: 'USD', CA: 'CAD', GB: 'GBP', UK: 'GBP',
	IE: 'EUR', DE: 'EUR', FR: 'EUR', ES: 'EUR', IT: 'EUR', NL: 'EUR', BE: 'EUR', AT: 'EUR', PT: 'EUR', FI: 'EUR',
	TH: 'THB', MY: 'MYR', ID: 'IDR', PH: 'PHP', TW: 'TWD'
};
const LANG: Record<string, Currency> = { ja: 'JPY', ko: 'KRW', th: 'THB', ms: 'MYR', id: 'IDR', fil: 'PHP', tl: 'PHP' };

export function currencyFromAcceptLanguage(header: string | null): Currency {
	if (!header) return DEFAULT_CURRENCY;
	for (const part of header.split(',')) {
		const tag = part.split(';')[0].trim();
		const [lang, region] = tag.split('-');
		if (region && REGION[region.toUpperCase()]) return REGION[region.toUpperCase()];
		if (lang && LANG[lang.toLowerCase()]) return LANG[lang.toLowerCase()];
	}
	return DEFAULT_CURRENCY;
}

const group = (n: number, sep = ',') => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, sep);

/** APAC formats match the api (money.rs): ฿1,290 · RM 189 · Rp 1.290.000 · ₱3,490 · NT$2,690. */
const APAC: Record<string, { sym: string; sep?: string; whole?: boolean }> = {
	THB: { sym: '฿' },
	MYR: { sym: 'RM ' },
	PHP: { sym: '₱' },
	IDR: { sym: 'Rp ', sep: '.', whole: true },
	TWD: { sym: 'NT$', whole: true }
};

export function formatMoney(amount: number, currency: string): string {
	const apac = APAC[currency];
	if (apac) {
		const neg = amount < 0 ? '-' : '';
		const abs = Math.abs(Math.round(amount));
		if (apac.whole || abs % 100 === 0) return `${neg}${apac.sym}${group(Math.round(abs / 100), apac.sep)}`;
		return `${neg}${apac.sym}${group(Math.floor(abs / 100))}.${String(abs % 100).padStart(2, '0')}`;
	}
	const minor = ZERO_DECIMAL.has(currency) ? 1 : 100;
	return new Intl.NumberFormat('en-AU', {
		style: 'currency',
		currency,
		currencyDisplay: 'narrowSymbol',
		minimumFractionDigits: minor === 1 ? 0 : 2
	}).format(amount / minor);
}

export function money(amount: number, currency: string): Money {
	return { amount, currency, formatted: formatMoney(amount, currency) };
}

// Approximate rates used only by the offline fallback. Real FX comes from the api.
const FALLBACK_FX: Record<string, number> = {
	AUD: 1, NZD: 1.09, JPY: 98, SGD: 0.87, HKD: 5.05, KRW: 905, EUR: 0.6, USD: 0.65, CAD: 0.9, GBP: 0.51,
	THB: 23, MYR: 3.05, IDR: 10500, PHP: 37.5, TWD: 21
};

/** AUD cents → target currency minor units, rounded to a "nice" price. */
export function convertNice(audCents: number, currency: string): number {
	const rate = FALLBACK_FX[currency] ?? 1;
	if (currency === 'JPY') return Math.round((audCents / 100) * rate / 100) * 100;
	if (currency === 'KRW') return Math.round((audCents / 100) * rate / 1000) * 1000;
	const major = Math.ceil((audCents / 100) * rate);
	const up = (n: number, step: number) => Math.ceil(n / step) * step;
	if (currency === 'THB' || currency === 'PHP' || currency === 'TWD') return (major >= 100 ? up(major, 100) - 10 : Math.max(1, up(major, 10) - 1)) * 100;
	if (currency === 'MYR') return (major >= 10 ? up(major, 10) - 1 : major) * 100;
	if (currency === 'IDR') return (major >= 100000 ? up(major, 100000) - 10000 : up(major, 1000)) * 100;
	const whole = Math.ceil((audCents / 100) * rate);
	return whole * 100 - 5;
}
