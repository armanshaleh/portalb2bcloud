<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tiket Support pelanggan (board kanvas c-tickets / c-tickets-empty)
	 * Satu kartu "Tiket Saya" (judul + jumlah, tombol Tiket Baru kanan atas) → daftar: subjek, "kode · kategori · tanggal",
	 *   lencana status (badge tunggal di tengah kanan desktop). HP: tombol tetap di kepala kartu; subjek panjang truncate.
	 */
	import '$lib/pages/c-tickets.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { CATEGORY, ticketBadge } from '$lib/tickets';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Row = { id: string; ticket_no: string | null; subject: string; category: string; status: string; created_at: string };
	type Data = { rows: Row[]; verified: boolean };
	const pd = new PageData<Data>(() => '/user/tickets');
	onMount(() => pd.load());
	const d = $derived(pd.data);
</script>

<div class="pg-c-tickets" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 280px"></section>
	{:else if d}
		<section class="wz-card">
			<CardHead title={t('My Tickets')} sub="{d.rows.length} {t('tickets')}">
				{#if d.rows.length}<a class="wz-btn wz-btn--primary" href="{base}/user/tickets/new" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('New Ticket')}</a>{/if}
			</CardHead>
			{#if d.rows.length}
				<ul class="wz-list">
					{#each d.rows as r (r.id)}
						{@const [tone, txt] = ticketBadge(r.status)}
						<li><a class="wz-lrow" href="{base}/user/tickets/{r.id}">
							<div style="min-width: 0"><p class="wz-lrow__title">{r.subject}</p><p class="wz-lrow__meta"><span class="code">{r.ticket_no}</span> · {t(CATEGORY[r.category] ?? r.category)} · {date(r.created_at)}</p></div>
							<div class="wz-lrow__end"><Badge {tone} text={txt} /></div>
						</a></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="lifebuoy" title={t('No tickets yet')} text={t('Need technical help, a data center visit or to send goods? Create a ticket and our team will respond.')}>
					<a class="wz-btn wz-btn--primary" href="{base}/user/tickets/new" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('Create Ticket')}</a>
				</WzEmpty>
			{/if}
		</section>
	{/if}
</div>
