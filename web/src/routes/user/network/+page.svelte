<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Status Jaringan pelanggan (board kanvas c-network)
	 * Banner status (sukses / bahaya bila ada monitor down) → grid g3 kartu monitor (desktop 3, tablet 2, HP 1 kolom).
	 * Kartu: kepala (nama + "lokasi · kategori", lencana status) → 48 bar riwayat `.wz-beats` (.down/.pend) →
	 *   `.wz-kv3` Saat ini / Rata-rata 24 jam / Uptime 24 jam → caption pengecekan terakhir. Dimuat ulang tiap 30 detik.
	 */
	import '$lib/pages/c-network.css';
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { ms, pct, label, datetime } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Beat = { status: string; latency_ms: number | null; checked_at: string } | null;
	type Mon = { id: string; name: string; location: string | null; category: string; status: string; beats: Beat[]; last_latency_ms: number | null; avg_latency24h: number | null; uptime24h: number | null; last_checked_at: string | null };
	const pd = new PageData<{ monitors: Mon[]; down: number }>(() => '/user/network');
	onMount(() => {
		pd.load();
		const id = setInterval(() => pd.load(true), 30_000);
		return () => clearInterval(id);
	});
	const d = $derived(pd.data);
	const ST: Record<string, [string, string]> = { UP: ['success', 'Active'], DOWN: ['danger', 'Down'], PENDING: ['warning', 'Pending'], PAUSED: ['neutral', 'Paused'] };
	const beat = (b: Beat) => (!b ? 'off' : b.status === 'DOWN' ? 'down' : b.status === 'UP' ? '' : 'pend');
</script>

<div class="pg-c-network" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g3">{#each [0, 1, 2] as i (i)}<section class="wz-card wz-skel" style="height: 220px"></section>{/each}</div>
	{:else if d && !d.monitors.length}
		<section class="wz-card"><WzEmpty icon="activity" title={t('No network monitors are assigned to your account yet.')} text={t('Our NOC team enables the facilities and endpoints relevant to your services.')} /></section>
	{:else if d}
		{#if d.down}
			<WzBanner tone="danger" icon="alert-triangle" title="{d.down} {t('monitor(s) reporting an outage')}" />
		{:else}
			<WzBanner tone="success" icon="circle-check" title={t('All systems monitored for you are operating normally')} />
		{/if}
		<div class="g g3">
			{#each d.monitors as m (m.id)}
				{@const st = ST[m.status] ?? ['neutral', m.status]}
				<section class="wz-card">
					<CardHead title={m.name} sub="{m.location || '—'} · {t(label(m.category))}"><Badge tone={st[0]} text={t(st[1])} /></CardHead>
					<div class="wz-beats" aria-label={t('Last 48 checks')}>
						{#each m.beats as b, i (i)}<span class={beat(b)} title={b ? `${b.status} · ${ms(b.latency_ms)} · ${datetime(b.checked_at)}` : ''}></span>{/each}
					</div>
					<div class="wz-kv3">
						<div><p>{t('Current')}</p><b>{ms(m.last_latency_ms)}</b></div>
						<div><p>{t('Avg 24h')}</p><b>{ms(m.avg_latency24h)}</b></div>
						<div><p>{t('Uptime 24h')}</p><b>{pct(m.uptime24h)}</b></div>
					</div>
					<p class="cap">{t('Last check')} {datetime(m.last_checked_at)}</p>
				</section>
			{/each}
		</div>
	{/if}
</div>
