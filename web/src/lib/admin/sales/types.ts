export type SaleType = 'percent' | 'fixed' | 'set_price';
export type TargetType = 'all' | 'collection' | 'product' | 'variant';
export type Target = { type: TargetType; id: string | null; label: string };

export type Sale = {
	id?: string;
	name: string;
	status: 'draft' | 'scheduled' | 'live' | 'ended';
	type: SaleType;
	value: number; // percent 1–90, or AUD cents for fixed / set_price
	targets: Target[];
	exclude_variant_ids: string[];
	block_codes: boolean;
	starts_at: string | null;
	ends_at: string | null;
	banner_text: string | null;
	template: boolean;
};

export type LossRow = {
	variant_id: string;
	product_id: string;
	product_title: string;
	variant_label: string;
	sku: string;
	price_aud: number;
	sale_price_aud: number;
	landed_cost_aud: number;
	fee_aud: number;
	ship_aud: number;
	margin_aud: number;
	margin_pct: number;
	flag: 'ok' | 'thin' | 'loss';
	worst_case_margin_aud: number;
	stock: number;
	excluded?: boolean;
};

export type LossCheck = {
	variants: LossRow[];
	summary: {
		products: number;
		variants: number;
		loss: number;
		thin: number;
		est_margin_before_aud: number;
		est_margin_after_aud: number;
		margin_impact_aud: number;
		worst_case_code: string | null;
	};
};

export type SmartPick = {
	variant_id: string;
	product_id: string;
	product_title: string;
	variant_label: string;
	sku: string;
	stock: number;
	units_90d: number;
	sell_through_pct: number;
	days_cover: number | null;
	contribution_aud: number;
	cash_tied_aud: number;
};

export const TEMPLATES: { key: string; name: string; sale: Partial<Sale> }[] = [
	{
		key: 'bf',
		name: 'Black Friday 20% Everything',
		sale: { name: 'Black Friday', type: 'percent', value: 20, targets: [{ type: 'all', id: null, label: 'Everything' }], block_codes: true, banner_text: 'Black Friday — 20% Off Everything', template: true }
	},
	{
		key: 'eofy',
		name: 'EOFY 25% Everything',
		sale: { name: 'EOFY Sale', type: 'percent', value: 25, targets: [{ type: 'all', id: null, label: 'Everything' }], block_codes: true, banner_text: 'EOFY Sale — 25% Off Everything', template: true }
	},
	{
		key: 'clear',
		name: 'Clearance 30% Dead Stock',
		sale: { name: 'Clearance', type: 'percent', value: 30, targets: [], block_codes: true, banner_text: 'Clearance — Up To 30% Off', template: true }
	}
];

export const describe = (s: Pick<Sale, 'type' | 'value'>, fmt: (c: number) => string) =>
	s.type === 'percent' ? `${s.value}% off` : s.type === 'fixed' ? `${fmt(s.value)} off` : `Set price ${fmt(s.value)}`;
