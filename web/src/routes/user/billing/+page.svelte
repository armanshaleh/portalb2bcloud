<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Billing klien
	 * Mobile (<768): ringkasan tagihan 1 kolom (angka besar, meta wrap); tab scroll di dalam dirinya; baris invoice:
	 *   nomor + meta kiri, total di atas badge di kanan.
	 * Tablet (768–1023): sama, kartu lebih lega (p-5, gap-5); total dan badge satu baris.
	 * Desktop (≥1024): di dalam max-w-7xl; ringkasan dua sisi (angka kiri, meta kanan); hover baris jelas.
	 * Overlap diantisipasi: nomor dokumen panjang (truncate mono), nominal besar (tabular-nums, kolom auto), tab banyak.
	 */
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { docStatus } from '$lib/status';
	import { PageData } from '$lib/page.svelte';
	import Card from '$lib/components/Card.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Segmented from '$lib/components/Segmented.svelte';
	import ListRow from '$lib/components/ListRow.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import SkeletonList from '$lib/components/SkeletonList.svelte';
	import LoadError from '$lib/components/LoadError.svelte';

	type Doc = { id: string; doc_number: string; issue_date: string; due_date: string | null; total: number; status: string };
	type Data = { docs: Doc[]; labels: string[]; outstanding: number; unpaid_count: number; next_due: string | null; paid_count: number; quote_count: number; tab: string };

	let tab = $state(['paid', 'quotes', 'all'].includes(page.url.searchParams.get('tab') ?? '') ? (page.url.searchParams.get('tab') as string) : 'unpaid');
	const pd = new PageData<Data>(() => `/user/billing?tab=${tab}`);
	onMount(() => pd.load());

	const d = $derived(pd.data);
	const tabs = $derived([
		{ value: 'unpaid', label: t('Unpaid'), count: d?.unpaid_count },
		{ value: 'paid', label: t('Paid'), count: d?.paid_count },
		{ value: 'quotes', label: t('Quotations'), count: d?.quote_count },
		{ value: 'all', label: t('All') }
	]);
	function onTab() {
		goto(`?tab=${tab}`, { replaceState: true, noScroll: true, keepFocus: true });
		pd.load(true);
	}
</script>

<div class="flex flex-col gap-4 md:gap-5">
	<!-- Summary -->
	<section class="rounded-3xl border border-line bg-surface p-4 shadow-sm md:p-5">
		{#if pd.loading && !d}
			<div class="flex flex-col gap-2"><div class="h-4 w-24 animate-pulse rounded bg-hover"></div><div class="h-8 w-48 animate-pulse rounded bg-hover"></div></div>
		{:else if d && d.unpaid_count}
			<div class="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
				<div class="min-w-0">
					<p class="text-[12.5px] font-medium text-ink-2">{t('Outstanding')}</p>
					<p class="text-[26px] font-bold leading-9 tabular-nums break-words text-danger md:text-[30px]">{idr(d.outstanding)}</p>
				</div>
				<div class="flex flex-wrap gap-x-5 gap-y-1 text-[13px] text-ink-2">
					<span><b class="text-ink">{d.unpaid_count}</b> {t('unpaid invoice(s)')}</span>
					{#if d.next_due}<span>{t('Next due')} <b class="text-ink">{date(d.next_due)}</b></span>{/if}
				</div>
			</div>
		{:else if d}
			<div class="flex items-center gap-3">
				<span class="grid size-11 shrink-0 place-items-center rounded-2xl bg-success/12 text-success"><Icon name="circle-check" class="size-6" /></span>
				<div class="min-w-0"><p class="text-[15px] font-bold">{t('All Paid')}</p><p class="text-[12.5px] text-ink-3">{t('No unpaid invoices.')}</p></div>
			</div>
		{/if}
	</section>

	<Card>
		<Segmented options={tabs} bind:value={tab} label={t('Billing')} onchange={onTab} />
		{#if pd.loading}
			<SkeletonList rows={3} />
		{:else if pd.failed}
			<LoadError retry={() => pd.load()} />
		{:else if d && d.docs.length === 0}
			<EmptyState
				icon={tab === 'unpaid' ? 'circle-check' : 'receipt-2'}
				title={tab === 'unpaid' ? t('No unpaid invoices') : t('Nothing here yet')}
				text={tab === 'unpaid' ? t("You're all paid up.") : t('Your quotations and invoices appear here.')}
			/>
		{:else if d}
			<ul class="flex flex-col gap-2">
				{#each d.docs as doc, i (doc.id)}
					{@const st = docStatus(doc.status)}
					<li>
						<ListRow href="/user/billing/{doc.id}" title={doc.doc_number} mono>
							{#snippet meta()}{t(d.labels[i])} {t('· issued')} {date(doc.issue_date)}{#if doc.due_date} {t('· due')} {date(doc.due_date)}{/if}{/snippet}
							{#snippet end()}
								<span class="text-[13.5px] font-bold tabular-nums whitespace-nowrap">{idr(doc.total)}</span>
								<Badge tone={st[0]}>{t(st[1])}</Badge>
							{/snippet}
						</ListRow>
					</li>
				{/each}
			</ul>
		{/if}
	</Card>
</div>
