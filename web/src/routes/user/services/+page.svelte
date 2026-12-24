<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Layanan Saya (board kanvas c-services / c-services-empty)
	 * Satu kartu "Layanan" (judul + jumlah) → tab lini (Semua · Wise Cloud · Wise Network · Wise Managed; di bawah 450px
	 *   lebar kartu berubah jadi dropdown) → daftar baris: nama, kode tebal · lini · siklus · info (rak / uji coba), nominal + lencana di kanan.
	 * HP: baris menumpuk (nominal + lencana pindah ke bawah, container query wz-list). Tablet/desktop: satu baris.
	 * Teks panjang: judul & meta truncate oleh wz-lrow. Kosong: wz-empty + tombol Pesan Layanan.
	 */
	import { page } from '$app/state';
	import { keepTab, tabFrom } from '$lib/tabs';
	import '$lib/pages/c-services.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { LINE, CYCLE, serviceBadge, trialDay } from '$lib/svc';
	import Icon from '$lib/components/Icon.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Row = { id: string; service_code: string; service_name: string; service_line: string | null; status: string; billing_cycle: string; unit_price: number; activated_at: string | null; trial_until: string | null; rack: string | null; u_position: string | null; next_invoice_date: string | null };
	type Data = { rows: Row[]; total: number; today: string };
	const pd = new PageData<Data>(() => '/user/services');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	let line = $state(tabFrom(page.url, ['CLOUD', 'NETWORK', 'MANAGED'], ''));
	const rows = $derived((d?.rows ?? []).filter((r) => !line || r.service_line === line));
	const count = (l: string) => (d?.rows ?? []).filter((r) => r.service_line === l).length;
	const items = $derived([
		{ key: '', label: t('All'), count: d?.rows.length ?? 0 },
		...['CLOUD', 'NETWORK', 'MANAGED'].map((l) => ({ key: l, label: LINE[l], count: count(l) }))
	]);
	function meta(r: Row) {
		const parts = [LINE[r.service_line ?? ''] ?? '', t(CYCLE[r.billing_cycle] ?? r.billing_cycle)];
		const tr = trialDay(r.activated_at, r.trial_until, d?.today ?? '');
		if (tr) parts.push(t('trial day {} of {}').replace('{}', String(tr[0])).replace('{}', String(tr[1])) + `, ${t('automatic SHC')} ${date(r.trial_until)}`);
		else if (r.rack) parts.push(`${t('rack')} ${r.rack}${r.u_position ? ' ' + r.u_position : ''}`);
		else if (r.status === 'ACTIVE' && r.next_invoice_date) parts.push(`${t('next invoice')} ${date(r.next_invoice_date)}`);
		return parts.filter(Boolean).join(' · ');
	}
</script>

<div class="pg-c-services" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 280px"></section>
	{:else if d}
		<section class="wz-card">
			{#if d.rows.length}
				<Tabs bind:value={line} fit={450} {items} onchange={keepTab} />
				<ul class="wz-list">
					{#each rows as r (r.id)}
						{@const [tone, txt] = serviceBadge(r.status, !!trialDay(r.activated_at, r.trial_until, d.today))}
						<li><a class="wz-lrow" href="{base}/user/services/{r.id}">
							<div style="min-width: 0"><p class="wz-lrow__title">{r.service_name}</p><p class="wz-lrow__meta"><span class="code">{r.service_code}</span> · {meta(r)}</p></div>
							<div class="wz-lrow__end"><Rp v={r.unit_price} amount /><Badge {tone} text={txt} /></div>
						</a></li>
					{:else}
						<li><p class="cap" style="margin: 0">{t('No services in this line.')}</p></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="server-2" title={t('No services yet')} text={t('Services you order appear here once they are active or in their trial period.')}>
					<a class="wz-btn wz-btn--primary" href="{base}/user/orders" style="color: var(--primary-ink)"><Icon name="shopping-cart" class="wz-icon" />{t('Order Service')}</a>
				</WzEmpty>
			{/if}
		</section>
	{/if}
</div>
