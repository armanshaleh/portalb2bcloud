<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Kontrak pelanggan (board kanvas c-contracts)
	 * Kartu "Dokumen Layanan" (judul + jumlah) → daftar: nama dokumen, "nomor · nomor penawaran" (code), lencana kanan
	 *   (Menunggu TTD / Perlu Dilengkapi + Perlu Tindakan / Sudah TTD). Banner peringatan watermark. Kartu "Perjanjian":
	 *   kontrak unggahan staf (judul, periode, lencana jenis). HP: baris menumpuk; nomor panjang truncate.
	 */
	import '$lib/pages/c-contracts.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { DOC_KIND, docBadges } from '$lib/docs';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { id: string; doc_kind: string; doc_number: string | null; quotation_number: string | null; status: string };
	type Row = { id: string; title: string; contract_type: string; start_date: string | null; end_date: string | null };
	type Data = { docs: Doc[]; rows: Row[] };
	const pd = new PageData<Data>(() => '/user/contracts');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const period = (r: Row) => (r.start_date || r.end_date ? `${date(r.start_date)} – ${date(r.end_date)}` : '');
</script>

<div class="pg-c-contracts" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 280px"></section>
	{:else if d}
		<section class="wz-card">
			<CardHead title={t('Service Documents')} sub="{d.docs.length} {t('documents')}" />
			{#if d.docs.length}
				<ul class="wz-list">
					{#each d.docs as x (x.id)}
						<li><a class="wz-lrow" href="{base}/user/docs/{x.id}">
							<div style="min-width: 0"><p class="wz-lrow__title">{t(DOC_KIND[x.doc_kind] ?? x.doc_kind)}</p><p class="wz-lrow__meta"><span class="code">{[x.doc_number, x.quotation_number].filter(Boolean).join(' · ')}</span></p></div>
							<div class="wz-lrow__end">{#each docBadges(x) as [tone, txt] (txt)}<Badge {tone} text={txt} />{/each}</div>
						</a></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="signature" title={t('No documents yet')} text={t('Subscription forms, activation and handover certificates and agreements appear here.')} />
			{/if}
		</section>
		<WzBanner tone="warning">{t('Documents carry a watermark with your identity. Please do not share them.')}</WzBanner>
		<section class="wz-card">
			<CardHead title={t('Agreements')} />
			<ul class="wz-list">
				{#each d.rows as r (r.id)}
					<li><a class="wz-lrow" href="/user/contracts/{r.id}" data-sveltekit-reload>
						<div style="min-width: 0"><p class="wz-lrow__title">{r.title}</p><p class="wz-lrow__meta">{period(r)}</p></div>
						<div class="wz-lrow__end"><Badge tone="neutral" text={r.contract_type} /></div>
					</a></li>
				{:else}
					<li><p class="cap" style="margin: 0">{t('No uploaded agreements yet.')}</p></li>
				{/each}
			</ul>
		</section>
	{/if}
</div>
