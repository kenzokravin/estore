// Single source of truth for admin jargon tooltips (`<Info term="cac" />`).
// Plain Australian English, written for the owner. Definitions describe how THIS app works it out
// (see docs/FINANCE.md and api/src/routes/admin/*). Money is AUD ex GST unless noted.

export type GlossaryEntry = { label: string; definition: string; formula?: string };

const g = {
	// ── Unit economics ────────────────────────────────────────────
	aov: {
		label: 'AOV',
		definition: 'Average order value — what a typical order is worth, including GST. On Finance it covers paid orders in the chosen period; on a customer it’s their lifetime spend ÷ their orders.',
		formula: 'Order totals ÷ number of orders'
	},
	units_per_order: {
		label: 'Units per Order',
		definition: 'How many items people buy in one order, on average.',
		formula: 'Units sold ÷ orders'
	},
	cogs: {
		label: 'COGS',
		definition: 'Cost of goods sold — what the stock you sold cost you to buy and land. Each item’s landed cost is frozen at the moment it sells.',
		formula: 'Σ units sold × landed cost at sale'
	},
	cogs_per_order: {
		label: 'COGS per Order',
		definition: 'The average cost of the stock that goes out the door in one order.',
		formula: 'COGS ÷ orders'
	},
	cac: {
		label: 'CAC',
		definition: 'Customer acquisition cost — what you spend to win one new customer through a channel. Only expenses tagged with that channel count (GST you can claim back is removed).',
		formula: 'Channel-tagged spend ÷ new customers whose first order came from that channel'
	},
	ltv: {
		label: 'LTV',
		definition: 'Lifetime value — the average contribution (profit after stock, fees, shipping and commission) each customer has brought in since you opened.',
		formula: 'All-time contribution ÷ all customers'
	},
	customer_ltv: {
		label: 'Lifetime Value',
		definition: 'Everything this customer has spent with you across all paid orders, less anything refunded. Includes GST and shipping.',
		formula: 'Order totals − processed refunds'
	},
	ltv_cac: {
		label: 'LTV : CAC',
		definition: 'How many dollars of lifetime profit a customer brings back for every dollar spent winning them. Under 3× is flagged as weak; ∞ means no spend was tagged to that channel.',
		formula: 'LTV ÷ CAC'
	},
	payback: {
		label: 'CAC Payback',
		definition: 'Roughly how many months it takes a new customer’s profit to repay what it cost to win them.',
		formula: 'Average CAC ÷ monthly contribution per customer'
	},
	gross_profit: {
		label: 'Gross Profit',
		definition: 'What’s left of net revenue after paying for the stock you sold.',
		formula: 'Net revenue − COGS'
	},
	gross_margin: {
		label: 'Gross Margin %',
		definition: 'Gross profit as a share of net revenue. The higher it is, the more room you have for fees, ads and overheads.',
		formula: 'Gross profit ÷ net revenue × 100'
	},
	contribution: {
		label: 'Contribution Margin',
		definition: 'Profit from sales after every cost that grows with each order — stock, Stripe fees, actual postage and affiliate commission — but before overheads like rent, software and ads.',
		formula: 'Gross profit − Stripe fees − shipping cost − commission'
	},
	contribution_per_order: {
		label: 'Contribution per Order',
		definition: 'Average contribution margin from one order — what each order leaves to pay overheads and profit.',
		formula: 'Contribution margin ÷ orders'
	},
	net_profit: {
		label: 'Net Profit',
		definition: 'The bottom line: contribution margin minus every expense you’ve logged (ads, wages, rent, software and so on).',
		formula: 'Contribution margin − total expenses'
	},
	net_revenue: {
		label: 'Net Revenue',
		definition: 'Sales after taking out GST, refunds and discounts — the money that’s really yours to work with.',
		formula: 'Revenue ex GST − refunds − discounts'
	},
	revenue_ex_gst: {
		label: 'Revenue (ex GST)',
		definition: 'Order totals with the GST portion removed. GST is the ATO’s money, so it never counts as revenue.'
	},
	repeat_rate: {
		label: 'Repeat Rate',
		definition: 'The share of all your customers (all time) who have placed two or more paid orders.',
		formula: 'Customers with 2+ orders ÷ all customers'
	},
	conversion: {
		label: 'Conversion',
		definition: 'The share of site visits that ended in an order during the period.',
		formula: 'Orders ÷ visits'
	},

	// ── Inventory & costing ───────────────────────────────────────
	landed_cost: {
		label: 'Landed Cost',
		definition: 'What one unit really cost to get onto your shelf: the supplier price plus its share of freight, duty and other costs, converted to AUD.',
		formula: '(Unit cost + allocated extras) × FX rate'
	},
	weighted_avg_cost: {
		label: 'Weighted Average Cost',
		definition: 'Each time a PO is received, the variant’s cost is re-averaged across old and new stock, so cheaper and dearer batches blend together. This is the cost used for COGS.',
		formula: '(Old qty × old avg + received qty × landed) ÷ (old qty + received qty)'
	},
	manual_cost: {
		label: 'Manual Cost',
		definition: 'A cost you type in for a variant that has never been received on a purchase order. Used instead of the average until a PO comes in.'
	},
	stock_value: {
		label: 'Stock Value',
		definition: 'What the stock you’re holding cost you, valued at weighted average landed cost.',
		formula: 'Units on hand × average landed cost'
	},
	sell_through: {
		label: 'Sell-Through',
		definition: 'How much of the available stock actually sold over the last 90 days. Low sell-through means stock is sitting still.',
		formula: 'Units sold 90d ÷ (units sold 90d + stock on hand)'
	},
	dead_stock: {
		label: 'Dead Stock',
		definition: 'Variants that still have stock but haven’t sold at all in the chosen number of days (90 by default).'
	},
	cash_tied: {
		label: 'Cash Tied Up',
		definition: 'Money sitting on the shelf in stock that isn’t selling — what you could free up with a clearance sale.',
		formula: 'Stock × average landed cost'
	},
	days_cover: {
		label: 'Days of Cover',
		definition: 'How many days your current stock would last at the recent sales rate. ∞ means nothing sold in the period. Stock Levels uses the last 30 days; Smart Picks uses the last 90.',
		formula: 'Stock ÷ average units sold per day'
	},
	overstock: {
		label: 'Overstock',
		definition: 'Variants holding more days of cover than you’d want (the number you pick), or with stock and no sales at all in 90 days.'
	},
	low_stock: {
		label: 'Low-Stock Threshold',
		definition: 'When stock falls to this number or below, the variant is flagged Low and included in the daily low-stock email.'
	},
	movement: {
		label: 'Stock Movement',
		definition: 'Every change to stock is logged as a movement — sales, returns, PO receipts, adjustments, damage and stock counts. Stock on hand is the sum of all of them.'
	},
	po: {
		label: 'Purchase Order (PO)',
		definition: 'An order you place with a supplier. Goes draft → ordered → received (in part or in full). Receiving adds stock and updates landed cost.'
	},
	freight_allocation: {
		label: 'Freight & Duty Allocation',
		definition: 'Freight, duty and other PO costs are spread across the lines by value, so a $40 item carries twice the share of a $20 one.',
		formula: 'Extras × (line value ÷ total goods value)'
	},
	fx_rate: {
		label: 'FX Rate',
		definition: 'How many Australian dollars one unit of the supplier’s currency buys, used to convert PO costs to AUD. Enter the rate you actually paid.',
		formula: 'AUD = supplier amount × FX rate'
	},
	lead_time: {
		label: 'Lead Time',
		definition: 'How many days a supplier usually takes from order to delivery — handy for knowing when to reorder.'
	},
	sku: {
		label: 'SKU',
		definition: 'Stock keeping unit — the unique code for one exact variant (product + size + colour). Used on labels, POs and reports.'
	},
	variant: {
		label: 'Variant',
		definition: 'One buyable version of a product, such as Medium / Navy. Each variant has its own SKU, stock and cost.'
	},

	// ── GST / BAS ─────────────────────────────────────────────────
	gst: {
		label: 'GST',
		definition: 'Goods and Services Tax — 10% added to most Australian sales. You collect it for the ATO; prices shown to customers include it.',
		formula: 'GST in a GST-inclusive price = price ÷ 11'
	},
	bas: {
		label: 'BAS',
		definition: 'Business Activity Statement — the form you lodge with the ATO (usually quarterly) to report GST collected and claimed. Figures here come from the ledger; check with your accountant before lodging.'
	},
	g1: {
		label: 'G1 — Total Sales',
		definition: 'BAS label G1: all sales for the quarter, including GST.'
	},
	a1: {
		label: '1A — GST on Sales',
		definition: 'BAS label 1A: the GST you collected from customers this quarter (less GST on refunds).'
	},
	b1: {
		label: '1B — GST on Purchases',
		definition: 'BAS label 1B: the GST you paid on business expenses that you can claim back. Only expenses ticked “GST claimable” count.'
	},
	bas_net: {
		label: 'Net GST',
		definition: 'If you collected more GST than you paid, you owe the ATO the difference; if less, the ATO refunds you.',
		formula: '1A − 1B'
	},
	gst_claimable: {
		label: 'GST Claimable',
		definition: 'Tick this when the supplier charged you GST and gave you a tax invoice. That GST goes into BAS 1B and is left out of the expense cost.'
	},
	gst_amount: {
		label: 'GST Amount',
		definition: 'The GST inside the amount you paid. Filled in automatically as one eleventh of the total; overwrite it if the invoice differs.',
		formula: 'Amount inc GST ÷ 11'
	},
	expense_channel: {
		label: 'Expense Channel',
		definition: 'Tag marketing spend with the channel it paid for (e.g. Instagram ads). Only tagged spend feeds into CAC by channel.'
	},
	recurring: {
		label: 'Recurring Expense',
		definition: 'A cost that repeats every month, like software or rent. It’s added again automatically each month.'
	},
	ledger: {
		label: 'General Ledger',
		definition: 'The full double-entry record behind every report — each sale, refund, fee and expense as matching debits and credits. The P&L is built from it.'
	},
	csv_export: {
		label: 'CSV Export',
		definition: 'A spreadsheet file (comma-separated values) you can open in Excel or Google Sheets, or import into Xero.'
	},

	// ── Reconciliation & Stripe ───────────────────────────────────
	reconciliation: {
		label: 'Reconciliation',
		definition: 'Checking that every order matches a Stripe charge for the same amount (and vice versa), refunds link to their original charge, and each payout adds up from its transactions.'
	},
	payout: {
		label: 'Payout',
		definition: 'A transfer from your Stripe balance to your bank account. Each payout bundles many charges, refunds and fees.'
	},
	balance_txn: {
		label: 'Balance Transaction',
		definition: 'One line in your Stripe balance — a charge, refund, fee or adjustment. Gross is the amount, minus Stripe’s fee, equals net.',
		formula: 'Net = gross − fee'
	},
	dispute: {
		label: 'Chargeback / Dispute',
		definition: 'When a cardholder asks their bank to reverse a payment. Stripe holds the money; you must submit evidence by the due date in the Stripe dashboard or you lose it (plus a fee).'
	},
	evidence_due: {
		label: 'Evidence Due',
		definition: 'The deadline to respond to a dispute in Stripe. Miss it and the dispute is automatically lost.'
	},
	stripe_fees: {
		label: 'Stripe Fees',
		definition: 'What Stripe charged to process payments in the period, taken from the actual Stripe balance transactions.'
	},
	shipping_cost: {
		label: 'Shipping Cost',
		definition: 'The postage you actually paid (entered when fulfilling an order) — not what the customer paid for shipping.'
	},
	radar: {
		label: 'Radar Risk Score',
		definition: 'Stripe Radar’s fraud score for the payment, 0–100 — higher is riskier. Levels are normal, elevated and highest. Check elevated or highest orders before shipping.'
	},

	// ── Customers / RFM ───────────────────────────────────────────
	rfm: {
		label: 'RFM',
		definition: 'Recency, frequency, monetary. Every customer is scored 1–5 on how recently they ordered, how often, and how much they’ve spent, by splitting all customers into fifths. The scores set their segment.',
		formula: 'R · F · M, each 1 (lowest fifth) to 5 (top fifth)'
	},
	segment: {
		label: 'Segment',
		definition: 'The RFM group a customer falls into (Champions, Loyal, At Risk…). Recalculated live from their orders. Segments can be used as newsletter audiences.'
	},
	seg_champions: {
		label: 'Champions',
		definition: 'Your best customers: ordered very recently and very often.',
		formula: 'R ≥ 4 and F ≥ 4'
	},
	seg_loyal: {
		label: 'Loyal',
		definition: 'Order regularly and fairly recently — reliable repeat buyers.',
		formula: 'R ≥ 3 and F ≥ 3'
	},
	seg_potential: {
		label: 'Potential',
		definition: 'Ordered moderately recently but not often yet — could become loyal with a nudge.',
		formula: 'R = 3, F ≤ 2'
	},
	seg_new: {
		label: 'New',
		definition: 'Ordered recently but only once or twice so far.',
		formula: 'R ≥ 4, F ≤ 2'
	},
	seg_at_risk: {
		label: 'At Risk',
		definition: 'Haven’t ordered for a while and are slipping away. Worth a win-back email.',
		formula: 'R = 2, F ≤ 3'
	},
	seg_cant_lose: {
		label: 'Can’t Lose',
		definition: 'Used to order often but have gone quiet. High value — reach out before they’re gone.',
		formula: 'R ≤ 2 and F ≥ 4'
	},
	seg_lost: {
		label: 'Lost',
		definition: 'Last ordered a long time ago and didn’t order much.',
		formula: 'R = 1, F ≤ 3'
	},

	// ── Attribution ───────────────────────────────────────────────
	attribution: {
		label: 'Attribution',
		definition: 'Working out where a sale came from. Each visit is tagged from its UTM tags, ?ref= link or referring site; both the first and the last visit before the order are stored.'
	},
	channel: {
		label: 'Channel',
		definition: 'Where the order came from — TikTok, Instagram, Organic Search, AI Assistant, Affiliate, Newsletter, Direct and so on. An order takes the channel of the last visit before checkout.'
	},
	source: {
		label: 'Source',
		definition: 'The specific site or tag inside a channel, e.g. google.com, chatgpt.com or an affiliate code.'
	},
	first_touch: {
		label: 'First Touch',
		definition: 'The channel that first brought a customer in — the channel of their first order. CAC credits new customers to this channel.'
	},
	last_touch: {
		label: 'Last Touch',
		definition: 'The channel of the visit just before a purchase. Each order’s channel is its last touch.'
	},
	utm: {
		label: 'UTM Tags',
		definition: 'Labels added to a link (utm_source, utm_medium, utm_campaign) so you can tell which post, ad or email a visit came from.'
	},
	organic_search: {
		label: 'Organic Search',
		definition: 'Visits from unpaid search results on Google, Bing, DuckDuckGo, Ecosia and similar.'
	},
	ai_assistant: {
		label: 'AI Assistant',
		definition: 'A shopper clicked through from an AI chat tool — ChatGPT, Perplexity, Claude, Gemini or Copilot.'
	},
	agentic: {
		label: 'Agentic',
		definition: 'Orders placed by an AI agent on the shopper’s behalf through the hidden agent checkout (Agentic Commerce Protocol), not by a person browsing the site.'
	},

	// ── Sales / promotions ────────────────────────────────────────
	loss_check: {
		label: 'Loss Check',
		definition: 'Before a sale goes live, every variant’s sale price is tested against its costs to find items you’d sell at a loss or on too thin a margin.',
		formula: 'Sale price ex GST − landed cost − est. Stripe fee − est. shipping'
	},
	loss_flag: {
		label: 'LOSS',
		definition: 'At the sale price this variant loses money on every unit after cost, Stripe fee and shipping. Going live with loss items requires typing CONFIRM LOSS.',
		formula: 'Margin < $0'
	},
	thin_flag: {
		label: 'THIN',
		definition: 'Still profitable at the sale price, but below your target margin (set in Settings, default 15%).',
		formula: '0 ≤ margin % < target margin'
	},
	target_margin: {
		label: 'Target Margin',
		definition: 'The minimum margin you’re happy to sell at during a sale. Items under it are flagged THIN.',
		formula: 'Margin ÷ sale price ex GST'
	},
	stripe_fee_est: {
		label: 'Est. Stripe Fee',
		definition: 'An estimate of Stripe’s cut on one unit, using the fee rates in Settings (default 1.75% + 30c).',
		formula: 'Sale price × fee % + fixed fee'
	},
	est_shipping: {
		label: 'Est. Shipping per Order',
		definition: 'A flat guess at postage per order used by the loss check, since real postage isn’t known until you ship.'
	},
	worst_case: {
		label: 'Worst Case',
		definition: 'The margin if a customer also uses the biggest discount code that could still apply during the sale. Not shown when codes are blocked.'
	},
	margin_impact: {
		label: 'Est. Margin Impact',
		definition: 'How much total margin you give up if all the stock in the sale sells at the sale price instead of full price.',
		formula: 'Σ stock × (sale margin − full-price margin)'
	},
	uplift: {
		label: 'Uplift',
		definition: 'How much more (or less) revenue per day the sale brought in compared with the 4 weeks before it started.',
		formula: '(Sale revenue per day ÷ prior 28-day revenue per day) − 1'
	},
	block_codes: {
		label: 'Block Codes',
		definition: 'When on, no discount code works while this sale applies, so discounts can’t stack.'
	},
	smart_picks: {
		label: 'Smart Picks',
		definition: 'Shortlists of variants worth discounting: slowest sellers, dead stock, overstock and lowest contribution over the last 90 days.'
	},
	compare_at: {
		label: 'Compare-At Price',
		definition: 'The original price shown struck through next to the sale price, so shoppers can see the saving.'
	},

	// ── Affiliates ────────────────────────────────────────────────
	commission: {
		label: 'Commission',
		definition: 'What you pay an affiliate for orders they referred — a percentage of the order’s subtotal after discounts, not counting shipping. Refunds reverse it automatically.',
		formula: '(Subtotal − discount) × commission %'
	},
	commission_hold: {
		label: 'Commission Hold',
		definition: 'New commission is held for 30 days (the return window) as Pending, then becomes Payable. Payable amounts are paid monthly by bank transfer.'
	},
	buyer_discount: {
		label: 'Buyer Discount',
		definition: 'The discount a shopper gets when using this affiliate’s code.'
	},
	affiliate_flags: {
		label: 'Affiliate Flags',
		definition: 'Warning signs of commission fraud: a refund rate over 30% on 5+ orders, referred orders from the affiliate’s own network or email domain, or blocked self-referrals.'
	},
	same_network: {
		label: 'Same Network',
		definition: 'Referred orders placed from the same internet network (same /24 IP range) the affiliate uses — could be the affiliate buying through their own link.'
	},
	self_referral: {
		label: 'Self-Referral',
		definition: 'An affiliate using their own link or code on their own order. These are blocked and earn no commission.'
	},

	// ── Operators ─────────────────────────────────────────────────
	contract_price: {
		label: 'Contract Price',
		definition: 'A fixed price agreed with this operator for a variant (AUD inc GST). If a public sale is cheaper, they pay the sale price instead.',
		formula: 'Effective = lowest of base, contract, org discount and live sale'
	},
	net_terms: {
		label: 'Net Terms',
		definition: 'Pay by invoice: the operator gets the goods now and pays within 14 or 30 days. Invoices are sent through Stripe Invoicing.'
	},
	invoice_terms: {
		label: 'Payment Terms',
		definition: 'How this operator pays: by card at checkout, or on invoice with 14 or 30 days to pay (Net terms).'
	},
	moq: {
		label: 'MOQ',
		definition: 'Minimum order quantity — the fewest units this operator must order at once.'
	},
	org_discount: {
		label: 'Org-Wide Discount',
		definition: 'A percentage off everything for this operator’s team, used where no contract price is set.'
	},
	abn: {
		label: 'ABN',
		definition: 'Australian Business Number — the 11-digit number that identifies a business to the ATO.'
	},
	operator: {
		label: 'Commercial Operator',
		definition: 'A business account (charter, tour or fishing operator) that buys in bulk for its crew, with its own pricing and optional invoice terms. Can’t use discount codes.'
	},

	// ── Refunds ───────────────────────────────────────────────────
	refund_threshold: {
		label: 'Refund Approval Threshold',
		definition: 'Refunds up to this amount (counting earlier refunds on the same order) can be approved by fulfilment staff. Anything larger needs the owner.'
	},
	refund_repeat: {
		label: 'Repeat-Refund Flag',
		definition: 'Customers who’ve had this many refunds or more need owner approval for any further refund, whatever the amount.'
	},
	restock: {
		label: 'Restock',
		definition: 'Puts refunded units back into sellable stock and logs a return movement. Leave it at 0 for damaged or unreturned items.'
	},

	// ── Newsletter / marketing ────────────────────────────────────
	double_opt_in: {
		label: 'Double Opt-In',
		definition: 'New subscribers get an email asking them to confirm. They stay Pending until they click it, and only Confirmed subscribers are sent campaigns.'
	},
	nl_segment: {
		label: 'Audience Segment',
		definition: 'Who receives this campaign: all confirmed subscribers, a group (customers, operators, affiliates) or an RFM segment.'
	},
	open_rate: {
		label: 'Open Rate',
		definition: 'The share of sent emails that were opened, tracked by a tiny image. Some email apps block or pre-load images, so treat it as a rough guide.',
		formula: 'Opened ÷ sent'
	},
	click_rate: {
		label: 'Click Rate',
		definition: 'The share of sent emails where someone clicked at least one link.',
		formula: 'Clicked ÷ sent'
	},
	preheader: {
		label: 'Preheader',
		definition: 'The short preview line inbox apps show after the subject. A good one gets more opens.'
	},
	welcome_code: {
		label: 'Welcome Code',
		definition: 'The percentage off a first order that new newsletter subscribers are given.'
	},

	// ── Discounts ─────────────────────────────────────────────────
	one_code: {
		label: 'One Code per Order',
		definition: 'Only one discount code can be used per order. Welcome, affiliate and admin codes can’t be combined, and operator accounts can’t use codes at all.'
	},
	exclude_sale: {
		label: 'Exclude Sale Items',
		definition: 'The code won’t discount anything already reduced by a live sale, so discounts don’t stack.'
	},

	// ── SEO / content ─────────────────────────────────────────────
	slug: {
		label: 'Slug',
		definition: 'The readable part of the page address, e.g. /journal/best-dry-bags. Lowercase words with hyphens. Changing it later breaks old links.'
	},
	seo_title: {
		label: 'SEO Title',
		definition: 'The headline shown in Google results and the browser tab. Keep it under about 60 characters so it isn’t cut off.'
	},
	meta_description: {
		label: 'Meta Description',
		definition: 'The short summary under the title in search results. Under about 160 characters; it doesn’t affect ranking but does affect clicks.'
	},
	og_image: {
		label: 'OG Image',
		definition: 'The picture shown when the page is shared on Facebook, Instagram DMs, iMessage, Slack and so on. 1200 × 630 works best.'
	},
	canonical: {
		label: 'Canonical URL',
		definition: 'Tells search engines which address is the “real” one when the same page is reachable at several URLs, so ranking isn’t split. Set automatically.'
	},

	// ── Security / system ─────────────────────────────────────────
	totp: {
		label: '2FA (TOTP)',
		definition: 'Two-factor authentication: after your password you enter a 6-digit code from an authenticator app (Google Authenticator, 1Password…). The code changes every 30 seconds.'
	},
	audit_log: {
		label: 'Audit Log',
		definition: 'A permanent record of every change made in admin — who, what, when and from where. Entries can never be edited or deleted.'
	},
	webhook: {
		label: 'Webhook',
		definition: 'A message Stripe or Amazon SES sends us automatically when something happens (a payment, refund, dispute, email bounce). Each one is logged here and processed once.'
	},
	session: {
		label: 'Admin Session',
		definition: 'How long you stay signed in. Sessions end after 30 minutes idle or 12 hours total.'
	}
} satisfies Record<string, GlossaryEntry>;

export type Term = keyof typeof g;
export const GLOSSARY: Record<Term, GlossaryEntry> = g;

/** RFM segment name (as returned by the api) → glossary term. */
export const SEGMENT_TERM: Record<string, Term> = {
	Champions: 'seg_champions',
	Loyal: 'seg_loyal',
	Potential: 'seg_potential',
	New: 'seg_new',
	'At Risk': 'seg_at_risk',
	"Can't Lose": 'seg_cant_lose',
	Lost: 'seg_lost'
};
