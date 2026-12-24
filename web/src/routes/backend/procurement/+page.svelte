<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pengadaan Vendor (board kanvas proc)
	 * Satu kartu "Pesanan Pembelian": lt-top tab Aktif/Menunggu Persetujuan/Perlu Dibayar/Lunas/Semua + PO Baru → lt-bar
	 *   Vendor, Laporan Biaya → daftar nomor PO, "vendor · layanan · tanggal · penawaran vendor", nominal + lencana.
	 */
	import { keepTab, tabFrom } from '$lib/tabs';
	import '$lib/pages/proc.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, label } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import LtTop from '$lib/wz/LtTop.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Po = { id: string; po_number: string | null; vendor_name: string; service_name: string | null; order_date: string; quotation_number: string | null; total: number; status: string };
	type Data = { pos: Po[]; counts: { open: number; pending: number; unpaid: number; paid: number; all: number } };
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { OPEN: 'active', BILLED: 'to-pay' };
	let status = $state(tabFrom(page.url, ['ALL', 'OPEN', 'PENDING_APPROVAL', 'BILLED', 'PAID'], 'OPEN', NAMES_URL));
	let kind = $state('');
	const pd = new PageData<Data>(() => `/backend/procurement?status=${status}&type=${kind}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const tone = (s: string) => (['APPROVED', 'PAID', 'SENT', 'BILLED'].includes(s) ? 'success' : s === 'PENDING_APPROVAL' ? 'warning' : ['REJECTED', 'CANCELLED'].includes(s) ? 'danger' : 'neutral');
	function sw() { keepTab(status, NAMES_URL); pd.load(); }
</script>

<div class="pg-proc" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<LtTop bind:value={status} onchange={sw} items={[{ key: 'ALL', label: t('All'), count: d?.counts.all }, { key: 'OPEN', label: t('Active'), count: d?.counts.open }, { key: 'PENDING_APPROVAL', label: t('Pending Approval'), count: d?.counts.pending }, { key: 'BILLED', label: t('To Pay'), count: d?.counts.unpaid }, { key: 'PAID', label: t('Paid'), count: d?.counts.paid }]}>
				<a class="wz-btn wz-btn--primary wz-btn--sm" href="/app/backend/procurement/new" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('New PO')}</a>
			</LtTop>
			<div class="lt-bar lt-bar--text" style="flex-wrap: wrap; gap: 8px"><div class="row">
				<Tabs value={kind} onchange={(k) => { kind = k; pd.load(); }} items={[{ key: '', label: t('All') }, { key: 'GOODS', label: t('Goods') }, { key: 'SERVICE', label: t('Services') }]} />
			</div><div class="row">
				<a class="wz-btn wz-btn--outline wz-btn--sm" href="/app/backend/procurement/vendors" aria-label={t('Vendors')}><Icon name="building" class="wz-icon" /><span class="lbl">{t('Vendors')}</span></a>
				<a class="wz-btn wz-btn--outline wz-btn--sm" href="/app/backend/reports/costs" aria-label={t('Cost Report')}><Icon name="chart-bar" class="wz-icon" /><span class="lbl">{t('Cost Report')}</span></a>
			</div></div>
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 240px; border-radius: 16px"></div>
			{:else if d && d.pos.length}
				<ul class="wz-list">
					{#each d.pos as p (p.id)}
						<li><a class="wz-lrow" href="/app/backend/procurement/{p.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{p.po_number ?? t('Draft')}</p><p class="wz-lrow__meta">{p.vendor_name}{#if p.service_name}{' · '}{p.service_name}{/if} · {date(p.order_date)}{#if p.quotation_number}{' · '}{p.quotation_number}{/if}</p></div>
							<div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(p.total)}</span></span><Badge tone={tone(p.status)} text={t(label(p.status))} /></div></a></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="truck-delivery" title={t('No purchase orders here')} />
			{/if}
		</section>
	{/if}
</div>
