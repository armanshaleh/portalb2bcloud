<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Antrean Tiket staf (board kanvas tickets)
	 * Satu kartu: tab status (Terbuka/Diproses/Disetujui/Ditolak/Ditutup/Semua; select di bawah 620px) → daftar subjek,
	 *   "kode · kategori · pelanggan (kode) · tanggal", lencana status.
	 */
	import '$lib/pages/tickets.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { CATEGORY } from '$lib/tickets';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Row = { id: string; subject: string; ticket_no: string | null; category: string; customer_name: string; customer_code: string; created_at: string; status: string };
	type Data = { shown: Row[]; filters: [string, number][] };
	let status = $state(page.url.searchParams.get('status') ?? 'OPEN');
	const pd = new PageData<Data>(() => `/backend/tickets?status=${status}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const NAMES: Record<string, string> = { OPEN: 'Open', IN_PROGRESS: 'In Progress', APPROVED: 'Approved', REJECTED: 'Rejected', CLOSED: 'Closed', ALL: 'All' };
	const tone = (s: string) => (['APPROVED', 'CLOSED'].includes(s) ? 'success' : s === 'REJECTED' ? 'danger' : s === 'IN_PROGRESS' ? 'info' : 'warning');
	const openN = $derived(d?.filters.find((f) => f[0] === 'OPEN')?.[1] ?? 0);
	function sw() { goto(`?status=${status}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(); }
</script>

<div class="pg-tickets" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<CardHead title={t('Ticket Queue')} sub="{openN} {t('open tickets')}" />
			<Tabs fit={620} bind:value={status} onchange={sw} items={(d?.filters ?? Object.keys(NAMES).map((k) => [k, 0] as [string, number])).map(([k, n]) => ({ key: k, label: t(NAMES[k] ?? k), count: d ? n : undefined }))} />
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 240px; border-radius: 16px"></div>
			{:else if d && d.shown.length}
				<ul class="wz-list">
					{#each d.shown as it (it.id)}
						<li><a class="wz-lrow" href="/app/backend/tickets/{it.id}"><div style="min-width: 0"><p class="wz-lrow__title">{it.subject}</p><p class="wz-lrow__meta"><span class="code">{it.ticket_no}</span> · {t(CATEGORY[it.category] ?? it.category)} · {it.customer_name} ({it.customer_code}) · {date(it.created_at)}</p></div><div class="wz-lrow__end"><Badge tone={tone(it.status)} text={t(NAMES[it.status] ?? it.status)} /></div></a></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="lifebuoy" title={t('No tickets here')} text={t('Tickets from customers appear here.')} />
			{/if}
		</section>
	{/if}
</div>
