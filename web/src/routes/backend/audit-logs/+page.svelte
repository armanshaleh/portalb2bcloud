<script lang="ts">
	/*
	 * KONTRAK LAYOUT - Log Audit (board kanvas audit)
	 * Satu kartu "Log Aktivitas": lt-top tab Semua/Tagihan/Tiket/Pengguna + Ekspor CSV → baris filter (tanggal dari–sampai,
	 *   cari pelaku/target, Terapkan) → Per Halaman → tabel (Waktu, Pelaku, Aksi, Target, Detail JSON) dapat diurutkan;
	 *   HP: tabel bertumpuk → pager.
	 */
	import { slug, tabFrom } from '$lib/tabs';
	import '$lib/pages/audit.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { datetime, label } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import type { PagerData } from '$lib/pager';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import LtTop from '$lib/wz/LtTop.svelte';
	import Pager from '$lib/wz/Pager.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type L = { id: number; actor_email: string | null; action: string; entity_type: string; entity_id: string | null; details: Record<string, unknown> | null; created_at: string; reference: string | null; doc_type: string | null };
	type Data = { rows: L[]; actions: string[]; from: string; to: string; kind: string | null; counts: Record<string, number>; search: string; subtitle: string; pager: PagerData & { sort: string; dir: string } };
	const sp = page.url.searchParams;
	let kind = $state(tabFrom(page.url, ['ALL', 'BILLING', 'TICKET', 'USER'], sp.get('type') ?? 'ALL'));
	let from = $state(sp.get('from') ?? '');
	let to = $state(sp.get('to') ?? '');
	let q = $state(sp.get('q') ?? '');
	let sort = $state(sp.get('sort') ?? '');
	let dir = $state(sp.get('dir') ?? '');
	let per = $state(sp.get('per') ?? '');
	let pg = $state(Number(sp.get('page') ?? 1));
	const qs = () => new URLSearchParams(Object.entries({ type: kind, from, to, q, sort, dir, per, page: pg > 1 ? String(pg) : '' }).filter(([, v]) => v)).toString();
	const pd = new PageData<Data>(() => `/backend/audit-logs?${qs()}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	let init = false;
	$effect(() => { if (d) { setHead(t('Audit Logs'), d.subtitle); if (!init) { init = true; from = d.from; to = d.to; } } });
	function reload() { const u = new URLSearchParams(qs()); u.delete('type'); u.set('tab', slug(kind)); goto(`?${u}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(true); }
	function sortBy(key: string) { dir = d?.pager.sort === key && d.pager.dir === 'desc' ? 'asc' : 'desc'; sort = key; pg = 1; reload(); }
	const KINDS: Record<string, string> = { billing_document: 'Invoice', service_doc: 'Document', ticket: 'Ticket', purchase_order: 'Purchase Order', work_order: 'Work Order', customer: 'Customer', user: 'User', prospect: 'Prospect', product: 'Product', invitation: 'Invitation', service: 'Service', vendor: 'Vendor', announcement: 'Announcement', network_monitor: 'Monitor', product_category: 'Category', email: 'Email', settings: 'Settings', system: 'System' };
	const target = (l: L) => ({ kind: l.doc_type === 'QUO' ? 'Quotation' : (KINDS[l.entity_type] ?? label(l.entity_type)), id: l.reference ?? '' });
	const COLS: [string, string][] = [['Time', 'time'], ['Actor', 'actor'], ['Action', 'action'], ['Target', 'target']];
	// Beberapa baris boleh terbuka sekaligus; masing-masing hanya tertutup kalau diklik lagi.
	let open = $state<number[]>([]);
	const toggle = (id: number) => (open = open.includes(id) ? open.filter((x) => x !== id) : [...open, id]);
</script>

<div class="pg-audit" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<CardHead title={t('Activity Log')} sub="{d?.pager.total ?? 0} {t('records')}" />
			<div>
				<LtTop wide={false} bind:value={kind} onchange={() => { pg = 1; reload(); }} items={[{ key: 'ALL', label: t('All'), count: d?.counts.ALL }, { key: 'BILLING', label: t('Billing'), count: d?.counts.BILLING }, { key: 'TICKET', label: t('Tickets'), count: d?.counts.TICKET }, { key: 'USER', label: t('Users'), count: d?.counts.USER }]}>
					<a class="wz-btn wz-btn--outline wz-btn--sm" href="/backend/audit-logs/export.csv?{qs()}"><Icon name="download" class="wz-icon" />{t('Export CSV')}</a>
				</LtTop>
				<form class="au-row" onsubmit={(e) => { e.preventDefault(); pg = 1; reload(); }}>
					<div class="au-date"><input data-empty={from ? undefined : ''} class="wz-input" type="date" bind:value={from} aria-label={t('From')} /><span class="cap">–</span><input data-empty={to ? undefined : ''} class="wz-input" type="date" bind:value={to} aria-label={t('To')} /></div>
					<input class="wz-input au-q" type="search" bind:value={q} placeholder={t('Search actor or target')} aria-label={t('Search')} />
					<button class="wz-btn wz-btn--primary wz-btn--sm" type="submit">{t('Apply')}</button>
				</form>
				<div class="lt-bar"><span></span>{#if d}<Pager p={d.pager} perOnly onper={(n) => { per = String(n); pg = 1; reload(); }} />{/if}</div>
			</div>
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 320px; border-radius: 16px"></div>
			{:else if d}
				<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
					<thead><tr>{#each COLS as [lbl, key] (key)}<th aria-sort={d.pager.sort === key ? (d.pager.dir === 'desc' ? 'descending' : 'ascending') : undefined}><button type="button" class="wz-sort" style="background: none; border: 0; padding: 0; font: inherit; cursor: pointer" data-on={d.pager.sort === key ? '' : undefined} onclick={() => sortBy(key)}>{t(lbl)} <Icon name="chevron-down" class="wz-icon" /></button></th>{/each}<th><span>{t('Details')}</span></th></tr></thead>
					<tbody>
						{#each d.rows as l, i (l.id)}
							{@const tg = target(l)}
							<tr><td data-label={t('Time')}>{datetime(l.created_at)}</td>
								<td data-label={t('Actor')}>{l.actor_email ?? t('System')}</td>
								<td data-label={t('Action')}><span class="au-chip">{d.actions[i]}</span></td>
								<td data-label={t('Target')}><span>{t(tg.kind)}{#if tg.id}{', '}<b class="code">{tg.id}</b>{/if}</span></td>
								<td data-label={t('Details')}>{#if l.details}<button type="button" class="au-det" class:is-open={open.includes(l.id)} aria-expanded={open.includes(l.id)} onclick={() => toggle(l.id)}><Icon name={open.includes(l.id) ? 'chevron-down' : 'chevron-right'} class="wz-icon" />{t('Details')}</button>{:else}<span class="cap">-</span>{/if}</td></tr>
							{#if l.details && open.includes(l.id)}
								<tr class="au-exp"><td class="au-x0" colspan="3"></td><td class="au-x1" colspan="2"><div class="au-fit"><pre class="au-raw">{JSON.stringify(l.details, null, 2)}</pre></div></td></tr>
							{/if}
						{:else}
							<tr><td colspan="5"><WzEmpty icon="history" title={t('No activity in this period.')} /></td></tr>
						{/each}
					</tbody></table></div>
				<Pager p={d.pager} onpage={(n) => { pg = n; reload(); }} />
			{/if}
		</section>
	{/if}
</div>
