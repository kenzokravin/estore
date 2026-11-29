/**
 * Animated show/hide for a disclosure panel (same feel as `smoothDetails`). Owns the panel's `hidden`
 * attribute after mount — render the initial state in markup, then let the action drive it.
 *
 *   accordion: height + padding ease open/closed with a content fade.
 *   tab mode:  the incoming panel fades/lifts in; the outgoing one hides at once (one panel visible).
 */
type Opts = { show: boolean; accordion: boolean; ms?: number };

export function collapse(el: HTMLElement, opts: Opts) {
	const ease = 'cubic-bezier(0.2, 0, 0, 1)';
	let anim: Animation | null = null;
	let current = opts.show;
	el.hidden = !current;

	function stop() {
		anim?.cancel();
		anim = null;
		el.style.overflow = '';
	}

	function apply({ show, accordion, ms = 200 }: Opts) {
		if (show === current) return;
		current = show;
		const from = el.hidden ? 0 : el.offsetHeight; // mid-animation height when reversing
		stop();
		if (!accordion) {
			el.hidden = !show;
			if (show) anim = el.animate({ opacity: [0, 1], transform: ['translateY(6px)', 'none'] }, { duration: ms, easing: ease });
			return;
		}
		el.hidden = false;
		const cs = getComputedStyle(el);
		const full = { height: `${el.offsetHeight}px`, paddingTop: cs.paddingTop, paddingBottom: cs.paddingBottom, opacity: 1 };
		const shut = { height: '0px', paddingTop: '0px', paddingBottom: '0px', opacity: 0 };
		const startAt = show ? { ...shut, height: `${from}px` } : { ...full, height: `${from || el.offsetHeight}px` };
		el.style.overflow = 'hidden';
		anim = el.animate([startAt, show ? full : shut], { duration: ms, easing: ease });
		anim.onfinish = () => {
			if (!show) el.hidden = true;
			stop();
		};
	}

	return {
		update: apply,
		destroy: stop
	};
}
