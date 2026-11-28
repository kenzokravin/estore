// S21 step-up: sensitive admin actions answer 403 `step_up_required`; api.ts asks here for a fresh
// TOTP code (StepUp.svelte in the admin layout renders the prompt), then retries the request.
export const stepUp = $state<{ open: boolean; error: string | null }>({ open: false, error: null });

let waiters: ((ok: boolean) => void)[] = [];

export function requestStepUp(): Promise<boolean> {
	stepUp.open = true;
	stepUp.error = null;
	return new Promise((r) => waiters.push(r));
}

export function resolveStepUp(ok: boolean) {
	stepUp.open = false;
	const w = waiters;
	waiters = [];
	w.forEach((f) => f(ok));
}
