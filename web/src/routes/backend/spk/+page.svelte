<script lang="ts">
	/*
	 * KONTRAK LAYOUT — SPK (board kanvas spk)
	 * Satu kartu "Pekerjaan": tab Aktif/Selesai/Dibatalkan/Semua (select di bawah 360px) → daftar nomor SPK, "instruksi ·
	 *   pelanggan · jadwal/selesai · teknisi atau vendor", lencana status.
	 */
	import '$lib/pages/spk.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { date, datetime } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type W = { id: string; wo_number: string | null; instructions: string | null; customer_name: string; status: string; completed_at: string | null; scheduled_at: string | null; executor: string; vendor_name: string | null; assignees: string | null };
	type Data = { orders: W[]; counts: { open: number; done: number; cancelled: number; all: number }; all: boolean; subtitle: string };
	let status = $state(page.url.searchParams.get('status') ?? 'OPEN');
	const pd = new PageData<Data>(() => `/backend/spk?status=${status}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => { if (d) setHead(t('Work Order'), t(d.subtitle)); });
	const ST: Record<string, string> = { ASSIGNED: 'Scheduled', ON_THE_WAY: 'On the Way', ON_SITE: 'On Site', DONE: 'Done', CANCELLED: 'Cancelled' };
	const tone = (s: string) => (s === 'DONE' ? 'success' : s === 'CANCELLED' ? 'neutral' : ['ON_THE_WAY', 'ON_SITE'].includes(s) ? 'info' : 'warning');
	const short = (s: string) => (s.length > 60 ? `${s.slice(0, 59)}…` : s);
	function sw() { goto(`?status=${status}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(); }
</script>

<div class="pg-spk" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<CardHead title={t('Jobs')} sub="{d?.orders.length ?? 0} {t('jobs')}" />
			<Tabs fit={360} bind:value={status} onchange={sw} items={[{ key: 'OPEN', label: t('Active'), count: d?.counts.open }, { key: 'DONE', label: t('Done'), count: d?.counts.done }, { key: 'CANCELLED', label: t('Cancelled'), count: d?.counts.cancelled }, { key: 'ALL', label: t('All'), count: d?.counts.all }]} />
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 240px; border-radius: 16px"></div>
			{:else if d && d.orders.length}
				<ul class="wz-list">
					{#each d.orders as w (w.id)}
						<li><a class="wz-lrow" href="/app/backend/spk/{w.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{w.wo_number}</p>
							<p class="wz-lrow__meta">{#if w.instructions}{short(w.instructions)}{' · '}{/if}{w.customer_name}{#if w.status === 'DONE' && w.completed_at}{' · '}{t('done')} {date(w.completed_at)}{:else if w.scheduled_at}{' · '}{t('schedule')} {datetime(w.scheduled_at)}{/if} · {#if w.executor === 'VENDOR'}{w.vendor_name} ({t('vendor')}){:else}{w.assignees || '—'}{/if}</p></div>
							<div class="wz-lrow__end"><Badge tone={tone(w.status)} text={t(ST[w.status] ?? w.status)} /></div></a></li>
					{/each}
				</ul>
			{:else if d}
				<WzEmpty icon="clipboard-check" title={t('No work orders here')} text={t(d.all ? 'Work orders are issued from a signed subscription form in Service Documents.' : 'Work orders (SPK) assigned to you will appear here.')} />
			{/if}
		</section>
	{/if}
</div>
