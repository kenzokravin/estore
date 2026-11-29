<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	let { data } = $props();
</script>

<div class="a-page">
	<header class="a-head"><div><p class="label">Account</p><h1>Security</h1></div></header>
	<div class="a-grid">
		<section class="a-card">
			<h2>Two-Factor Authentication<Info term="totp" /></h2>
			{#if data.me?.totp_enabled}
				<p><span class="pill on">On</span> Your account requires an authenticator code at sign-in.</p>
				<p class="hint">Re-enrolling needs a code from your current authenticator, then generates a new secret and signs out your other sessions. Each code works once. Lost your device? Ask the owner to reset your account.</p>
				<div><a class="btn ghost a-btn" href="/admin/security/totp">Re-Enrol Authenticator</a></div>
			{:else}
				<p><span class="pill draft">Off</span> Required for every admin account.</p>
				<div><a class="btn a-btn" href="/admin/security/totp">Set Up Authenticator</a></div>
			{/if}
		</section>
		<section class="a-card">
			<h2>Session<Info term="session" /></h2>
			<p class="mono email">{data.me?.email}</p>
			<p class="hint">Admin sessions last a rolling 30 days by default; sensitive actions ask for a fresh authenticator code every 12 hours. Recent sign-ins are in Logins (superadmin).</p>
		</section>
	</div>
</div>

<style>
	p {
		margin: 0;
	}
	.email {
		overflow-wrap: anywhere; /* long addresses wrap instead of widening the card */
	}
	.hint {
		font-size: 13px;
		color: var(--grey-2);
	}
</style>
