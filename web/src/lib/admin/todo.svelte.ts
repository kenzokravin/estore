// Dashboard To-Do (FINANCE 31–34): shared between the dashboard panel and the sidebar badge.
import { adm } from './api';

export type Urgency = 'critical' | 'high' | 'normal' | 'low';
export type TodoItem = {
	fingerprint: string;
	urgency: Urgency;
	source: string;
	title: string;
	detail: string;
	issued_at: string | null;
	href: string;
	entity_type: string;
	entity_id: string;
	cleared: null | { action: 'dismiss' | 'snooze'; until: string | null; at: string; by: string | null };
};
export type TodoList = { items: TodoItem[]; counts: Record<Urgency, number>; cleared: number; computed_at: string };

export const URGENCY: Urgency[] = ['critical', 'high', 'normal', 'low'];
export const URGENCY_LABEL: Record<Urgency, string> = { critical: 'Critical', high: 'High', normal: 'Normal', low: 'Low' };

export const todo = $state<{ data: TodoList | null; error: string | null; loading: boolean }>({ data: null, error: null, loading: false });

let inflight: Promise<void> | null = null;
let last = 0;

/** Refetch (api caches 30 s); `force` skips the client-side 15 s throttle. */
export function refreshTodo(force = false): Promise<void> {
	if (inflight) return inflight;
	if (!force && Date.now() - last < 15_000 && todo.data) return Promise.resolve();
	todo.loading = true;
	inflight = adm
		.get<TodoList>('/todo')
		.then((d) => {
			todo.data = d;
			todo.error = null;
			last = Date.now();
		})
		.catch((e) => {
			todo.error = (e as Error).message;
		})
		.finally(() => {
			todo.loading = false;
			inflight = null;
		});
	return inflight;
}

export async function todoAction(fp: string, action: 'dismiss' | 'snooze' | 'restore', days?: number) {
	const path = `/todo/${encodeURIComponent(fp)}/${action === 'snooze' ? 'snooze' : 'dismiss'}`;
	if (action === 'restore') await adm.del(path);
	else if (action === 'snooze') await adm.post(path, { days });
	else await adm.post(path);
	await refreshTodo(true);
}

/** Bulk Done / Restore for exactly the items the user is looking at. */
export async function todoBulk(action: 'dismiss' | 'restore', fingerprints: string[]) {
	const r = await adm.post<{ dismissed?: number; restored?: number; skipped: number }>(`/todo/${action === 'dismiss' ? 'dismiss-all' : 'restore-all'}`, { fingerprints });
	await refreshTodo(true);
	return r;
}

/** Sidebar badge: critical + high in accent, otherwise grey with the full open count. */
export function badge(d: TodoList | null): { n: number; hot: boolean } | null {
	if (!d) return null;
	const hot = d.counts.critical + d.counts.high;
	if (hot) return { n: hot, hot: true };
	const rest = d.counts.normal + d.counts.low;
	return rest ? { n: rest, hot: false } : null;
}
