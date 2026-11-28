import type { Money } from './types';

export const CURRENCIES = ['AUD', 'NZD', 'JPY', 'SGD', 'HKD', 'KRW', 'EUR', 'USD', 'CAD', 'GBP'] as const;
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
	GBP: 'British Pound'
};
export const DEFAULT_CURRENCY: Currency = 'AUD';

const ZERO_DECIMAL = new Set(['JPY', 'KRW']);

export function isCurrency(c: string | null | undefined): c is Currency {
	return !!c && (CURRENCIES as readonly string[]).includes(c.toUpperCase());
}

/** Region → currency for Accept-Language defaulting. */
const REGION: Record<string, Currency> = {
	AU: 'AUD', NZ: 'NZD', JP: 'JPY', SG: 'SGD', HK: 'HKD', KR: 'KRW', US: 'USD', CA: 'CAD', GB: 'GBP', UK: 'GBP',
	IE: 'EUR', DE: 'EUR', FR: 'EUR', ES: 'EUR', IT: 'EUR', NL: 'EUR', BE: 'EUR', AT: 'EUR', PT: 'EUR', FI: 'EUR'
};
const LANG: Record<string, Currency> = { ja: 'JPY', ko: 'KRW' };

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

export function formatMoney(amount: number, currency: string): string {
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
	AUD: 1, NZD: 1.09, JPY: 98, SGD: 0.87, HKD: 5.05, KRW: 905, EUR: 0.6, USD: 0.65, CAD: 0.9, GBP: 0.51
};

/** AUD cents → target currency minor units, rounded to a "nice" price. */
export function convertNice(audCents: number, currency: string): number {
	const rate = FALLBACK_FX[currency] ?? 1;
	if (currency === 'JPY') return Math.round((audCents / 100) * rate / 100) * 100;
	if (currency === 'KRW') return Math.round((audCents / 100) * rate / 1000) * 1000;
	const whole = Math.ceil((audCents / 100) * rate);
	return whole * 100 - 5;
}
