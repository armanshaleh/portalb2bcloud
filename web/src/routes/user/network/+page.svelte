<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Status jaringan klien
	 * Mobile (<768): banner status → kartu monitor 1 kolom; 48 bar riwayat (flex, gap 2px, tiap bar flex-1 sehingga selalu muat);
	 *   3 angka (Current / Avg 24h / Uptime) grid 3 kolom.
	 * Tablet (768–1023): kartu monitor 2 kolom, gap-5. Desktop (≥1024): 2 kolom (3 bila ≥1280) di max-w-7xl.
	 * Overlap diantisipasi: nama monitor panjang vs badge (min-w-0 + flex-wrap), bar riwayat tidak pernah melebar (flex-1 min-w-0).
	 */
	import { onMount } from 'svelte';
	import { t, dateTime } from '$lib/i18n.svelte';
	import { ms, pct, label } from '$lib/format';
	import { monitorStatus } from '$lib/status';
	import { PageData } from '$lib/page.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Banner from '$lib/components/Banner.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import LoadError from '$lib/components/LoadError.svelte';

	type Beat = { status: string; latency_ms: number | null; checked_at: string } | null;
	type Mon = { id: string; name: string; location: string | null; category: string; status: string; beats: Beat[]; last_latency_ms: number | null; avg_latency24h: number | null; uptime24h: number | null; last_checked_at: string | null };
	const pd = new PageData<{ monitors: Mon[]; down: number; refresh: number }>(() => '/user/network');
	onMount(() => {
		pd.load();
		const id = setInterval(() => pd.load(true), 30_000);
		return () => clearInterval(id);
	});
	const beatCls = (b: Beat) => (!b ? 'bg-hover' : b.status === 'UP' ? 'bg-success' : b.status === 'DOWN' ? 'bg-danger' : 'bg-warning');
	const card = 'flex min-w-0 flex-col gap-4 rounded-3xl border border-line bg-surface p-4 shadow-sm md:p-5';
</script>

<div class="flex flex-col gap-4 md:gap-5">
	{#if pd.loading}
		<div class="grid grid-cols-1 gap-4 md:grid-cols-2 md:gap-5">
			{#each [0, 1] as i (i)}<div class="{card} h-48 animate-pulse" aria-busy="true"></div>{/each}
		</div>
	{:else if pd.failed}
		<div class={card}><LoadError retry={() => pd.load()} /></div>
	{:else if pd.data && pd.data.monitors.length === 0}
		<div class={card}><EmptyState icon="activity" title={t('No network monitors are assigned to your account yet.')} text={t('Our NOC team enables the facilities and endpoints relevant to your services.')} /></div>
	{:else if pd.data}
		{@const d = pd.data}
		<Banner tone={d.down ? 'danger' : 'success'} title={d.down ? `${d.down} ${t('monitor(s) reporting an outage')}` : t('All assigned systems operational')} />
		<div class="grid grid-cols-1 gap-4 md:grid-cols-2 md:gap-5 xl:grid-cols-3">
			{#each d.monitors as m (m.id)}
				{@const st = monitorStatus(m.status)}
				<article class={card}>
					<div class="flex flex-wrap items-start justify-between gap-2">
						<div class="min-w-0">
							<h2 class="text-[15px] font-bold leading-6 break-words">{m.name}</h2>
							<p class="text-[12px] text-ink-3">{m.location || '—'} · {t(label(m.category))}</p>
						</div>
						<Badge tone={st[0]}>{t(st[1])}</Badge>
					</div>
					<div class="flex h-8 min-w-0 items-stretch gap-[2px]" aria-label={t('Last 48 checks')}>
						{#each m.beats as b, i (i)}
							<span class="min-w-0 flex-1 rounded-[3px] {beatCls(b)}" title={b ? `${b.status} · ${ms(b.latency_ms)} · ${dateTime(b.checked_at)}` : ''}></span>
						{/each}
					</div>
					<div class="grid grid-cols-3 gap-2">
						{#each [[t('Current'), ms(m.last_latency_ms)], [t('Avg 24h'), ms(m.avg_latency24h)], [t('Uptime 24h'), pct(m.uptime24h)]] as [k, v] (k)}
							<div class="min-w-0 rounded-xl bg-surface-2 px-3 py-2"><p class="truncate text-[11.5px] text-ink-3">{k}</p><p class="truncate text-[14px] font-bold tabular-nums">{v}</p></div>
						{/each}
					</div>
					<p class="text-[11.5px] text-ink-3">{t('Last check')} {dateTime(m.last_checked_at)}</p>
				</article>
			{/each}
		</div>
	{/if}
</div>
