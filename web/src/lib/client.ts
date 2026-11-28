// Browser-side calls go same-origin to /api (Caddy in prod, vite proxy in dev).
import type { ApiError } from './types';

export class ApiFail extends Error {
	constructor(public status: number, public code: string, message: string) {
		super(message);
	}
}

export async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
	let res: Response;
	try {
		res = await fetch(path, {
			method,
			credentials: 'same-origin',
			headers: body !== undefined ? { 'content-type': 'application/json' } : undefined,
			body: body !== undefined ? JSON.stringify(body) : undefined
		});
	} catch {
		throw new ApiFail(0, 'offline', 'Can’t reach the store right now. Try again shortly.');
	}
	if (!res.ok) {
		let err: ApiError | null = null;
		try {
			err = await res.json();
		} catch {
			/* non-json */
		}
		throw new ApiFail(res.status, err?.error.code ?? 'error', err?.error.message ?? `Request failed (${res.status})`);
	}
	if (res.status === 204) return undefined as T;
	return (await res.json()) as T;
}
