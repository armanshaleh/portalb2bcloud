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
			<div class="wz-stat"><p class="wz-stat__k">CAPEX</p><p class="wz-stat__v"><Rp v={d.totals.capex} /></p><p class="wz-stat__h">{t('Own equipment')}</p></div>
			<div class="wz-stat"><p class="wz-stat__k">OPEX</p><p class="wz-stat__v"><Rp v={d.totals.opex} /></p><p class="wz-stat__h">{t('Commitment')} <Rp v={d.commitment} /> / {t('month')}</p></div>
			<div class="wz-stat"><p class="wz-stat__k">HPP</p><p class="wz-stat__v"><Rp v={d.totals.hpp} /></p><p class="wz-stat__h">{t('Goods resold')}</p></div>
			<div class="wz-stat"><p class="wz-stat__k">{t('Total')} {d.year}</p><p class="wz-stat__v"><Rp v={d.totals.total} /></p><p class="wz-stat__h">{t('12-month projection')} <Rp v={d.commitment * 12} /></p></div>
		</div>
		<div class="g g2 cr-g">
			<div class="wz-card">
				<h2 class="wz-card__title">{t('Per Month')}</h2>
				<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
					<thead><tr><th>{t('Month')}</th><th class="num">CAPEX</th><th class="num">OPEX</th><th class="num">HPP</th><th class="num">{t('Total')}</th></tr></thead>
					<tbody>{#each d.month_rows as m (m.month)}<tr><td data-label={t('Month')}>{t(MONTHS[m.month - 1])} {d.year}</td><td data-label="CAPEX" class="num">{idr(m.capex)}</td><td data-label="OPEX" class="num">{idr(m.opex)}</td><td data-label="HPP" class="num">{idr(m.hpp)}</td><td data-label={t('Total')} class="num"><b>{idr(m.total)}</b></td></tr>{/each}</tbody>
				</table></div>
			</div>
			<div class="wz-card">
				<h2 class="wz-card__title">{t('Project Margin (HPP)')}</h2>
				{#each d.project_rows as r (r.id)}
					<div class="mp">
						<div style="min-width: 0"><p class="code" style="margin: 0; overflow-wrap: anywhere"><a href="/app/backend/billing/{r.id}">{r.number}</a></p><p class="cap" style="margin: 2px 0 0">{r.customer}</p></div>
						<div class="mp-g">
							<div><span>{t('Revenue')}</span><b>{idr(r.revenue)}</b></div>
							<div><span>HPP</span><b>{idr(r.hpp)}</b></div>
							<div><span>{t('Margin')}</span><b>{idr(r.margin)} <span class="wz-badge {r.margin >= 0 ? 'wz-badge--success' : 'wz-badge--danger'}">{r.pct}%</span></b></div>
						</div>
					</div>
				{:else}<p class="cap">{t('Link a purchase order to a customer quotation to see its margin.')}</p>{/each}
			</div>
		</div>
		<!-- Rincian tambahan: hanya tampil kalau ada datanya. -->
		<div class="g g2">
			{#each [['Per Vendor', d.vendor_rows], ['Per Service Line', d.line_rows]] as [title, rows] (title)}
				{#if (rows as R[]).length}
					<div class="wz-card">
						<h2 class="wz-card__title">{t(title as string)}</h2>
						<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
							<thead><tr><th></th><th class="num">CAPEX</th><th class="num">OPEX</th><th class="num">HPP</th></tr></thead>
							<tbody>{#each rows as R[] as r (r.name)}<tr><td>{LINE[r.name] ?? r.name}</td><td data-label="CAPEX" class="num">{idr(r.capex)}</td><td data-label="OPEX" class="num">{idr(r.opex)}</td><td data-label="HPP" class="num">{idr(r.hpp)}</td></tr>{/each}</tbody>
						</table></div>
					</div>
				{/if}
			{/each}
			{#if d.service_rows.length}
				<div class="wz-card">
					<h2 class="wz-card__title">{t('Service Margin (Monthly)')}</h2>
					<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
						<thead><tr><th>{t('Service')}</th><th class="num">MRC</th><th class="num">OPEX</th><th class="num">{t('Margin')}</th></tr></thead>
						<tbody>{#each d.service_rows as r (r.id)}<tr><td><a href="/app/backend/services/{r.id}">{r.code}</a><div class="cap">{r.name}</div></td><td data-label="MRC" class="num">{idr(r.mrc)}</td><td data-label="OPEX" class="num">{idr(r.opex)}</td><td data-label={t('Margin')} class="num"><b>{idr(r.margin)}</b></td></tr>{/each}</tbody>
					</table></div>
				</div>
			{/if}
		</div>
	{/if}
</div>
