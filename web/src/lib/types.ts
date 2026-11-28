// Shapes mirror docs/API_CONTRACT.md. Keep in sync.
export type Money = { amount: number; currency: string; formatted: string };
export type Image = { url: string; alt: string; width: number; height: number; srcset: string | null };

export type ProductSummary = {
	id: string;
	slug: string;
	title: string;
	subtitle: string | null;
	price: Money;
	compare_at: Money | null;
	image: Image | null;
	hover_image: Image | null;
	featured: boolean;
	badges: string[];
};

export type Variant = {
	id: string;
	sku: string;
	options: Record<string, string>;
	price: Money;
	compare_at: Money | null;
	in_stock: boolean;
	stock: number;
};

export type Product = ProductSummary & {
	description_html: string;
	specs: { key: string; value: string }[];
	options: { name: string; values: string[] }[];
	variants: Variant[];
	images: Image[];
	collections: { slug: string; title: string }[];
	seo: { title: string; description: string; og_image: string | null };
};

export type CollectionRef = { slug: string; title: string; hero: Image | null };
export type Collection = {
	slug: string;
	title: string;
	description: string | null;
	hero: Image | null;
	products: ProductSummary[];
};

export type PostSummary = {
	slug: string;
	title: string;
	excerpt: string;
	cover: Image | null;
	published_at: string;
	tags: string[];
	author: string;
};
export type Post = PostSummary & {
	body_html: string;
	seo: { title: string; description: string; og_image: string | null };
};
export type Page = { slug: string; title: string; body_html: string; seo: { title: string; description: string } };

export type CartItem = {
	id: string;
	variant_id: string;
	product_slug: string;
	title: string;
	options: Record<string, string>;
	image: Image | null;
	qty: number;
	unit: Money;
	line: Money;
};
export type Cart = {
	id: string;
	items: CartItem[];
	subtotal: Money;
	discount: Money | null;
	code: string | null;
	shipping_note: string;
	total: Money;
};

export type PublicSettings = {
	socials: { instagram: string; youtube: string; facebook: string; tiktok: string };
	abn: string;
	free_shipping_threshold: Money;
	currencies: string[];
};

export type List<T> = { items: T[]; total: number };

export type AuditEntry = {
	id: string;
	at: string;
	actor_type: string;
	actor_email: string | null;
	action: string;
	entity_type: string;
	entity_id: string;
	before: Record<string, unknown> | null;
	after: Record<string, unknown> | null;
	ip: string | null;
};

export type ApiError = { error: { code: string; message: string } };

export type ActiveSale = { live: boolean; banner_text: string | null; slug: string | null; ends_at: string | null };
