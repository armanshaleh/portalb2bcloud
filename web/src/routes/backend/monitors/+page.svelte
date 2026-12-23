<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Monitor Jaringan staf (board kanvas monitors)
	 * [Koneksi Uptime Kuma — superuser: URL webhook + token, salin] → [form Tambah Monitor, dibuka dari tombol] → baris judul
	 *   "Monitor N" + Tambah Monitor → grid g3 kartu monitor (Kuma #, jumlah pelanggan, Pengaturan & Akses). Muat ulang 30 detik.
	 */
	import '$lib/pages/monitors.css';
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import MonitorCard from '$lib/wz/MonitorCard.svelte';
	import type { Mon } from '$lib/monitor';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Data = { monitors: Mon[]; webhook_url: string; kuma_key: string | null };
	const pd = new PageData<Data>(() => '/backend/monitors');
	onMount(() => { pd.load(); const i = setInterval(() => pd.load(true), 30_000); return () => clearInterval(i); });
	const d = $derived(pd.data);
	let addOpen = $state(false);
	let f = $state({ name: '', location: '', category: 'FACILITY', kuma_id: '', is_active: true });
	let busy = $state(false);
	async function add(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/backend/monitors', { name: f.name, location: f.location, category: f.category, kuma_id: f.kuma_id, is_active: f.is_active ? '1' : undefined });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { addOpen = false; f = { name: '', location: '', category: 'FACILITY', kuma_id: '', is_active: true }; pd.load(true); }
	}
	const copy = (v: string) => { navigator.clipboard?.writeText(v); toast(t('Copied'), 'success'); };
	let showKey = $state(false);
	let newKey = $state('');
	let editKey = $state(false);
	const header = (v: string) => `{"Authorization": "Bearer ${v}"}`;
	async function saveKey(token: string) {
		busy = true;
		const res = await postForm('/backend/monitors/token', { token });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { newKey = ''; editKey = false; pd.load(true); }
	}
</script>

<div class="pg-monitors" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g3">{#each [0, 1, 2] as i (i)}<section class="wz-card wz-skel" style="height: 240px"></section>{/each}</div>
	{:else if d}
		{#if session.me?.user.is_superuser}
			<section class="wz-card">
				<CardHead title={t('Uptime Kuma Connection')} />
				<div class="stack">
					<p class="muted">{t('In Uptime Kuma, add a Webhook notification (application/json) with the URL below, then paste the Authorization header. Attach that notification to each monitor and enter its Kuma ID here.')}</p>
					<div class="f2">
						<label class="wz-field"><span class="wz-label">{t('Webhook URL')}</span><div class="row" style="flex-wrap: nowrap"><input class="wz-input" type="text" value={d.webhook_url} readonly /><button class="wz-btn wz-btn--outline" type="button" onclick={() => copy(d.webhook_url)}><Icon name="copy" class="wz-icon" />{t('Copy')}</button></div></label>
						<div class="wz-field"><span class="wz-label">{t('Token')}</span>
							{#if d.kuma_key && !editKey}
								<div class="row" style="flex-wrap: nowrap"><input class="wz-input" type={showKey ? 'text' : 'password'} value={d.kuma_key} aria-label={t('Token')} readonly /><button class="wz-iconbtn" type="button" aria-label={t(showKey ? 'Hide' : 'Show')} onclick={() => (showKey = !showKey)}><Icon name={showKey ? 'eye-off' : 'eye'} class="wz-icon" /></button><button class="wz-btn wz-btn--outline" type="button" onclick={() => copy(d.kuma_key ?? '')}><Icon name="copy" class="wz-icon" />{t('Copy')}</button><button class="wz-btn wz-btn--outline" type="button" onclick={() => (editKey = true)}>{t('Replace')}</button></div>
							{:else}
								<form class="row" onsubmit={(e) => { e.preventDefault(); saveKey(newKey); }}><input class="wz-input" style="flex: 1 1 220px" bind:value={newKey} placeholder={t('Type a token (at least 16 characters)')} aria-label={t('Token')} minlength="16" maxlength="200" autocomplete="off" required /><button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => saveKey('')}>{t('Generate Automatically')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}>{t('Save')}</button>{#if d.kuma_key}<button class="wz-btn wz-btn--ghost" type="button" onclick={() => (editKey = false)}>{t('Cancel')}</button>{/if}</form>
							{/if}
						</div>
					</div>
					{#if d.kuma_key && !editKey}
						<div class="wz-field"><span class="wz-label">{t('Header for Uptime Kuma')}</span><div class="row" style="flex-wrap: nowrap"><input class="wz-input" type="text" value={header(showKey ? d.kuma_key : '••••••••')} aria-label={t('Header for Uptime Kuma')} readonly /><button class="wz-btn wz-btn--outline" type="button" onclick={() => copy(header(d.kuma_key ?? ''))}><Icon name="copy" class="wz-icon" />{t('Copy')}</button></div></div>
					{/if}
				</div>
			</section>
		{/if}
		{#if addOpen}
			<section class="wz-card">
				<CardHead title={t('Add Monitor')} />
				<form class="stack" onsubmit={add}>
					<div class="f2">
						<label class="wz-field"><span class="wz-label">{t('Name')}</span><input class="wz-input" bind:value={f.name} placeholder="Core Switch DC-1" maxlength="120" required /></label>
						<label class="wz-field"><span class="wz-label">{t('Location')}</span><input class="wz-input" bind:value={f.location} placeholder="DC-1 Jakarta" maxlength="120" /></label>
						<label class="wz-field"><span class="wz-label">{t('Category')}</span><select class="wz-input" bind:value={f.category}><option value="FACILITY">{t('Facility / global')}</option><option value="DEDICATED">{t('Dedicated (client)')}</option><option value="TRANSIT">{t('Transit / peering')}</option></select></label>
						<label class="wz-field"><span class="wz-label">{t('Uptime Kuma Monitor ID')}</span><input class="wz-input" bind:value={f.kuma_id} inputmode="numeric" placeholder="12" /></label>
					</div>
					<label class="row" style="gap: 8px"><input type="checkbox" bind:checked={f.is_active} /> {t('Active')}</label>
					<div class="row-end"><button class="wz-btn wz-btn--ghost" type="button" onclick={() => (addOpen = false)}>{t('Cancel')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save Monitor')}</button></div>
				</form>
			</section>
		{/if}
		<div class="between"><p class="wz-card__title">{t('Monitors')} <span class="cap">{d.monitors.length}</span></p>{#if !addOpen}<button type="button" class="wz-btn wz-btn--primary wz-btn--sm" onclick={() => (addOpen = true)}><Icon name="plus" class="wz-icon" />{t('Add Monitor')}</button>{/if}</div>
		{#if !d.monitors.length}<section class="wz-card"><WzEmpty icon="activity" title={t('No monitors yet')} text={t('Add one (for example Core Switch DC-1) and link its Uptime Kuma ID.')} /></section>{/if}
		<div class="g g3">
			{#each d.monitors as m (m.id)}
				<MonitorCard {m} href="/app/backend/monitors/{m.id}" />
			{/each}
		</div>
	{/if}
</div>
