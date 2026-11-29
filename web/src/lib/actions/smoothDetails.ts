/**
 * Smooth open/close for a native <details> (PLAN 69): animates the element's height between the summary
 * and the full content, and fades the content, instead of snapping. Native semantics stay intact
 * (keyboard, find-in-page, `open` attribute, works without JS — the action only enhances clicks).
 *
 *   <details use:smoothDetails> <summary>…</summary> … </details>
 */
export function smoothDetails(el: HTMLDetailsElement, opts: { ms?: number } = {}) {
	const ms = opts.ms ?? 200;
	const ease = 'cubic-bezier(0.2, 0, 0, 1)';
	const summary = el.querySelector(':scope > summary') as HTMLElement | null;
	if (!summary) return;
	let anim: Animation | null = null;
	let fades: Animation[] = [];
	let closing = false;

	const body = () => [...el.children].filter((c) => c !== summary) as HTMLElement[];
	function stop() {
		anim?.cancel();
		fades.forEach((f) => f.cancel());
		fades = [];
		anim = null;
		el.style.overflow = '';
	}
	/** Height the element has when closed / open, measured synchronously (no paint in between). */
	function heightWhen(open: boolean) {
		const was = el.open;
		el.open = open;
		const h = el.offsetHeight;
		el.open = was;
		return h;
	}

	function onclick(e: MouseEvent) {
		e.preventDefault();
		const start = el.offsetHeight; // current visual height, even mid-animation
		const opening = closing || !el.open;
		stop();
		closing = !opening;
		el.toggleAttribute('data-closing', closing); // lets CSS flip the −/+ marker at the start of a close
		const end = heightWhen(opening);
		el.open = true; // keep content rendered while it animates
		el.style.overflow = 'hidden';
		fades = body().map((c) => c.animate({ opacity: opening ? [0, 1] : [1, 0] }, { duration: ms, easing: ease, fill: 'forwards' }));
		anim = el.animate({ height: [`${start}px`, `${end}px`] }, { duration: ms, easing: ease });
		anim.onfinish = () => {
			if (!opening) el.open = false;
			closing = false;
			el.removeAttribute('data-closing');
			stop();
		};
	}

	summary.addEventListener('click', onclick);
	return {
		destroy() {
			summary.removeEventListener('click', onclick);
			stop();
		}
	};
}
