<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tagihan staf (board kanvas billing)
	 * Satu kartu "Dokumen Tagihan": lt-top tab Semua/Menunggu Persetujuan/Perlu Revisi/Bukti untuk Dicek + Dokumen Baru →
	 *   lt-bar (Jalankan Tagihan Berulang, Ekspor CSV Coretax — finance; cari) + Per Halaman → daftar nomor, "jenis · lini ·
	 *   berulang · pelanggan · tanggal · bukti", catatan revisi merah, nominal + lencana → pager.
	 */
	import { nameOf, tabFrom } from '$lib/tabs';
	import '$lib/pages/billing.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	import { docStatus } from '$lib/staff';
	import type { PagerData } from '$lib/pager';
	import Icon from '$lib/components/Icon.svelte';
	import LtTop from '$lib/wz/LtTop.svelte';
	import Pager from '$lib/wz/Pager.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { id: string; doc_number: string | null; doc_type: string; service_line: string | null; is_recurring: boolean; customer_name: string; customer_code: string | null; issue_date: string; status: string; revision_note: string | null; total: number };
	type Data = { shown: Doc[]; labels: string[]; proofs: number[]; pending_count: number; all_count: number; proofs_count: number; rejected_count: number; pager: PagerData; total_shown: number };
	const sp = page.url.searchParams;
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { pending: 'pending-approval', rejected: 'needs-revision', proofs: 'proofs-to-verify' };
	let tab = $state(tabFrom(page.url, ['all', 'pending', 'rejected', 'proofs'], 'all', NAMES_URL));
	let q = $state(sp.get('q') ?? '');
	let pg = $state(Number(sp.get('page') ?? 1));
	let per = $state(Number(sp.get('per') ?? 0));
	const qs = () => `tab=${tab}${q ? `&q=${encodeURIComponent(q)}` : ''}${per ? `&per=${per}` : ''}${pg > 1 ? `&page=${pg}` : ''}`;
	const pd = new PageData<Data>(() => `/backend/billing?${qs()}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const caps = $derived(session.me?.caps ?? {});
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	function reload() { const u = new URLSearchParams(qs()); u.set('tab', nameOf(tab, NAMES_URL)); goto(`?${u}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(true); }
	let timer: ReturnType<typeof setTimeout>;
	let recOpen = $state(false);
	let busy = $state(false);
	async function recurring() {
		busy = true;
		const res = await postForm('/backend/billing/recurring', {});
		busy = false;
		recOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
</script>

<div class="pg-billing" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<LtTop bind:value={tab} onchange={() => { pg = 1; reload(); }} items={[{ key: 'all', label: t('All'), count: d?.all_count }, { key: 'pending', label: t('Pending Approval'), count: d?.pending_count }, { key: 'rejected', label: t('Needs Revision'), count: d?.rejected_count }, { key: 'proofs', label: t('Proofs to Verify'), count: d?.proofs_count }]}>
				<a class="wz-btn wz-btn--primary wz-btn--sm" href="/app/backend/billing/new" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('New Document')}</a>
			</LtTop>
			<div class="lt-bar">
				<div class="row">
					{#if caps.finance}
						<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" aria-label={t('Run Recurring Billing')} onclick={() => (recOpen = true)}><Icon name="refresh" class="wz-icon" /><span class="lbl">{t('Run Recurring Billing')}</span></button>
						<a class="wz-btn wz-btn--outline wz-btn--sm" href="/backend/billing/export/coretax.csv" aria-label={t('Export Coretax CSV')}><Icon name="download" class="wz-icon" /><span class="lbl">{t('Export Coretax CSV')}</span></a>
					{/if}
					<input class="wz-input" type="search" bind:value={q} oninput={() => { clearTimeout(timer); timer = setTimeout(() => { pg = 1; reload(); }, 300); }} placeholder={t('Number, customer…')} aria-label={t('Search')} />
				</div>
				{#if d}<Pager p={d.pager} perOnly onper={(n) => { per = n; pg = 1; reload(); }} />{/if}
			</div>
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 320px; border-radius: 16px"></div>
			{:else if d && d.shown.length}
				<ul class="wz-list">
					{#each d.shown as x, i (x.id)}
						{@const s = docStatus(x.status)}
						<li><a class="wz-lrow" href="/app/backend/billing/{x.id}"><div style="min-width: 0">
							<p class="wz-lrow__title code">{x.doc_number ?? t('Draft')}</p>
							<p class="wz-lrow__meta">{x.doc_type === 'QUO' ? t('Quote') : x.doc_type === 'INV' ? t('Bill') : t(d.labels[i] ?? x.doc_type)}{#if x.service_line}{' · '}{LINE[x.service_line]}{/if}{#if x.is_recurring}{' · '}{t('recurring')}{/if} · {x.customer_name} ({x.customer_code ?? t('prospect')}) · {date(x.issue_date)}{#if d.proofs[i]}{' · '}{d.proofs[i]} {t('proofs to verify')}{/if}</p>
							{#if x.status === 'REJECTED' && x.revision_note}<p class="wz-lrow__meta" style="color: var(--danger)">{t('Revision:')} {x.revision_note}</p>{/if}
						</div><div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(x.total)}</span></span><Badge tone={s[0]} text={t(s[1])} /></div></a></li>
					{/each}
				</ul>
				<Pager p={d.pager} onpage={(n) => { pg = n; reload(); }} />
			{:else}
				<WzEmpty icon="receipt-2" title={t('No documents here')} text={t('Try another tab, or create a quotation or invoice.')} />
			{/if}
		</section>
	{/if}
</div>

<WzDialog bind:open={recOpen} icon="refresh" title={t('Create recurring invoices for services that are due now?')} yes={t('Run Recurring Billing')} busy={busy} onconfirm={recurring} />
