<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Layanan pelanggan (board kanvas c-service)
	 * Header: kembali · kode SVC + lencana status & lini · subjudul "nama · Rp / periode" (HP: "Detail Layanan").
	 * Desktop (≥1024): g.gmain dua kolom: kiri (Rincian kv, Dokumen), kanan (Faktur Terakhir, Bantuan).
	 * Tablet/HP: satu kolom berurutan. Nilai kv rata kanan; nomor dokumen (code) truncate; tombol Bantuan rata kanan, membungkus di HP.
	 */
	import '$lib/pages/c-service.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { LINE, CYCLE_TITLE, CYCLE_PER, serviceBadge, serviceBadgeKey, trialDay } from '$lib/svc';
	import { docStatus } from '$lib/status';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Svc = { id: string; service_code: string; service_name: string; service_line: string; status: string; billing_cycle: string; unit_price: number; activated_at: string | null; trial_until: string | null; rack: string | null; u_position: string | null; ip_addresses: string | null; vlan: string | null; next_invoice_date: string | null; contract_end: string | null };
	type DocLink = { href: string; number: string; kind: string; when: string };
	type Inv = { id: string; doc_number: string | null; status: string; total: number; due_date: string | null };
	type Data = { s: Svc; docs: DocLink[]; invoices: Inv[] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/user/services/${id}`);
	const today = new Date(Date.now() + 7 * 3600e3).toISOString().slice(0, 10);
	onMount(async () => {
		await pd.load();
		const s = pd.data?.s;
		if (s) {
			const [tone, text] = serviceBadgeKey(s.status, !!trialDay(s.activated_at, s.trial_until, today));
			setHead(s.service_code, s.service_name, {
				back: `${base}/user/services`, mobileTitle: 'Service Details',
				badges: [{ tone, text }, { tone: 'neutral', text: LINE[s.service_line] ?? s.service_line }],
				money: { v: s.unit_price, suffix: CYCLE_PER[s.billing_cycle] ?? 'month' }
			});
		}
	});
	const d = $derived(pd.data);
	const DOC: Record<string, string> = { QUO: 'Price Quotation', FAB: 'Subscription Form', BAA: 'Service Activation Certificate', BAST: 'Service Handover Certificate', PKS: 'Cooperation Agreement', BA: 'Berita Acara' };
	const rows = $derived.by(() => {
		const s = d?.s;
		if (!s) return [];
		const out: [string, string][] = [];
		if (s.rack) out.push([t('Rack'), s.rack]);
		if (s.u_position) out.push([t('U Position'), s.u_position]);
		if (s.ip_addresses) out.push([t('IP Address'), s.ip_addresses]);
		if (s.vlan) out.push(['VLAN', s.vlan]);
		out.push([t('Activated'), date(s.activated_at)]);
		const tr = trialDay(s.activated_at, s.trial_until, today);
		if (tr) out.push([t('Trial'), `${t('day {} of {}').replace('{}', String(tr[0])).replace('{}', String(tr[1]))} · ${t('until')} ${date(s.trial_until)}`]);
		out.push([t('Billing Cycle'), t(CYCLE_TITLE[s.billing_cycle] ?? s.billing_cycle)]);
		if (s.contract_end) out.push([t('Contract Ends'), date(s.contract_end)]);
		if (s.status === 'ACTIVE' && s.next_invoice_date) out.push([t('Next Invoice'), date(s.next_invoice_date)]);
		return out;
	});
	const invStatus = (s: string): [string, string] => (s === 'PAID' ? ['success', t('Paid')] : ['warning', t('Unpaid')]);
</script>

<div class="pg-c-service" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 280px"></section>
	{:else if d}
		{@const [tone, txt] = serviceBadge(d.s.status, !!trialDay(d.s.activated_at, d.s.trial_until, today))}
		<div class="wz-app-mob-block" style="flex-direction: column; gap: 8px">
			<p class="wz-dhead__code" style="margin: 0; min-width: 0; overflow-wrap: anywhere">{d.s.service_code}</p>
			<div style="display: flex; flex-wrap: wrap; gap: 6px"><Badge {tone} text={txt} /><Badge tone="neutral" text={LINE[d.s.service_line] ?? d.s.service_line} /></div>
			<p style="margin: 0; font-size: 12.5px; color: var(--ink-2)">{d.s.service_name} · <Rp v={d.s.unit_price} /> / {t(CYCLE_PER[d.s.billing_cycle] ?? 'month')}</p>
		</div>
		<div class="g gmain">
			<div class="stack">
				<section class="wz-card"><dl class="kv kv-r" style="grid-template-columns: auto minmax(0, 1fr)">{#each rows as [k, v] (k)}<dt>{k}</dt><dd>{v}</dd>{/each}</dl></section>
				<section class="wz-card">
					<CardHead title={t('Documents')} />
					<ul class="wz-list">
						{#each d.docs as doc (doc.href)}
							<li><a class="wz-lrow" href={doc.href} data-sveltekit-reload>
								<div style="min-width: 0"><p class="wz-lrow__title code">{doc.number}</p><p class="wz-lrow__meta">{t(DOC[doc.kind] ?? doc.kind)} · {date(doc.when)}</p></div>
								<div class="wz-lrow__end"><Icon name="download" class="wz-icon" /></div>
							</a></li>
						{:else}
							<li><p class="cap" style="margin: 0">{t('No documents yet.')}</p></li>
						{/each}
					</ul>
				</section>
			</div>
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Latest Invoices')} />
					<ul class="wz-list">
						{#each d.invoices as inv (inv.id)}
							{@const [tone, txt] = invStatus(inv.status)}
							<li><a class="wz-lrow" href="{base}/user/billing/{inv.id}">
								<div style="min-width: 0"><p class="wz-lrow__title code">{inv.doc_number}</p><p class="wz-lrow__meta">{t('Invoice')} · {t('due')} {date(inv.due_date)}</p></div>
								<div class="wz-lrow__end"><Rp v={inv.total} amount /><Badge {tone} text={txt} /></div>
							</a></li>
						{:else}
							<li><p class="cap" style="margin: 0">{t('No invoices for this service yet.')}</p></li>
						{/each}
					</ul>
				</section>
				<section class="wz-card">
					<CardHead title={t('Help')} />
					<div class="stack">
						<p class="muted" style="margin: 0">{t('Need more rack space or IPs, or want to change your package? We will send you a change quotation.')}</p>
						<div class="row-end">
							<a class="wz-btn wz-btn--outline wz-btn--sm" href="{base}/user/tickets/new?service={d.s.id}&category=GENERAL"><Icon name="pencil" class="wz-icon" />{t('Request a Change')}</a>
							<a class="wz-btn wz-btn--primary" href="{base}/user/tickets/new?service={d.s.id}&category=TECHNICAL" style="color: var(--primary-ink)"><Icon name="lifebuoy" class="wz-icon" />{t('Open a Ticket')}</a>
						</div>
					</div>
				</section>
			</div>
		</div>
	{/if}
</div>
