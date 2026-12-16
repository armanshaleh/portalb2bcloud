<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tiket klien
	 * Mobile (<768): kepala kartu: judul + jumlah kiri, tombol "New Ticket" (44px) kanan; turun ke bawah bila sempit.
	 *   Baris: subjek (truncate) + meta (no tiket · kategori · tanggal, boleh wrap) kiri, badge kanan.
	 * Tablet (768–1023): sama, lebih lega. Desktop (≥1024): max-w-7xl, hover baris + panah.
	 * Overlap diantisipasi: subjek panjang (truncate), meta panjang (break-words), tombol vs judul (flex-wrap).
	 */
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { ticketStatus } from '$lib/status';
	import { PageData } from '$lib/page.svelte';
	import Card from '$lib/components/Card.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import ListRow from '$lib/components/ListRow.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import SkeletonList from '$lib/components/SkeletonList.svelte';
	import LoadError from '$lib/components/LoadError.svelte';
	import Icon from '$lib/components/Icon.svelte';

	type Row = { id: string; subject: string; ticket_no: string; created_at: string; status: string };
	const pd = new PageData<{ rows: Row[]; labels: string[] }>(() => '/user/tickets');
	onMount(() => pd.load());
	const newBtn = 'inline-flex min-h-11 items-center gap-2 rounded-[10px] bg-primary px-4 text-sm font-semibold text-primary-ink shadow-sm transition-colors hover:bg-primary-hover md:min-h-10';
</script>

<Card title={t('My Tickets')} sub={pd.data ? `${pd.data.rows.length} ${t('tickets')}` : ''}>
	{#snippet end()}<a href="{base}/user/tickets/new" class={newBtn}><Icon name="plus" />{t('New Ticket')}</a>{/snippet}
	{#if pd.loading}
		<SkeletonList />
	{:else if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.data && pd.data.rows.length === 0}
		<EmptyState icon="lifebuoy" title={t('No tickets yet')} text={t('Open a ticket for support or a data center visit.')}>
			{#snippet action()}<a href="{base}/user/tickets/new" class={newBtn}><Icon name="plus" />{t('New Ticket')}</a>{/snippet}
		</EmptyState>
	{:else if pd.data}
		{@const d = pd.data}
		<ul class="flex flex-col gap-2">
			{#each d.rows as it, i (it.id)}
				{@const st = ticketStatus(it.status)}
				<li>
					<ListRow href="/user/tickets/{it.id}" title={it.subject}>
						{#snippet meta()}<span class="font-mono">{it.ticket_no}</span> · {t(d.labels[i])} · {date(it.created_at)}{/snippet}
						{#snippet end()}<Badge tone={st[0]}>{t(st[1])}</Badge>{/snippet}
					</ListRow>
				</li>
			{/each}
		</ul>
	{/if}
</Card>
