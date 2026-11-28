<!-- Accepted payment methods. Inline SVG only (CSP img-src is self). 38×24 tiles, brand colours. -->
<ul class="pay" aria-label="Accepted Payment Methods">
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="Visa"><title>Visa</title>
			<rect x=".5" y=".5" width="37" height="23" rx="3" fill="#fff" stroke="#d9d9d5" />
			<text x="19" y="16.4" text-anchor="middle" fill="#1a1f71" font-size="11" font-weight="800" font-style="italic" letter-spacing="-.3">VISA</text>
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="Mastercard"><title>Mastercard</title>
			<rect x=".5" y=".5" width="37" height="23" rx="3" fill="#fff" stroke="#d9d9d5" />
			<circle cx="15" cy="12" r="7" fill="#eb001b" />
			<circle cx="23" cy="12" r="7" fill="#f79e1b" />
			<path d="M19 6.26a7 7 0 0 1 0 11.48 7 7 0 0 1 0-11.48Z" fill="#ff5f00" />
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="American Express"><title>American Express</title>
			<rect width="38" height="24" rx="3" fill="#006fcf" />
			<text x="19" y="15.6" text-anchor="middle" fill="#fff" font-size="8.6" font-weight="800" letter-spacing=".4">AMEX</text>
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="Apple Pay"><title>Apple Pay</title>
			<rect width="38" height="24" rx="3" fill="#000" />
			<path
				fill="#fff"
				d="M11.7 9.15c.55 0 1.2-.46 1.9-.46.98 0 1.62.56 1.98 1.06-.9.55-1.3 1.3-1.3 2.2 0 1.08.62 1.88 1.48 2.24-.25.74-.6 1.36-1 1.9-.45.6-.9.98-1.42.98-.6 0-.82-.38-1.6-.38-.8 0-1.05.38-1.62.38-.56 0-1-.44-1.46-1.08-.62-.88-1.06-2.1-1.06-3.3 0-1.9 1.18-3.02 2.36-3.02.6 0 1.18.46 1.74.46ZM13.5 6.4c.05.62-.18 1.2-.54 1.62-.37.44-.92.74-1.48.7-.06-.6.2-1.2.54-1.58.36-.42.96-.72 1.48-.74Z"
			/>
			<text x="17.4" y="15.3" fill="#fff" font-size="8.4" font-weight="600" letter-spacing="-.1">Pay</text>
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="Google Pay"><title>Google Pay</title>
			<rect x=".5" y=".5" width="37" height="23" rx="3" fill="#fff" stroke="#d9d9d5" />
			<text x="6.4" y="15.4" font-size="8.6" font-weight="600"><tspan fill="#4285f4">G</tspan><tspan fill="#5f6368" dx="1.4">Pay</tspan></text>
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="PayPal"><title>PayPal</title>
			<rect x=".5" y=".5" width="37" height="23" rx="3" fill="#fff" stroke="#d9d9d5" />
			<text x="19" y="15.2" text-anchor="middle" font-size="8" font-weight="800" font-style="italic" letter-spacing="-.2"><tspan fill="#003087">Pay</tspan><tspan fill="#0070e0">Pal</tspan></text>
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="Afterpay"><title>Afterpay</title>
			<rect width="38" height="24" rx="3" fill="#b2fce4" />
			<text x="19" y="14.8" text-anchor="middle" fill="#000" font-size="6.8" font-weight="800" letter-spacing="-.2">afterpay</text>
		</svg>
	</li>
	<li>
		<svg viewBox="0 0 38 24" role="img" aria-label="Link by Stripe"><title>Link</title>
			<rect width="38" height="24" rx="3" fill="#00d66f" />
			<text x="19" y="15.6" text-anchor="middle" fill="#011e0f" font-size="9" font-weight="800" letter-spacing="-.2">link</text>
		</svg>
	</li>
</ul>

<style>
	.pay {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	li {
		display: block;
		line-height: 0;
	}
	svg {
		display: block;
		width: 38px;
		height: 24px;
		font-family: var(--font-body);
	}
</style>
