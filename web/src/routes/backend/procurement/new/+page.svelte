<script lang="ts">
	/*
	 * KONTRAK LAYOUT — PO Baru (board kanvas po-new)
	 * Header: kembali ke Pengadaan. Banner info batas persetujuan → kartu bersekat: 1 Pesanan (g3), 2 Item (baris), 3 Catatan
	 *   → Simpan Draf / Ajukan Persetujuan.
	 */
	import '$lib/pages/po-new.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { follow } from '$lib/staff';
	import { poBody, PO_KEYS, type PoLine } from '$lib/po';
	import Icon from '$lib/components/Icon.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import PoFields from '$lib/wz/PoFields.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Data = { vendors: { id: string; vendor_code: string; name: string; vendor_type: string }[]; quotes: { id: string; label: string }[]; services: { id: string; label: string }[] };
	const pd = new PageData<Data>(() => '/backend/procurement/new');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => setHead(t('New Purchase Order'), t('Starts as a draft'), { back: `${base}/backend/procurement` }));
	let f = $state<Record<string, string>>(Object.fromEntries(PO_KEYS.map((k) => [k, k === 'with_vat' ? '1' : ''])));
	let lines = $state<PoLine[]>([{ class: 'OPEX', kind: 'GOODS', desc: '', qty: '1', unit: 'pcs', price: '', monthly: '0' }]);
	let busy = $state(false);
	let formEl: HTMLFormElement | undefined = $state();
	async function save(submit: boolean) {
		if (!formEl?.reportValidity()) return;
		busy = true;
		const res = await postForm('/backend/procurement', poBody(f, lines, submit));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok && res.redirect) follow(res.redirect);
	}
</script>

<div class="pg-po-new" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 520px"></section>
	{:else if d}
		<WzBanner tone="info" icon="info-circle">{t('Approval: up to Rp 1.000.000 by C Level, above by the Administrator.')}</WzBanner>
		<form class="wz-card sectioned" bind:this={formEl} onsubmit={(e) => { e.preventDefault(); save(true); }}>
			<PoFields vendors={d.vendors} quotes={d.quotes} services={d.services} bind:f bind:lines />
			<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => save(false)}>{t('Save Draft')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button></div>
		</form>
	{/if}
</div>
