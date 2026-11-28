<script lang="ts">
	import { onMount } from 'svelte';
	import Icon from './Icon.svelte';
	import Info from './Info.svelte';
	import Star from '$lib/components/Star.svelte';
	import { todo, refreshTodo, todoAction, todoBulk, URGENCY, URGENCY_LABEL, type TodoItem, type Urgency } from './todo.svelte';

	let { demo = false }: { demo?: boolean } = $props();

	let showCleared = $state(false);
	let filter = $state<Urgency | null>(null);
	let snoozing = $state<string | null>(null);
	let busy = $state<string | null>(null);
	let err = $state<string | null>(null);

	onMount(() => {
		if (!demo) refreshTodo(true);
	});

	const items = $derived(todo.data?.items ?? []);
	const visible = $derived(items.filter((i) => (showCleared ? true : !i.cleared) && (!filter || i.urgency === filter)));
	const groups = $derived(URGENCY.map((u) => ({ u, items: visible.filter((i) => i.urgency === u) })).filter((g) => g.items.length));
	const open = $derived(items.filter((i) => !i.cleared).length);
	// Bulk actions act on exactly what's on screen (current filter), never on items the user hasn't seen.
	const clearable = $derived(visible.filter((i) => !i.cleared));
	const restorable = $derived(visible.filter((i) => i.cleared));
	const critCount = $derived(clearable.filter((i) => i.urgency === 'critical').length);
	let confirming = $state<null | 'ask' | 'critical'>(null);
	let bulkMsg = $state<string | null>(null);
	async function bulk(action: 'dismiss' | 'restore') {
		const list = (action === 'dismiss' ? clearable : restorable).map((i) => i.fingerprint);
		busy = 'bulk';
		err = bulkMsg = null;
		try {
			const r = await todoBulk(action, list);
			const n = action === 'dismiss' ? r.dismissed : r.restored;
			bulkMsg = `${action === 'dismiss' ? 'Cleared' : 'Restored'} ${n} item${n === 1 ? '' : 's'}${r.skipped ? ` · ${r.skipped} had already changed` : ''}.`;
			confirming = null;
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = null;
		}
	}
	$effect(() => {
		void filter;
		void showCleared;
		confirming = null;
	});

	const rtf = new Intl.RelativeTimeFormat('en-AU', { numeric: 'auto', style: 'short' });
	function rel(iso: string | null): string {
		if (!iso) return '';
		const s = (new Date(iso).getTime() - Date.now()) / 1000;
		const a = Math.abs(s);
		if (a < 60) return 'just now';
		if (a < 3600) return rtf.format(Math.round(s / 60), 'minute');
		if (a < 86400) return rtf.format(Math.round(s / 3600), 'hour');
		if (a < 86400 * 30) return rtf.format(Math.round(s / 86400), 'day');
		if (a < 86400 * 365) return rtf.format(Math.round(s / (86400 * 30)), 'month');
		return rtf.format(Math.round(s / (86400 * 365)), 'year');
	}
	const abs = (iso: string | null) =>
		iso ? new Date(iso).toLocaleString('en-AU', { timeZone: 'Australia/Sydney', dateStyle: 'medium', timeStyle: 'short' }) : '';
	const short = (iso: string | null) => (iso ? new Date(iso).toLocaleDateString('en-AU', { timeZone: 'Australia/Sydney', day: 'numeric', month: 'short' }) : '');

	async function act(i: TodoItem, action: 'dismiss' | 'snooze' | 'restore', days?: number) {
		busy = i.fingerprint;
		err = null;
		try {
			await todoAction(i.fingerprint, action, days);
			snoozing = null;
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = null;
		}
	}
	const external = (href: string) => href.startsWith('mailto:');
</script>

<section class="todo" aria-labelledby="todo-h">
	<header class="t-head">
		<div class="t-title">
			<h2 id="todo-h">To-Do<Info term="todo" /></h2>
			<p class="sub">{#if todo.data}{open} open{#if todo.data.cleared} · {todo.data.cleared} cleared{/if}{:else if todo.loading}Checking…{/if}</p>
		</div>
		<div class="t-acts">
			<label class="check toggle"><input type="checkbox" bind:checked={showCleared} /> Show Cleared</label>
			{#if showCleared && restorable.length}
				<button class="act" disabled={busy === 'bulk'} onclick={() => bulk('restore')}><Icon name="undo" size={14} /><span>Restore All ({restorable.length})</span></button>
			{/if}
			<button class="act" disabled={!clearable.length || busy === 'bulk' || !!confirming} onclick={() => (confirming = 'ask')}><Icon name="check" size={14} /><span>Clear All</span></button>
		</div>
	</header>
	{#if confirming}
		<div class="confirm" role="alertdialog" aria-labelledby="clr-q">
			<p id="clr-q">
				Clear {clearable.length} item{clearable.length === 1 ? '' : 's'}? They’ll come back only if they get worse or a new issue appears.
				{#if critCount}<strong class="crit">{critCount} {critCount === 1 ? 'is' : 'are'} Critical.</strong>{/if}
			</p>
			<div class="c-acts">
				{#if critCount && confirming === 'ask'}
					<button class="act" onclick={() => (confirming = 'critical')}>Continue</button>
				{:else if critCount}
					<button class="act danger" disabled={busy === 'bulk'} onclick={() => bulk('dismiss')}>Clear Including Critical</button>
				{:else}
					<button class="act fix" disabled={busy === 'bulk'} onclick={() => bulk('dismiss')}>Clear {clearable.length}</button>
				{/if}
				<button class="act" onclick={() => (confirming = null)}>Cancel</button>
			</div>
		</div>
	{/if}
	{#if bulkMsg}<p class="bulk-msg" role="status">{bulkMsg}</p>{/if}

	<div class="counts" role="group" aria-label="Filter by urgency">
		{#each URGENCY as u (u)}
			{@const n = todo.data?.counts[u] ?? 0}
			<button class="cnt {u}" class:on={filter === u} class:zero={!n} aria-pressed={filter === u} onclick={() => (filter = filter === u ? null : u)}>
				<span class="n">{n}</span><span class="l">{URGENCY_LABEL[u]}</span>
			</button>
		{/each}
	</div>

	{#if err}<p class="notice err">{err}</p>{/if}
	{#if todo.error && !todo.data}<p class="notice err">{todo.error}</p>{/if}

	{#if !todo.data && todo.loading}
		<div class="skel" aria-hidden="true">{#each [0, 1, 2] as k (k)}<div></div>{/each}</div>
	{:else if todo.data && !groups.length}
		<div class="empty">
			<span class="star"><Star /></span>
			<p class="e-title">{filter ? `No ${URGENCY_LABEL[filter]} Items` : 'All Clear'}</p>
			<p class="e-sub">{filter ? 'Nothing at this urgency right now.' : 'Nothing needs attention. New issues show up here automatically and clear themselves once fixed.'}</p>
		</div>
	{:else}
		{#each groups as g (g.u)}
			<div class="grp">
				<p class="grp-h"><span class="dot {g.u}"></span>{URGENCY_LABEL[g.u]} <span class="grp-n">{g.items.length}</span></p>
				<ul>
					{#each g.items as i (i.fingerprint)}
						<li class="row" class:cleared={!!i.cleared}>
							<span class="chip {i.urgency}">{URGENCY_LABEL[i.urgency]}</span>
							<div class="txt">
								<a class="title" href={i.href} target={external(i.href) ? '_blank' : undefined} rel={external(i.href) ? 'noopener noreferrer' : undefined}>{i.title}</a>
								{#if i.detail}<p class="detail">{i.detail}</p>{/if}
								{#if i.cleared}
									<p class="state">
										{#if i.cleared.action === 'snooze'}<Icon name="clock" size={12} /> Snoozed until {short(i.cleared.until)}{:else}<Icon name="check" size={12} /> Done{/if}{#if i.cleared.by} · {i.cleared.by}{/if}
									</p>
								{/if}
							</div>
							<time class="when" datetime={i.issued_at ?? undefined} title={abs(i.issued_at)}>{rel(i.issued_at)}</time>
							<div class="acts">
								{#if i.cleared}
									<button class="act" disabled={busy === i.fingerprint} onclick={() => act(i, 'restore')}><Icon name="undo" size={14} /><span>Restore</span></button>
								{:else if snoozing === i.fingerprint}
									<span class="snz" role="group" aria-label="Snooze for">
										<button class="act" disabled={busy === i.fingerprint} onclick={() => act(i, 'snooze', 1)}>1 Day</button>
										<button class="act" disabled={busy === i.fingerprint} onclick={() => act(i, 'snooze', 7)}>1 Week</button>
										<button class="act icon" aria-label="Cancel snooze" onclick={() => (snoozing = null)}><Icon name="close" size={12} /></button>
									</span>
								{:else}
									<a class="act fix" href={i.href} target={external(i.href) ? '_blank' : undefined} rel={external(i.href) ? 'noopener noreferrer' : undefined}><span>{external(i.href) ? 'Reply' : 'Fix'}</span><Icon name="arrow" size={14} /></a>
									<button class="act" disabled={busy === i.fingerprint} onclick={() => act(i, 'dismiss')} aria-label="Mark “{i.title}” done"><Icon name="check" size={14} /><span>Done</span></button>
									<button class="act" onclick={() => (snoozing = i.fingerprint)} aria-label="Snooze “{i.title}”"><Icon name="clock" size={14} /><span>Snooze</span></button>
								{/if}
							</div>
						</li>
					{/each}
				</ul>
			</div>
		{/each}
	{/if}
</section>

<style>
	.todo {
		border: 1px solid var(--ink);
		margin-bottom: 28px;
		background: var(--white);
	}
	.t-head {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 16px;
		padding: 18px 20px 14px;
	}
	.t-head h2 {
		font-size: 22px;
		display: flex;
		align-items: center;
	}
	.sub {
		margin: 6px 0 0;
		font-size: 12px;
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
	}
	.t-acts {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
		justify-content: flex-end;
	}
	.confirm {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 16px;
		flex-wrap: wrap;
		margin: 0 20px 14px;
		padding: 12px 14px;
		background: var(--grey-1);
		border-left: 2px solid var(--ink);
		font-size: 13px;
	}
	.confirm p {
		margin: 0;
	}
	.crit {
		color: var(--accent);
		margin-left: 4px;
	}
	.c-acts {
		display: flex;
		gap: 6px;
	}
	.act.danger {
		background: var(--accent);
		border-color: var(--accent);
		color: var(--white);
	}
	.bulk-msg {
		margin: 0 20px 12px;
		font-size: 12px;
		color: var(--grey-2);
	}
	.toggle {
		font-size: 12px;
		white-space: nowrap;
	}
	.counts {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		border-top: 1px solid var(--grey-3);
		border-bottom: 1px solid var(--grey-3);
	}
	.cnt {
		display: flex;
		align-items: baseline;
		gap: 8px;
		padding: 12px 20px;
		border: 0;
		border-right: 1px solid var(--grey-3);
		background: var(--white);
		cursor: pointer;
		text-align: left;
		transition: background var(--dur-fast) var(--ease);
	}
	.cnt:last-child {
		border-right: 0;
	}
	.cnt:hover {
		background: var(--grey-1);
	}
	.cnt.on {
		background: var(--ink);
		color: var(--white);
	}
	.cnt .n {
		font-family: var(--font-head);
		font-size: 24px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
		line-height: 1;
	}
	.cnt.critical:not(.zero) .n {
		color: var(--accent);
	}
	.cnt.zero .n {
		color: var(--grey-3);
	}
	.cnt.on .n {
		color: var(--white) !important;
	}
	.cnt .l {
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	.cnt.on .l {
		color: var(--grey-3);
	}
	.grp {
		padding: 4px 0 8px;
	}
	.grp + .grp {
		border-top: 1px solid var(--grey-3);
	}
	.grp-h {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 0;
		padding: 14px 20px 6px;
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	.grp-n {
		font-variant-numeric: tabular-nums;
		color: var(--ink);
	}
	.dot {
		width: 8px;
		height: 8px;
		background: var(--grey-3);
	}
	.dot.critical {
		background: var(--accent);
	}
	.dot.high {
		background: var(--ink);
	}
	.dot.normal {
		background: var(--white);
		box-shadow: inset 0 0 0 1.5px var(--ink);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 76px minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 16px;
		padding: 10px 20px;
		transition: background var(--dur-fast) var(--ease);
	}
	.row:hover {
		background: var(--grey-1);
	}
	.row.cleared {
		opacity: 0.55;
	}
	.chip {
		justify-self: start;
		font-size: 9px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		padding: 3px 7px;
		border: 1px solid var(--grey-3);
		color: var(--grey-2);
		white-space: nowrap;
	}
	.chip.critical {
		background: var(--accent);
		border-color: var(--accent);
		color: var(--white);
	}
	.chip.high {
		background: var(--ink);
		border-color: var(--ink);
		color: var(--white);
	}
	.chip.normal {
		border-color: var(--ink);
		color: var(--ink);
	}
	.txt {
		min-width: 0;
	}
	.title {
		font-size: 14px;
		font-weight: 500;
	}
	.title:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.detail,
	.state {
		margin: 2px 0 0;
		font-size: 12px;
		color: var(--grey-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
	.state {
		display: flex;
		align-items: center;
		gap: 4px;
		color: var(--ink);
	}
	.when {
		font-size: 12px;
		color: var(--grey-2);
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
	.acts,
	.snz {
		display: flex;
		gap: 4px;
		justify-content: flex-end;
	}
	.act {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 10px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		color: var(--ink);
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.04em;
		cursor: pointer;
		white-space: nowrap;
		transition:
			border-color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.act:hover {
		border-color: var(--ink);
	}
	.act.fix {
		background: var(--ink);
		border-color: var(--ink);
		color: var(--white);
	}
	.act.fix:hover {
		background: var(--accent);
		border-color: var(--accent);
	}
	.act.icon {
		padding: 0 8px;
	}
	.act:disabled {
		opacity: 0.4;
		cursor: progress;
	}
	.empty {
		display: grid;
		justify-items: center;
		gap: 6px;
		padding: 40px 20px 44px;
		text-align: center;
	}
	.empty .star {
		color: var(--accent);
		font-size: 22px;
	}
	.e-title {
		margin: 6px 0 0;
		font-family: var(--font-head);
		font-weight: 600;
		text-transform: uppercase;
		font-size: 18px;
	}
	.e-sub {
		margin: 0;
		max-width: 420px;
		font-size: 13px;
		color: var(--grey-2);
	}
	.skel {
		display: grid;
		gap: 10px;
		padding: 16px 20px 20px;
	}
	.skel div {
		height: 38px;
		background: var(--grey-1);
	}
	@media (max-width: 900px) {
		.row {
			grid-template-columns: 70px minmax(0, 1fr) auto;
		}
		.acts {
			grid-column: 2 / -1;
			justify-content: flex-start;
		}
	}
	@media (max-width: 560px) {
		.t-head,
		.row,
		.grp-h {
			padding-left: 14px;
			padding-right: 14px;
		}
		.counts {
			grid-template-columns: repeat(2, 1fr);
		}
		.cnt {
			padding: 10px 14px;
		}
		.cnt:nth-child(2) {
			border-right: 0;
		}
		.cnt:nth-child(-n + 2) {
			border-bottom: 1px solid var(--grey-3);
		}
		.row {
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 8px 12px;
		}
		.chip {
			grid-column: 1;
		}
		.when {
			grid-column: 2;
			grid-row: 1;
		}
		.txt,
		.acts {
			grid-column: 1 / -1;
		}
		.detail {
			white-space: normal;
		}
	}
</style>
