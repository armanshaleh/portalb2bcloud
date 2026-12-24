<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Ringkasan staf (board kanvas dash)
	 * wz-stats 4 angka (Pelanggan Aktif, Pendapatan Diterima, Tiket Terbuka, Jaringan) → g.gmain.eqrow: Ditagihkan vs Dibayar
	 *   (6 bulan) | Tiket per Kategori → g.gmain.eqrow: Pelanggan (tab Antrean Verifikasi / Semua Pelanggan + cari) | Perlu
	 *   Tindakan (notifikasi belum dibaca, lencana jenis). Investor hanya melihat baris angka & grafik. Tablet/HP satu kolom.
	 */
	import { page } from '$app/state';
	import { keepTab, tabFrom } from '$lib/tabs';
	import '$lib/pages/dash.css';
	import { onMount } from 'svelte';
	import Hello from '$lib/wz/Hello.svelte';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, datetime } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Month = { label: string; invoiced: number; paid: number; invoiced_pct: number; paid_pct: number };
	type Ov = { verified: number; pending: number; outstanding: number; paid_total: number; invoice_count: number; open_tickets: number; ticket_total: number; monitors_up: number; monitors_total: number; months: Month[]; ticket_categories: [string, number][] };
	type Cust = { id: string; customer_code: string; customer_type: string; status: string; name: string; verified_email: string; created_at: string };
	type Todo = { id: string; title: string; body: string | null; link: string | null; created_at: string };
	type Data = { ov: Ov; pending: Cust[]; filtered: Cust[]; todo: Todo[]; n_pending: number; n_verified: number; n_suspended: number };
	const pd = new PageData<Data>(() => '/backend/dashboard');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const ov = $derived(d?.ov);
	const investor = $derived(!!session.me?.caps?.investor);
	$effect(() => setHead(t('Overview'), 'PT Arta Teletama Teknologi'));
	const CAT: Record<string, string> = { GENERAL: 'General', TECHNICAL: 'Technical support', VISIT_DC: 'Visit Data Center', GOODS_IN: 'Goods In', GOODS_OUT: 'Goods Out', REACTIVATION: 'Re-activation', BILLING: 'Billing' };
	const maxCat = $derived(Math.max(1, ...(ov?.ticket_categories ?? []).map((x) => x[1])));
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { queue: 'verification-queue', users: 'all-customers' };
	let tab = $state(tabFrom(page.url, ['queue', 'users'], 'queue', NAMES_URL));
	let q = $state('');
	const list = $derived(
		(tab === 'queue' ? (d?.pending ?? []) : (d?.filtered ?? [])).filter((c) => !q || `${c.customer_code} ${c.name} ${c.verified_email}`.toLowerCase().includes(q.toLowerCase())).slice(0, 25)
	);
	const ST: Record<string, [string, string]> = { VERIFIED: ['success', 'Verified'], SUSPENDED: ['danger', 'Suspended'], REJECTED: ['danger', 'Rejected'], PENDING_VERIFICATION: ['warning', 'Pending Verification'] };
	function kind(l: string | null): string {
		const x = l ?? '';
		return x.includes('/billing') ? 'Billing' : x.includes('/docs') ? 'Document' : x.includes('/tickets') ? 'Ticket' : x.includes('/spk') ? 'Work Order' : x.includes('/orders') ? 'Orders' : 'Info';
	}
</script>

<div class="pg-dash" style="display: contents">
	<Hello />
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="wz-stats">{#each [0, 1, 2, 3] as i (i)}<div class="wz-stat wz-skel" style="height: 104px"></div>{/each}</div>
	{:else if d && ov}
		<div class="wz-stats">
			<div class="wz-stat"><p class="wz-stat__k">{t('Active Customers')}</p><p class="wz-stat__v">{ov.verified}</p><p class="wz-stat__h">{ov.pending} {t('awaiting verification')}</p></div>
			<div class="wz-stat"><p class="wz-stat__k">{t('Revenue Received')}</p><p class="wz-stat__v"><Rp v={ov.paid_total} /></p><p class="wz-stat__h">{t('Unpaid')} <span class="rp">{idr(ov.outstanding)}</span></p></div>
			<div class="wz-stat"><p class="wz-stat__k">{t('Open Tickets')}</p><p class="wz-stat__v">{ov.open_tickets}</p><p class="wz-stat__h">{ov.ticket_total} {t('tickets in total')}</p></div>
			<div class="wz-stat"><p class="wz-stat__k">{t('Network Status')}</p><p class="wz-stat__v">{ov.monitors_total ? `${ov.monitors_up}/${ov.monitors_total} ${t('up')}` : '—'}</p><p class="wz-stat__h">{ov.monitors_total ? `${Math.round((ov.monitors_up / ov.monitors_total) * 100)}% ${t('healthy')}` : t('No monitors yet')}</p></div>
		</div>
		<div class="g">
			<section class="wz-card db-chart">
				<CardHead title={t('Invoiced vs Paid')} sub={t('Last 6 months · IDR')}>
					<div class="wz-legend"><span><i style="background: color-mix(in srgb, var(--primary) 35%, transparent)"></i>{t('Invoiced')}</span><span><i style="background: var(--primary)"></i>{t('Paid')}</span></div>
				</CardHead>
				<div class="wz-bars">
					{#each ov.months as m (m.label)}
						<div class="wz-bars__col" title="{t(m.label)} · {t('Invoiced')} {idr(m.invoiced)} · {t('Paid')} {idr(m.paid)}">
							<div class="wz-bars__pair"><i style="height: {m.invoiced_pct}%"></i><i style="height: {m.paid_pct}%"></i></div>
							<span class="wz-bars__label">{t(m.label)}</span>
						</div>
					{/each}
				</div>
			</section>
			<section class="wz-card">
				<CardHead title={t('Tickets by Category')} />
				{#if ov.ticket_categories.length}
					<ul class="db-cats">
						{#each ov.ticket_categories as [cat, n] (cat)}
							<li style="display: grid; grid-template-columns: minmax(0, 8rem) minmax(0, 1fr) auto; align-items: center; gap: 12px; font-size: 12.5px">
								<span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink-2)">{t(CAT[cat] ?? cat)}</span>
								<span style="height: 8px; border-radius: 999px; background: var(--hover); overflow: hidden"><span style="display: block; height: 100%; width: {(n / maxCat) * 100}%; border-radius: 999px; background: var(--primary)"></span></span>
								<b>{n}</b>
							</li>
						{/each}
					</ul>
				{:else}
					<p class="cap" style="margin: 0">{t('No tickets yet.')}</p>
				{/if}
			</section>
		</div>
		{#if !investor}
			<div class="g gmain eqrow">
				<section class="wz-card">
					<CardHead title={t('Customers')} sub="{d.n_verified} {t('verified')} · {d.n_suspended} {t('suspended')}" />
					<Tabs fit={290} bind:value={tab} onchange={(k) => keepTab(k, NAMES_URL)} items={[{ key: 'queue', label: t('Verification Queue'), count: d.n_pending }, { key: 'users', label: t('All Customers'), count: d.n_verified + d.n_suspended }]} />
					{#if tab === 'users'}<input class="wz-input" type="search" bind:value={q} placeholder={t('Search code, name or email…')} aria-label={t('Search')} />{/if}
					{#if list.length}
						<ul class="wz-list">
							{#each list as c (c.id)}
								{@const s = ST[c.status] ?? ['neutral', c.status]}
								<li><a class="wz-lrow" href="/app/backend/customers/{c.id}"><div style="min-width: 0"><p class="wz-lrow__title">{c.name}</p><p class="wz-lrow__meta"><span class="code">{c.customer_code}</span> · {t(c.customer_type === 'ENT' ? 'enterprise' : 'personal')} · {c.verified_email} · {date(c.created_at)}</p></div><div class="wz-lrow__end"><Badge tone={s[0]} text={t(s[1])} /></div></a></li>
							{/each}
						</ul>
					{:else if tab === 'queue'}
						<WzEmpty icon="users" title={t('No queue')} text={t('No registrations waiting for verification.')} />
					{:else}
						<WzEmpty icon="users" title={t('No customers found.')} />
					{/if}
				</section>
				<section class="wz-card">
					<CardHead title={t('Needs Action')} sub={t('Today')} />
					{#if d.todo.length}
						<ul class="wz-list">
							{#each d.todo as n (n.id)}
								<li><a class="wz-lrow" href="/notifications/{n.id}" data-sveltekit-reload><div style="min-width: 0"><p class="wz-lrow__title">{n.title}</p><p class="wz-lrow__meta">{#if n.body}{n.body}{' · '}{/if}{datetime(n.created_at)}</p></div><div class="wz-lrow__end"><Badge tone="info" text={t(kind(n.link))} /></div></a></li>
							{/each}
						</ul>
					{:else}
						<WzEmpty icon="circle-check" title={t('All caught up')} text={t('Nothing needs your action right now.')} />
					{/if}
				</section>
			</div>
		{/if}
	{:else}
		<LoadError retry={() => pd.load()} />
	{/if}
</div>
