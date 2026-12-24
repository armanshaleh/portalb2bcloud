<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Laporan Pendapatan (board kanvas reports)
	 * rp-top: tab Pendapatan / Biaya (select bila sempit) + Ekspor Excel → rp-dates (dari – sampai, Terapkan) → wz-stats 4 angka
	 *   (Ditagihkan, Dibayar, Belum Dibayar, PPN Terkumpul) → kartu Dokumen: tabel (Nomor, Pelanggan, Status, Total, Dibuat);
	 *   HP tabel bertumpuk.
	 */
	import '$lib/pages/reports.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { docStatus } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type D = { id: string; doc_number: string | null; customer_code: string | null; customer_name: string; status: string; total: number; created_at: string };
	type Data = { docs: D[]; totals: { invoiced: number; paid: number; outstanding: number; vat: number }; from: string; to: string };
	let from = $state(page.url.searchParams.get('from') ?? '');
	let to = $state(page.url.searchParams.get('to') ?? '');
	const pd = new PageData<Data>(() => `/backend/reports${from && to ? `?from=${from}&to=${to}` : ''}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	let init = false;
	$effect(() => { if (d && !init) { init = true; from = d.from; to = d.to; } });
	let tab = $state('revenue');
	function apply(e: SubmitEvent) { e.preventDefault(); goto(`?from=${from}&to=${to}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(true); }
</script>

<div class="pg-reports" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<form class="stack" onsubmit={apply}>
			<div class="rp-top"><Tabs fit={200} bind:value={tab} onchange={(k) => { if (k === 'costs') goto('/app/backend/reports/costs'); }} items={[{ key: 'revenue', label: t('Revenue') }, { key: 'costs', label: t('Costs') }]} />
				<a class="wz-btn wz-btn--primary wz-btn--sm" href="/backend/reports/export.xlsx?from={from}&to={to}" style="color: var(--primary-ink)"><Icon name="download" class="wz-icon" />{t('Export Excel')}</a></div>
			<div class="rp-dates"><input data-empty={from ? undefined : ''} class="wz-input" type="date" bind:value={from} aria-label={t('From')} /><span class="dash">–</span><input data-empty={to ? undefined : ''} class="wz-input" type="date" bind:value={to} aria-label={t('To')} /><button class="wz-btn wz-btn--outline wz-btn--sm" type="submit">{t('Apply')}</button></div>
		</form>
		{#if pd.loading && !d}
			<div class="wz-stats">{#each [0, 1, 2, 3] as i (i)}<div class="wz-stat wz-skel" style="height: 104px"></div>{/each}</div>
		{:else if d}
			<div class="wz-stats">
				<div class="wz-stat"><p class="wz-stat__k">{t('Invoiced')}</p><p class="wz-stat__v"><Rp v={d.totals.invoiced} /></p><p class="wz-stat__h">{d.docs.length} {t('documents')}</p></div>
				<div class="wz-stat"><p class="wz-stat__k">{t('Paid')}</p><p class="wz-stat__v"><Rp v={d.totals.paid} /></p></div>
				<div class="wz-stat"><p class="wz-stat__k">{t('Unpaid')}</p><p class="wz-stat__v"><Rp v={d.totals.outstanding} /></p><p class="wz-stat__h">{t('Including overdue')}</p></div>
				<div class="wz-stat"><p class="wz-stat__k">{t('VAT Collected')}</p><p class="wz-stat__v"><Rp v={d.totals.vat} /></p><p class="wz-stat__h">{t('From paid invoices')}</p></div>
			</div>
			<section class="wz-card">
				<CardHead title={t('Documents')} />
				<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
					<thead><tr><th>{t('Number')}</th><th>{t('Customer')}</th><th>{t('Status')}</th><th class="num">{t('Total')}</th><th>{t('Created')}</th></tr></thead>
					<tbody>
						{#each d.docs as x, i (`${x.id}-${i}`)}
							{@const s = docStatus(x.status)}
							<tr><td data-label={t('Number')} class="code"><a href="/app/backend/billing/{x.id}">{x.doc_number}</a></td><td data-label={t('Customer')}>{x.customer_code ?? t('prospect')} · {x.customer_name}</td><td data-label={t('Status')}><Badge tone={s[0]} text={t(s[1])} /></td><td data-label={t('Total')} class="num"><span class="rp">{idr(x.total)}</span></td><td data-label={t('Created')}>{date(x.created_at)}</td></tr>
						{:else}
							<tr><td colspan="5"><WzEmpty icon="chart-bar" title={t('No documents in this period.')} /></td></tr>
						{/each}
					</tbody></table></div>
			</section>
		{/if}
	{/if}
</div>
