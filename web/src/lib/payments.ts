// Saved payment methods, order lists and reorder (PLAN 51–55). Shapes from docs/API_CONTRACT.md
// "Saved Payments & Reordering". Stripe holds every credential; we only ever see brand/last4/expiry.
import type { Money } from './types';
import { call, ApiFail } from './client';

export type MethodType = 'card' | 'au_becs_debit' | 'link';

export type SavedMethod = {
	id: string;
	type: MethodType;
	brand: string | null;
	last4: string | null;
	exp_month: number | null;
	exp_year: number | null;
	bank_name: string | null;
	is_default: boolean;
	mandate_failed_at: string | null;
	mandate_failure: string | null;
	created_at: string;
	expiring: boolean;
	expired: boolean;
};

export type OrgMethods = {
	items: SavedMethod[];
	can_manage: boolean;
	invoice_terms: number | null;
	becs_mandate: { text: string; agreement_url: string };
	payments_configured: boolean;
};

export type ListItem = {
	variant_id: string;
	qty: number;
	sku: string;
	options: Record<string, string>;
	title: string;
	product_slug: string;
	active: boolean;
	stock: number;
};
export type OrderList = { id: string; name: string; created_by: string | null; updated_at: string; units: number; items: ListItem[] };

export type Alt = { variant_id: string; sku: string; options: Record<string, string>; stock: number; unit: Money; moq: number };
export type LineStatus = 'ok' | 'below_moq' | 'insufficient_stock' | 'out_of_stock' | 'unavailable';
export type ReviewLine = {
	variant_id: string;
	product_id: string | null;
	product_slug: string | null;
	title: string;
	sku: string | null;
	options: Record<string, string> | null;
	qty: number;
	stock: number;
	moq: number;
	unit: Money | null;
	line: Money | null;
	was: Money | null;
	on_sale: boolean;
	status: LineStatus;
	message: string | null;
	alternatives: Alt[];
};
export type Review = {
	review: { currency: string; lines: ReviewLine[]; subtotal: Money; shipping: Money; total: Money; units: number; ok: boolean };
	source: { order_id?: string; order_number?: number; list_id?: string; list_name?: string };
	payment: { methods: SavedMethod[]; invoice_terms: number | null; configured: boolean };
	role: 'org_admin' | 'buyer';
};
export type ConfirmResult = {
	status: 'succeeded' | 'processing' | 'requires_action' | 'invoiced' | 'failed' | 'pending';
	order_id?: string;
	order_number?: number;
	client_secret?: string;
	invoice_url?: string;
	message?: string;
	replayed?: boolean;
};

const BRANDS: Record<string, string> = {
	visa: 'Visa',
	mastercard: 'Mastercard',
	amex: 'Amex',
	eftpos_au: 'eftpos',
	diners: 'Diners',
	jcb: 'JCB',
	unionpay: 'UnionPay',
	link: 'Link'
};

export function methodName(m: SavedMethod): string {
	if (m.type === 'au_becs_debit') return m.bank_name ?? 'Bank Account';
	if (m.type === 'link') return 'Link';
	return (m.brand && BRANDS[m.brand]) ?? (m.brand ? m.brand[0].toUpperCase() + m.brand.slice(1) : 'Card');
}
export const methodKind = (m: SavedMethod) => (m.type === 'au_becs_debit' ? 'Direct Debit' : m.type === 'link' ? 'Link' : 'Card');
export const expiry = (m: SavedMethod) => (m.exp_month && m.exp_year ? `${String(m.exp_month).padStart(2, '0')}/${String(m.exp_year).slice(-2)}` : null);
export const optionsLabel = (o: Record<string, string> | null | undefined) => (o ? Object.values(o).join(' / ') : '');

/** One key per Confirm intent; reused for retries of the same click, replaced after a definite outcome. */
export const newKey = () =>
	typeof crypto !== 'undefined' && 'randomUUID' in crypto ? crypto.randomUUID() : `k-${Date.now()}-${Math.random().toString(36).slice(2)}`;

export const payErr = (e: unknown, fallback = 'Something went wrong.') =>
	e instanceof ApiFail
		? e.code === 'payments_unavailable'
			? 'Card payments aren’t available right now — try again shortly, or pay by invoice if your account has terms.'
			: e.message
		: fallback;

export const api = {
	accountMethods: () => call<{ items: SavedMethod[]; reauth_minutes: number }>('GET', '/api/account/payment-methods'),
	orgMethods: () => call<OrgMethods>('GET', '/api/operator/payment-methods'),
	lists: () => call<{ items: OrderList[] }>('GET', '/api/operator/lists')
};
