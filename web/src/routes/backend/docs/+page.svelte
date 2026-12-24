<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Dokumen Layanan (board kanvas docs)
	 * Satu kartu: tab Semua/Perlu Dilengkapi/Menunggu Persetujuan/Menunggu TTD/Sudah TTD (select di bawah 720px) → lt-bar
	 *   cari nomor/pelanggan + Dokumen Lain (legal) → daftar nomor, "jenis · lini · pelanggan · SPH · tanggal", lencana.
	 */
	import { nameOf, tabFrom } from '$lib/tabs';
	import '$lib/pages/docs.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData, prefetch } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type D = { id: string; doc_number: string | null; doc_kind: string; service_line: string | null; customer_name: string; customer_code: string; quotation_number: string | null; created_at: string; status: string; data?: Record<string, string> };
	type Data = { docs: D[]; counts: { all: number; draft: number; pending: number; approved: number; signed: number; other: number } };
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { DRAFT: 'to-complete', APPROVED: 'awaiting-signature' };
	let status = $state(tabFrom(page.url, ['ALL', 'DRAFT', 'PENDING_APPROVAL', 'APPROVED', 'SIGNED'], 'ALL', NAMES_URL));
	let q = $state(page.url.searchParams.get('q') ?? '');
	const pd = new PageData<Data>(() => `/backend/docs?status=${status}&q=${encodeURIComponent(q)}`);
	// Sesudah tampil, siapkan tab status lain dan Dokumen Lain.
	onMount(async () => {
		await pd.load();
		for (const s of ['ALL', 'DRAFT', 'PENDING_APPROVAL', 'APPROVED', 'SIGNED']) prefetch(`/backend/docs?status=${s}&q=`);
		prefetch('/backend/contracts');
	});
	const d = $derived(pd.data);
	const KIND: Record<string, string> = { FAB: 'Subscription Form', BA: 'Order', BAA: 'Activation Report', BAST: 'Handover Report', PKS: 'Master Service Agreement', SPKM: 'Internet Partnership Work Order' };
	const ST: Record<string, string> = { DRAFT: 'To Complete', PENDING_APPROVAL: 'Pending Approval', APPROVED: 'Awaiting Signature', SIGNED: 'Signed', CANCELLED: 'Cancelled', REJECTED: 'Needs Revision' };
	const tone = (s: string) => (s === 'SIGNED' ? 'success' : s === 'APPROVED' ? 'info' : s === 'PENDING_APPROVAL' ? 'warning' : s === 'CANCELLED' ? 'danger' : 'neutral');
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	function reload() { goto(`?tab=${nameOf(status, NAMES_URL)}${q ? `&q=${encodeURIComponent(q)}` : ''}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(true); }
	let timer: ReturnType<typeof setTimeout>;
</script>

<div class="pg-docs" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<Tabs fit={920} bind:value={status} onchange={(k) => (k === 'OTHER' ? goto(`${base}/backend/contracts`) : reload())} items={[{ key: 'ALL', label: t('All'), count: d?.counts.all }, { key: 'DRAFT', label: t('To Complete'), count: d?.counts.draft }, { key: 'PENDING_APPROVAL', label: t('Pending Approval'), count: d?.counts.pending }, { key: 'APPROVED', label: t('Awaiting Signature'), count: d?.counts.approved }, { key: 'SIGNED', label: t('Signed'), count: d?.counts.signed }, ...(session.me?.caps?.legal ? [{ key: 'OTHER', label: t('Other Documents'), count: d?.counts.other }] : [])]} />
			<input class="wz-input" type="search" bind:value={q} oninput={() => { clearTimeout(timer); timer = setTimeout(reload, 300); }} placeholder={t('Number or customer')} aria-label={t('Search')} />
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 240px; border-radius: 16px"></div>
			{:else if d && d.docs.length}
				<ul class="wz-list">
					{#each d.docs as x (x.id)}
						<li><a class="wz-lrow" href="/app/backend/docs/{x.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{x.doc_number}</p>
							<p class="wz-lrow__meta">{t(KIND[x.doc_kind] ?? x.doc_kind)}{#if x.service_line}{' · '}{LINE[x.service_line]}{/if} · {x.customer_name} ({x.customer_code}){#if x.quotation_number}{' · '}{x.quotation_number}{/if} · {date(x.created_at)}</p></div>
							<div class="wz-lrow__end"><Badge tone={tone(x.status)} text={t(ST[x.status] ?? x.status)} /></div></a></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="file-text" title={t('No documents here')} text={t('Subscription forms and agreements appear here once a quotation is accepted.')} />
			{/if}
		</section>
	{/if}
</div>
