<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Laporan Biaya (board kanvas cost-report)
	 * Baris atas: tab Pendapatan / Biaya + pilih Tahun → wz-stats (CAPEX, OPEX, HPP, Total) → kartu komitmen OPEX bulanan →
	 *   tabel Per Bulan → g.g2 Per Vendor | Per Lini Layanan → g.g2 Margin Proyek (HPP) | Margin Layanan (Bulanan) → catatan.
	 *   Tabel bertumpuk di HP.
	 */
	import '$lib/pages/cost-report.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type M = { month: number; capex: number; opex: number; hpp: number; total: number };
	type R = { name: string; capex: number; opex: number; hpp: number };
	type P = { id: string; number: string; customer: string; revenue: number; hpp: number; margin: number; pct: number };
	type S = { id: string; code: string; name: string; mrc: number; opex: number; margin: number };
	type Data = { years: number[]; year: number; month_rows: M[]; vendor_rows: R[]; line_rows: R[]; project_rows: P[]; service_rows: S[]; totals: { capex: number; opex: number; hpp: number; total: number }; commitment: number };
	let year = $state(page.url.searchParams.get('year') ?? '');
	const pd = new PageData<Data>(() => `/backend/reports/costs${year ? `?year=${year}` : ''}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
	const LINE: Record<string, string> = { CLOUD: 'Wise Cloud', NETWORK: 'Wise Network', MANAGED: 'Wise Managed' };
	let tab = $state('costs');
	function pickYear(e: Event) { year = (e.currentTarget as HTMLSelectElement).value; goto(`?year=${year}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(true); }
</script>

<div class="pg-cost-report" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="wz-stats">{#each [0, 1, 2, 3] as i (i)}<div class="wz-stat wz-skel" style="height: 104px"></div>{/each}</div>
	{:else if d}
		<div class="between"><Tabs fit={200} bind:value={tab} onchange={(k) => { if (k === 'revenue') goto(`${base}/backend/reports`); }} items={[{ key: 'revenue', label: t('Revenue') }, { key: 'costs', label: t('Costs') }]} />
			<div class="group year-pick"><label for="yr">{t('Year')}</label><select class="wz-input" id="yr" style="width: auto" value={String(d.year)} onchange={pickYear}>{#each d.years as y (y)}<option value={String(y)}>{y}</option>{/each}</select></div>
		</div>
		<div class="wz-stats">
			<div class="wz-stat"><p class="wz-stat__k">CAPEX</p><p class="wz-stat__v"><Rp v={d.totals.capex} /></p></div>
			<div class="wz-stat"><p class="wz-stat__k">OPEX</p><p class="wz-stat__v"><Rp v={d.totals.opex} /></p></div>
			<div class="wz-stat"><p class="wz-stat__k">HPP</p><p class="wz-stat__v"><Rp v={d.totals.hpp} /></p></div>
			<div class="wz-stat"><p class="wz-stat__k">{t('Total')} {d.year}</p><p class="wz-stat__v"><Rp v={d.totals.total} /></p></div>
		</div>
		<div class="wz-card commit-card">
			<div><div class="k">{t('Monthly OPEX Commitment')}</div><div class="v">{idr(d.commitment)}</div></div>
			<div class="cap">{t('12-month projection')}: <b>{idr(d.commitment * 12)}</b></div>
		</div>
		<div class="wz-card">
			<h2 class="wz-card__title">{t('Per Month')}</h2>
			<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
				<thead><tr><th>{t('Month')}</th><th class="num">CAPEX</th><th class="num">OPEX</th><th class="num">HPP</th><th class="num">{t('Total')}</th></tr></thead>
				<tbody>{#each d.month_rows as m (m.month)}<tr><td data-label={t('Month')}>{t(MONTHS[m.month - 1])} {d.year}</td><td data-label="CAPEX" class="num">{idr(m.capex)}</td><td data-label="OPEX" class="num">{idr(m.opex)}</td><td data-label="HPP" class="num">{idr(m.hpp)}</td><td data-label={t('Total')} class="num"><b>{idr(m.total)}</b></td></tr>{/each}</tbody>
			</table></div>
		</div>
		<div class="g g2">
			{#each [['Per Vendor', d.vendor_rows], ['Per Service Line', d.line_rows]] as [title, rows] (title)}
				<div class="wz-card">
					<h2 class="wz-card__title">{t(title as string)}</h2>
					{#if (rows as R[]).length}
						<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
							<thead><tr><th></th><th class="num">CAPEX</th><th class="num">OPEX</th><th class="num">HPP</th></tr></thead>
							<tbody>{#each rows as R[] as r (r.name)}<tr><td>{LINE[r.name] ?? r.name}</td><td data-label="CAPEX" class="num">{idr(r.capex)}</td><td data-label="OPEX" class="num">{idr(r.opex)}</td><td data-label="HPP" class="num">{idr(r.hpp)}</td></tr>{/each}</tbody>
						</table></div>
					{:else}<p class="cap">{t('No approved purchase orders in this year.')}</p>{/if}
				</div>
			{/each}
		</div>
		<div class="g g2">
			<div class="wz-card">
				<h2 class="wz-card__title">{t('Project Margin (HPP)')}</h2>
				{#if d.project_rows.length}
					<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
						<thead><tr><th>{t('Quotation')}</th><th class="num">{t('Revenue')}</th><th class="num">HPP</th><th class="num">{t('Margin')}</th></tr></thead>
						<tbody>{#each d.project_rows as r (r.id)}<tr><td><a class="code" href="/backend/billing/{r.id}" data-sveltekit-reload>{r.number}</a><div class="cap">{r.customer}</div></td><td data-label={t('Revenue')} class="num">{idr(r.revenue)}</td><td data-label="HPP" class="num">{idr(r.hpp)}</td><td data-label={t('Margin')} class="num"><b>{idr(r.margin)}</b> <span class="cap">({r.pct}%)</span></td></tr>{/each}</tbody>
					</table></div>
				{:else}<p class="cap">{t('Link a purchase order to a customer quotation to see its margin.')}</p>{/if}
			</div>
			<div class="wz-card">
				<h2 class="wz-card__title">{t('Service Margin (Monthly)')}</h2>
				{#if d.service_rows.length}
					<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
						<thead><tr><th>{t('Service')}</th><th class="num">MRC</th><th class="num">OPEX</th><th class="num">{t('Margin')}</th></tr></thead>
						<tbody>{#each d.service_rows as r (r.id)}<tr><td><a href="/backend/services/{r.id}" data-sveltekit-reload>{r.code}</a><div class="cap">{r.name}</div></td><td data-label="MRC" class="num">{idr(r.mrc)}</td><td data-label="OPEX" class="num">{idr(r.opex)}</td><td data-label={t('Margin')} class="num"><b>{idr(r.margin)}</b></td></tr>{/each}</tbody>
					</table></div>
				{:else}<p class="cap">{t('Link a monthly purchase order to a customer service to see its margin.')}</p>{/if}
			</div>
		</div>
		<p class="cap">{t('Amounts before VAT, from approved purchase orders by order date. A fixed-asset register (serial number, location, depreciation) comes later.')}</p>
	{/if}
</div>
