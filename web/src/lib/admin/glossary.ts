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
		definition: 'A B2B account: a commercial operator (charter, tour, sailing school, marine services) buying for its crew, or a retailer/stockist buying for resale. Same portal for both, with its own pricing, MOQ and optional invoice terms. Can’t use discount codes.'
	},

	// ── Refunds ───────────────────────────────────────────────────
	refund_threshold: {
		label: 'Refund Approval Threshold',
		definition: 'Refunds up to this amount (counting earlier refunds on the same order) can be approved by any admin. Anything larger needs a superadmin.'
	},
	refund_repeat: {
		label: 'Repeat-Refund Flag',
		definition: 'Customers who’ve had this many refunds or more need superadmin approval for any further refund, whatever the amount.'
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
		label: 'Open Rate (Approx.)',
		definition: 'The share of delivered emails whose tracking image loaded. Apple Mail Privacy Protection (and Gmail’s image proxy) load every image automatically, so this overstates real opens — often a lot. The “excl. proxy” figure leaves out opens that look automatic. Use click-through rate to judge campaigns.',
		formula: 'Opened ÷ delivered'
	},
	click_rate: {
		label: 'Click-Through Rate',
		definition: 'The share of delivered emails where a person clicked at least one link. The most reliable engagement number: link scanners (security gateways that open every link) and clicks within 2 seconds of sending are ignored.',
		formula: 'Unique human clicks ÷ delivered'
	},
	ctor: {
		label: 'Click-To-Open Rate',
		definition: 'Of the people who opened, how many clicked — how well the content itself worked. Inflated opens (Apple Mail) pull this down.',
		formula: 'Unique clicks ÷ opens'
	},
	bounce_rate: {
		label: 'Bounce Rate',
		definition: 'Emails that permanently failed (address doesn’t exist). Bounced addresses are suppressed automatically. Keep under 2% to protect sending reputation.',
		formula: 'Bounced ÷ sent'
	},
	complaint_rate: {
		label: 'Complaint Rate',
		definition: 'People who marked a campaign as spam. They’re unsubscribed automatically. Above 0.1% risks the sending account.',
		formula: 'Complaints ÷ delivered'
	},
	unsubscribe_rate: {
		label: 'Unsubscribe Rate',
		definition: 'Unsubscribes that came from campaigns sent in the period (the link in the email or the one-click header).',
		formula: 'Unsubscribes ÷ delivered'
	},
	net_growth: {
		label: 'Net Growth',
		definition: 'New confirmed subscribers minus those who left (unsubscribed or bounced) in the period. Pending sign-ups don’t count until they confirm by email.',
		formula: 'New confirmed − unsubscribed − bounced'
	},
	newsletter_revenue: {
		label: 'Newsletter Revenue',
		definition: 'Paid orders whose visit came from a newsletter link (tagged automatically). Per campaign it’s orders by a recipient within 7 days of clicking that campaign.'
	},
	welcome_redemption: {
		label: 'Welcome Code Use',
		definition: 'Of the people who confirmed in the period, how many have used their welcome discount code.',
		formula: 'Redeemed ÷ confirmed sign-ups'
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
	archived_post: {
		label: 'Archived Post',
		definition: 'An older post you want to keep but stop promoting. It stays live at the same address (still in Google and the sitemap) with a small “archived” note, and still appears in the Journal Archive, month and topic pages — but it leaves the main Journal list, the home page, “Keep Reading” and the RSS feed. Unarchive puts it straight back.'
	},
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
	// ── Dashboard To-Do / admin users / data ──────────────────────
	todo: {
		label: 'To-Do',
		definition: 'Things that need someone’s attention, worked out live from orders, stock, refunds, disputes and so on. An item disappears by itself once the problem is fixed. Done hides it until it gets worse (e.g. low stock becomes out of stock); Snooze hides it for a day or a week. Done and Snooze apply to the whole team.'
	},
	urgency: {
		label: 'Urgency',
		definition: 'Critical: money or a customer is at risk today (disputes, held orders, failed webhooks, a sale losing money). High: customers are waiting (refunds, unshipped orders, out of stock). Normal: needs doing this week. Low: housekeeping.'
	},
	role_superadmin: {
		label: 'Superadmin',
		definition: 'Can do everything, including finance, the Data section, the audit log, settings, webhooks, login history, admin users and approving refunds over the threshold. There must always be at least one active superadmin.'
	},
	role_admin: {
		label: 'Admin',
		definition: 'Runs the store day to day: catalogue, size charts, journal and pages, sales, discounts, newsletter, orders and returns (refunds up to the threshold), inventory and purchase orders, customers, affiliates and operators. No access to finance, data, audit, settings or admin users.'
	},
	invite: {
		label: 'Invite Link',
		definition: 'A one-time link emailed to the new admin. It expires after 48 hours; once they set a password they must set up two-factor authentication before they can do anything else.'
	},
	last_active: {
		label: 'Last Active',
		definition: 'The last time this admin did anything in the admin (any request on a live session), not just when they signed in.'
	},
	reset_2fa: {
		label: 'Reset 2FA',
		definition: 'Removes their authenticator and signs them out everywhere. Next time they sign in with their password they’ll be asked to scan a new QR code. Use when someone loses or replaces their phone.'
	},
	grain: {
		label: 'Grain',
		definition: 'How the chart groups time: by hour, day, week (Monday start) or month, all in Sydney time. Auto picks one that suits the period.'
	},
	compare_period: {
		label: 'Compare',
		definition: 'Draws a dashed line for an earlier period of the same length. Previous Period is the stretch just before; Last Year is the same dates twelve months earlier. The Δ figures compare totals.'
	},
	split_by: {
		label: 'Split By',
		definition: 'Breaks a metric into one line per channel, collection, product or customer type (retail, operator, agentic). The top five are shown, the rest grouped as Other. Profit metrics come from the ledger, which isn’t tagged by channel or product, so they can’t be split.'
	},
	revenue_gross: {
		label: 'Gross Revenue',
		definition: 'What customers paid for orders placed in the period, including GST and shipping, before refunds. Split by product or collection, it’s each item’s share of the order before discounts and shipping.',
		formula: 'Σ order totals (AUD)'
	},
	new_customers: {
		label: 'New Customers',
		definition: 'People whose first ever paid order fell in the period.'
	},
	returning_customers: {
		label: 'Returning Customers',
		definition: 'People who ordered in the period and had already ordered before.'
	},
	refunds: {
		label: 'Refunds',
		definition: 'Refunds booked to the ledger in the period, ex GST.'
	},
	// ── affiliates ──
	socials: {
		label: 'Socials',
		definition: 'The affiliate’s public profiles. Handles like @reefjack are turned into full links, and only the real platform sites are accepted (so a link can’t point somewhere unexpected). Follower counts are optional and self-reported.'
	},
	// ── product editor ──
	option: {
		label: 'Option',
		definition: 'A choice the shopper makes, like Size or Colour. Every combination of option values becomes a variant with its own SKU, price and stock.'
	},
	price_override: {
		label: 'Currency Price',
		definition: 'A fixed price in another currency for this variant. Leave blank and the store converts the AUD price at today’s rate and rounds it to a tidy number.'
	},
	size_chart: {
		label: 'Size Chart',
		definition: 'The measurements table shown on the product page. Pick a shared chart (edit it once under Size Charts, every product using it updates) or give this product its own, which wins over the shared one.'
	},
	related_products: {
		label: 'Related Products',
		definition: 'Pinned picks for the “You May Also Like” row on this product, in this order (up to 12). Empty spots are filled automatically from what people buy together, then the same collection.'
	},
	featured: {
		label: 'Featured',
		definition: 'Shows the product in the featured spots on the home page and ranks it first in the default shop sort.'
	},
	product_status: {
		label: 'Status',
		definition: 'Draft: only visible here. Active: live on the store, in search and the agent catalogue. Archived: hidden everywhere but kept for order history.'
	},
	badges: {
		label: 'Badges',
		definition: 'Small labels on the product card, like NEW. SALE is added automatically when a sale or compare-at price applies.'
	},
	specs: {
		label: 'Specs',
		definition: 'Key–value facts (fabric, UPF, fit…). They show in the product details, are searchable, and are sent to AI shopping agents.'
	},
	subtitle: {
		label: 'Subtitle',
		definition: 'A short line under the product name on cards and the product page, e.g. “UPF 50+ hooded long sleeve”.'
	},
	collection: {
		label: 'Collection',
		definition: 'A curated group of products with its own page (e.g. /collections/fishing). A product can sit in several. Footer and menu links point at these.'
	},
	store_pause: {
		label: 'Pause Store',
		definition: 'Temporarily replaces the storefront with a holding page (your headline, statement and optional newsletter signup). Checkout, operator reorders and AI-agent orders are refused while paused; legal pages stay up. Shoppers get a temporary 503 so search engines keep the shop indexed. Signed-in admins still see the full site with a banner.'
	},
	gender: {
		label: 'Gender',
		definition: 'Who the product is for. Drives the Gender filter on the shop and the gender/age group sent to Google and AI agents. Unisex products appear under both Men and Women. Not Set products only disappear when a shopper picks a gender.'
	},
	announcement_bars: {
		label: 'Banners',
		definition: 'Thin announcement strips above the site header on every shop page (e.g. free-shipping thresholds, a new drop). Each has a message (up to 160 characters), an optional link (a page on this site like /sale, or an https address), a background colour (text switches between black and white automatically for contrast) and an optional slow left-to-right scroll, which pauses on hover and stays still for visitors who prefer reduced motion. Shown top to bottom in the order listed; up to 6. Hidden while the store is paused.'
	},
	shop_categories: {
		label: 'Shop Categories',
		definition: 'The image tiles across the top of Shop All (e.g. Jackets, Shirts, Bags). Each tile filters Shop All to one collection; set the order, the image (defaults to the collection hero) and the label (defaults to the collection title). Tiles whose collection has no active products are hidden automatically.'
	},
	product_images: {
		label: 'Images',
		definition: 'The gallery, in order — the first is the card image, the second shows on hover. Uploads are resized and stripped of location data. Write alt text that describes the photo for screen readers and search.'
	},
	stock_level: {
		label: 'Stock',
		definition: 'Units on hand. Set an opening count for new variants here; after that, change stock from the adjust button (with a reason) so every movement is logged.'
	},
	session: {
		label: 'Admin Session',
		definition: 'How long you stay signed in: a rolling 30 days by default (a superadmin can change it in Settings, and add an idle timeout). Refunds over the threshold, payouts, user and role changes, settings and forced sign-outs ask for a fresh authenticator code if you haven’t entered one in 12 hours.'
	},
	saved_method: {
		label: 'Saved Payment Method',
		definition: 'A card (or, for operators, an Australian bank account) the customer chose to keep for next time. Stripe holds the actual details — we only store the brand, last four digits and expiry. Operators’ methods belong to the whole organisation: only their org admin can add or remove them, buyers can pay with them. Agents can never use saved methods. Removing one here detaches it in Stripe and is logged.'
	},
	becs_debit: {
		label: 'BECS Direct Debit',
		definition: 'Australian bank-account debit for operators, set up under a Direct Debit Request mandate the org admin accepts. Debits take 2–3 business days to clear; the order stays pending (stock reserved) until they do. A failed debit or cancelled mandate shows on the To-Do list as High.'
	},

	// ── Agentic commerce (PLAN 35–39) ─────────────────────────────
	agent_tiers: {
		label: 'Agent Tiers',
		definition: 'How AI agents can shop here. Tier 0 Discover: anyone reads the catalogue, feeds and policies (no key). Tier 1 Open Checkout: an agent asks for a checkout link and a human pays on Stripe. Tier 2 Delegated Payment: a registered platform (e.g. ChatGPT) pays for the buyer with a one-time Stripe token, using a key you issue here.'
	},
	tier1: {
		label: 'Open Checkout (Tier 1)',
		definition: 'An agent calls create_checkout with SKUs; we price everything ourselves and return a Stripe Checkout link that expires in 24 hours. The buyer opens it and pays. Orders are tagged Agentic, Tier 1, with the agent’s name.'
	},
	tier2: {
		label: 'Delegated Payment (Tier 2)',
		definition: 'A registered agent platform completes the purchase itself with a Stripe Shared Payment Token (single-use, capped to the amount). Every request carries the platform’s API key, a signature made with its signing secret, and an Idempotency-Key.'
	},
	link_conversion: {
		label: 'Link → Paid',
		definition: 'Share of Tier 1 checkout links that turned into a paid order. Low rates usually mean agents create links buyers never open, or prices/shipping surprised them at Stripe.',
		formula: 'Paid orders from links ÷ links created'
	},
	session_conversion: {
		label: 'Session Conversion',
		definition: 'Share of a platform’s Tier 2 checkout sessions that completed with a payment.',
		formula: 'Completed sessions ÷ sessions created'
	},
	agent_platform: {
		label: 'Agent Platform',
		definition: 'A company whose agents buy on behalf of people (e.g. an AI assistant). Each platform gets its own API key and signing secret, its own rate limit, and its orders are reported separately. Revoking a platform stops every request instantly.'
	},
	api_key: {
		label: 'API Key',
		definition: 'Identifies the platform on every request (Authorization: Bearer …). Shown once when created or rotated — we only keep a fingerprint, so a lost key can’t be recovered, only rotated.'
	},
	signing_secret: {
		label: 'Signing Secret',
		definition: 'Proves a request really came from the platform and wasn’t altered: each request is signed with it (HMAC-SHA256 over the timestamp and body). Stored encrypted; shown once. Requests more than 5 minutes old are refused.'
	},
	key_rotation: {
		label: 'Rotate Key',
		definition: 'Issues a new key and signing secret. The old pair keeps working for the overlap you choose (e.g. 24 hours) so the platform can switch without downtime, then stops.'
	},
	rate_limit: {
		label: 'Rate Limit',
		definition: 'The most requests a platform can make per minute before getting “try again” (429) answers. Protects the store from runaway agents.'
	},
	idempotency: {
		label: 'Idempotency Key',
		definition: 'A unique id the platform sends with each action. If the same request is retried (e.g. after a timeout) we replay the original answer instead of doing it twice — so a buyer is never charged twice. Kept 24 hours.'
	},
	feed_quality: {
		label: 'Feed Quality Score',
		definition: 'How ready a product is for AI agents and Google Shopping, out of 100. Points for 3+ images (20), a 150+ character description (15), 3+ specs (15), a Material or Fabric spec (10), a size chart when the product has sizes (15), a Google category (15) and GTINs (10). Below 70 shows on the To-Do list.',
		formula: 'Images 20 · Description 15 · Specs 15 · Material 10 · Size Chart 15 · Category 15 · GTIN 10'
	},
	gtin: {
		label: 'GTIN',
		definition: 'Global Trade Item Number — the barcode number (EAN-13, UPC-A, GTIN-8 or GTIN-14). Optional: without one, feeds tell Google and agents “identifier_exists: no”. You’ll need real GS1 barcodes before selling through marketplaces or wholesale. The last digit is a check digit, so typos are caught.'
	},
	google_category: {
		label: 'Google Category',
		definition: 'Google’s product taxonomy id for this collection (e.g. 212 = Shirts & Tops). Agent feeds and the Google Merchant feed use the most specific category among a product’s collections.'
	},
	agent_traffic: {
		label: 'Agent Traffic',
		definition: 'Requests to the hidden agent endpoints (llms.txt, catalogue, feed, MCP tools, ACP) grouped by the agent that made them — from its MCP client name, platform name or browser signature. Counted in memory, saved each minute.'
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
