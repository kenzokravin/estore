<script lang="ts" module>
	export type Sess = {
		id: string;
		email?: string;
		created_at: string;
		last_seen_at: string;
		expires_at: string;
		user_agent: string | null;
		ip_net: string | null;
		mfa_at?: string | null;
		last_auth_at?: string;
		current?: boolean;
	};

	/** "Chrome · macOS" from a UA string (rough, display only). */
	export function device(ua: string | null): string {
		if (!ua) return 'Unknown device';
		const b = /Edg\//.test(ua) ? 'Edge' : /Firefox\//.test(ua) ? 'Firefox' : /Chrome\//.test(ua) ? 'Chrome' : /Safari\//.test(ua) ? 'Safari' : /curl|HeadlessChrome/i.test(ua) ? 'Script' : 'Browser';
		const os = /iPhone|iPad/.test(ua) ? 'iOS' : /Android/.test(ua) ? 'Android' : /Mac OS X/.test(ua) ? 'macOS' : /Windows/.test(ua) ? 'Windows' : /Linux/.test(ua) ? 'Linux' : '';
		return os ? `${b} · ${os}` : b;
	}
	const rtf = new Intl.RelativeTimeFormat('en-AU', { numeric: 'auto', style: 'short' });
	export function ago(iso: string | null | undefined): string {
		if (!iso) return '—';
		const s = (new Date(iso).getTime() - Date.now()) / 1000;
		const a = Math.abs(s);
		if (a < 60) return 'just now';
		if (a < 3600) return rtf.format(Math.round(s / 60), 'minute');
		if (a < 86400) return rtf.format(Math.round(s / 3600), 'hour');
		return rtf.format(Math.round(s / 86400), 'day');
	}
</script>

<script lang="ts">
	let { items, showEmail = false }: { items: Sess[]; showEmail?: boolean } = $props();
</script>

{#if items.length}
	<div class="a-scroll">
		<table class="a-table sl">
			<thead><tr>{#if showEmail}<th>Admin</th>{/if}<th>Device</th><th>Network</th><th>Signed In</th><th>Last Seen</th><th>Expires</th></tr></thead>
			<tbody>
				{#each items as s (s.id)}
					<tr>
						{#if showEmail}<td>{s.email}{#if s.current}<span class="you">This Session</span>{/if}</td>{/if}
						<td>{device(s.user_agent)}{#if !showEmail && s.current}<span class="you">This Session</span>{/if}</td>
						<td class="mono">{s.ip_net ?? '—'}</td>
						<td class="mono">{ago(s.created_at)}</td>
						<td class="mono">{ago(s.last_seen_at)}</td>
						<td class="mono">{ago(s.expires_at)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{:else}
	<p class="none">No active sessions.</p>
{/if}

<style>
	.sl td,
	.sl th {
		font-size: 12px;
	}
	.you {
		margin-left: 8px;
		font-size: 9px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		padding: 2px 6px;
		background: var(--accent);
		color: var(--white);
	}
	.none {
		margin: 0;
		font-size: 12px;
		color: var(--grey-2);
	}
</style>
