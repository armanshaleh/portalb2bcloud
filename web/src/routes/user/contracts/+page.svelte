<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Kontrak klien
	 * Mobile (<768): tumpukan 1 kolom: kartu Dokumen Layanan → peringatan watermark → kartu Perjanjian.
	 *   Baris dokumen: jenis + nomor (mono, wrap) kiri, badge status (+ "Action Needed") bertumpuk kanan.
	 * Tablet/Desktop: sama dalam max-w-7xl, badge satu baris, hover baris jelas.
	 * Overlap diantisipasi: nomor dokumen panjang (break-words), dua badge (kolom kanan flex-col di HP).
	 */
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { serviceDocStatus, SERVICE_DOC_KIND } from '$lib/status';
	import { PageData } from '$lib/page.svelte';
	import Card from '$lib/components/Card.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Banner from '$lib/components/Banner.svelte';
	import ListRow from '$lib/components/ListRow.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import SkeletonList from '$lib/components/SkeletonList.svelte';
	import LoadError from '$lib/components/LoadError.svelte';

	type SDoc = { id: string; doc_kind: string; doc_number: string; quotation_number: string | null; status: string };
	type Contract = { id: string; title: string; start_date: string; end_date: string; contract_type: string };
	const pd = new PageData<{ docs: SDoc[]; rows: Contract[] }>(() => '/user/contracts');
	onMount(() => pd.load());
</script>

<div class="flex flex-col gap-4 md:gap-5">
	{#if pd.loading}
		<Card title={t('Service Documents')}><SkeletonList rows={3} /></Card>
	{:else if pd.failed}
		<Card><LoadError retry={() => pd.load()} /></Card>
	{:else if pd.data}
		{@const d = pd.data}
		{#if d.docs.length}
			<Card title={t('Service Documents')} sub="{d.docs.length} {t('documents')}">
				<ul class="flex flex-col gap-2">
					{#each d.docs as doc (doc.id)}
						{@const st = serviceDocStatus(doc.status)}
						<li>
							<ListRow href="/user/docs/{doc.id}" title={t(SERVICE_DOC_KIND[doc.doc_kind] ?? doc.doc_kind)}>
								{#snippet meta()}<span class="font-mono">{doc.doc_number}{#if doc.quotation_number} · {doc.quotation_number}{/if}</span>{/snippet}
								{#snippet end()}
									<Badge tone={st[0]}>{t(st[1])}</Badge>
									{#if doc.status === 'DRAFT'}<Badge tone="warning">{t('Action Needed')}</Badge>{/if}
								{/snippet}
							</ListRow>
						</li>
					{/each}
				</ul>
			</Card>
		{/if}
		<Banner tone="warning">{t('Documents are watermarked with your identity. Please do not share them.')}</Banner>
		<Card title={t('Agreements')}>
			{#if d.rows.length === 0}
				<EmptyState icon="file-text" title={t('No contracts yet')} text={t('Agreements shared by Wise Zone appear here.')} />
			{:else}
				<ul class="flex flex-col gap-2">
					{#each d.rows as c (c.id)}
						<li>
							<ListRow href="/user/contracts/{c.id}" title={c.title}>
								{#snippet meta()}{date(c.start_date)} – {date(c.end_date)}{/snippet}
								{#snippet end()}<Badge>{c.contract_type}</Badge>{/snippet}
							</ListRow>
						</li>
					{/each}
				</ul>
			{/if}
		</Card>
	{/if}
</div>
