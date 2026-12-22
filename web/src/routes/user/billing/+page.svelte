<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tagihan & Faktur pelanggan (board kanvas c-billing / c-billing-empty)
	 * Kartu ringkasan: "Belum Dibayar" + nominal besar merah (kiri), jumlah faktur & jatuh tempo berikutnya (kanan; HP turun ke bawah).
	 * Kartu "Faktur & Penawaran": tab Belum Dibayar · Dibayar · Penawaran · Semua (dropdown bila kartu < 450px) → daftar
	 *   baris: nomor (code) + "Jenis · terbit · jatuh tempo", nominal + lencana kanan. Kosong: wz-empty + Lihat Layanan Saya.
	 * Teks panjang: nomor & meta truncate; nominal nowrap; baris menumpuk di kartu sempit (container query).
	 */
	import '$lib/pages/c-billing.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { billBadge, todayWib } from '$lib/billing';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { id: string; doc_type: string; doc_number: string; issue_date: string; due_date: string | null; total: number; status: string; accepted_at: string | null };
	type Data = { docs: Doc[]; outstanding: number; unpaid_count: number; next_due: string | null; paid_count: number; quote_count: number };
	let tab = $state(['paid', 'quotes', 'all'].includes(page.url.searchParams.get('tab') ?? '') ? (page.url.searchParams.get('tab') as string) : 'unpaid');
	const pd = new PageData<Data>(() => `/user/billing?tab=${tab}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const today = todayWib();
	function onTab(k: string) {
		goto(`${base}/user/billing${k === 'unpaid' ? '' : '?tab=' + k}`, { replaceState: true, noScroll: true, keepFocus: true });
		pd.load(true);
	}
	const items = $derived([
		{ key: 'unpaid', label: t('Unpaid'), count: d?.unpaid_count ?? 0 },
		{ key: 'paid', label: t('Paid'), count: d?.paid_count ?? 0 },
		{ key: 'quotes', label: t('Quotations'), count: d?.quote_count ?? 0 },
		{ key: 'all', label: t('All') }
	]);
	const kind = (x: Doc) => (x.doc_type === 'QUO' ? t('Quotation') : t('Invoice'));
	const meta = (x: Doc) => [kind(x), `${t('issued')} ${date(x.issue_date)}`, x.due_date ? (x.doc_type === 'QUO' ? `${t('valid until')} ${date(x.due_date)}` : `${t('due')} ${date(x.due_date)}`) : ''].filter(Boolean).join(' · ');
	const empty = $derived(!!d && !d.unpaid_count && !d.paid_count && !d.quote_count);
</script>

<div class="pg-c-billing" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 110px"></section><section class="wz-card wz-skel" style="height: 280px"></section>
	{:else if d}
		<section class="wz-card">
			<div class="between" style="align-items: flex-end">
				<div><p class="muted" style="font-weight: 500">{t('Outstanding')}</p><p style="font-size: 30px; line-height: 36px; font-weight: 700; color: {d.outstanding ? 'var(--danger)' : 'var(--ink)'}"><Rp v={d.outstanding} /></p></div>
				<div class="row" style="gap: 20px; font-size: 13px; color: var(--ink-2)">
					<span><b style="color: var(--ink)">{d.unpaid_count}</b> {t('unpaid invoices')}</span>
					{#if d.next_due}<span>{t('Next due')} <b style="color: var(--ink)">{date(d.next_due)}</b></span>{/if}
				</div>
			</div>
		</section>
		<section class="wz-card">
			<CardHead title={t('Invoices & Quotations')} sub="{d.unpaid_count} {t('unpaid')}" />
			<Tabs bind:value={tab} fit={450} {items} onchange={onTab} />
			{#if empty}
				<WzEmpty icon="file-invoice" title={t('No invoices yet')} text={t('Your first invoice is issued once your service is active. We also send it by email.')}>
					<a class="wz-btn wz-btn--outline" href="{base}/user/services"><Icon name="server-2" class="wz-icon" />{t('View My Services')}</a>
				</WzEmpty>
			{:else}
				<ul class="wz-list">
					{#each d.docs as x (x.id)}
						{@const [tone, txt] = billBadge(x, today)}
						<li><a class="wz-lrow" href="{base}/user/billing/{x.id}">
							<div style="min-width: 0"><p class="wz-lrow__title code">{x.doc_number}</p><p class="wz-lrow__meta">{meta(x)}</p></div>
							<div class="wz-lrow__end"><Rp v={x.total} amount /><Badge {tone} text={txt} /></div>
						</a></li>
					{:else}
						<li><p class="cap" style="margin: 0">{tab === 'unpaid' ? t('No unpaid invoices. Thank you!') : t('Nothing here yet.')}</p></li>
					{/each}
				</ul>
			{/if}
		</section>
	{/if}
</div>
