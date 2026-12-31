<script lang="ts">
	/* Akses server untuk pelanggan Colocation dengan vRouter: login, dan isian IP Akses Privat. */
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { getJson, postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';

	type A = { vrouter: boolean; os: string; vr_ip: string; vr_user: string; has_password: boolean; private_ip: string; confirmed: boolean };
	let { id }: { id: string } = $props();
	let a = $state<A | null>(null);
	let ip = $state('');
	let pass = $state('');
	let busy = $state(false);
	async function load() {
		try { a = await getJson<A>(`/user/docs/${id}/access`); ip = a.private_ip ?? ''; } catch { a = null; }
	}
	onMount(load);
	async function show() {
		try { pass = (await getJson<{ password: string }>(`/user/docs/${id}/access/password`)).password; } catch { toast(t('This password is not available to you.'), 'error'); }
	}
	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm(`/user/docs/${id}/private-ip`, { private_ip: ip });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) load();
	}
</script>

{#if a?.vrouter}
	<section class="wz-card">
		<CardHead title={t('Server Access')} sub="vRouter {a.os}" />
		<dl class="kv"><dt>{t('Management IP')}</dt><dd>{a.vr_ip || '-'}</dd><dt>Username</dt><dd>{a.vr_user || '-'}</dd></dl>
		{#if a.has_password}<div class="row"><code>{pass || '••••••••'}</code><button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={show}>{t('Show')}</button></div>{/if}
		{#if a.confirmed}
			<dl class="kv"><dt>{t('Private access IP')}</dt><dd>{a.private_ip}</dd></dl>
			<div><Badge tone="success" text={t('Confirmed')} /></div>
		{:else}
			<form class="stack" onsubmit={save}>
				<label class="wz-field"><span class="wz-label">{t('Private access IP')}</span><input class="wz-input" maxlength="120" required placeholder="192.168.10.1/24" bind:value={ip} /><span class="wz-hint">{t('The IP address used towards your servers. Our technician confirms it with you.')}</span></label>
				<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}>{t('Save')}</button></div>
			</form>
		{/if}
	</section>
{/if}
