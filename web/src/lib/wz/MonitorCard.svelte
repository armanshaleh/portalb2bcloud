<script lang="ts">
	/** Kartu monitor kanvas (staf): nama, "lokasi · kategori", lencana, 48 bar riwayat, 3 angka, cek terakhir, isi tambahan. */
	import type { Snippet } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { ms, pct, label, datetime } from '$lib/format';
	import CardHead from './CardHead.svelte';
	import Badge from './Badge.svelte';
	import type { Mon, Beat } from '$lib/monitor';
	let { m, href = '', children }: { m: Mon; href?: string; children?: Snippet } = $props();
	const LABELS: Record<string, string> = { UP: 'Active', DEGRADED: 'Degraded', DOWN: 'Down', MAINTENANCE: 'Maintenance', PENDING: 'Awaiting data' };
	const CATS: Record<string, string> = { FACILITY: 'Facility', DEDICATED: 'Dedicated', TRANSIT: 'Transit' };
	const tone = (s: string) => (s === 'UP' ? 'success' : s === 'DOWN' ? 'danger' : ['DEGRADED', 'MAINTENANCE'].includes(s) ? 'warning' : 'neutral');
	const cls = (b: Beat) => (!b ? 'none' : b.status === 'DOWN' ? 'down' : ['PENDING', 'DEGRADED', 'MAINTENANCE'].includes(b.status) ? 'pend' : '');
</script>

<svelte:element this={href ? 'a' : 'section'} class="wz-card" {href} style={href ? 'display: block; color: inherit; text-decoration: none' : undefined} aria-label={href ? `${m.name} · ${t('Settings & Access')}` : undefined}>
	<CardHead title={m.name} sub="{m.location || '—'} · {t(CATS[m.category] ?? m.category)}">{#if m.is_active === false}<Badge text={t('Inactive')} />{:else}<Badge tone={tone(m.status)} text={t(LABELS[m.status] ?? m.status)} />{/if}</CardHead>
	<div class="wz-beats">{#each m.beats as b, i (i)}<span class={cls(b)} title={b ? `${label(b.status)}${b.latency_ms != null ? ` · ${ms(b.latency_ms)}` : ''} · ${datetime(b.checked_at)}` : ''}></span>{/each}</div>
	<div class="wz-kv3"><div><p>{t('Current')}</p><b>{ms(m.last_latency_ms)}</b></div><div><p>{t('Avg 24h')}</p><b>{ms(m.avg_latency24h)}</b></div><div><p>{t('Uptime 24h')}</p><b>{pct(m.uptime24h)}</b></div></div>
	<p class="cap">{t('Last check')} {datetime(m.last_checked_at)}</p>
	{#if children}{@render children()}{/if}
</svelte:element>
