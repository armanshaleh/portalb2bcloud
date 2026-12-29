<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pesanan staf (board kanvas orders / orders-inq / order-mgd)
	 * Satu kartu "Permintaan Masuk": tab Pesanan / Permintaan Layanan / Disetujui / Ditolak (select di bawah 450px) → daftar:
	 *   produk × jumlah atau "Lini · kebutuhan", meta pelanggan · siklus · tanggal · catatan · SPH; aksi kanan Tolak (alasan) +
	 *   Buat SPH, selain itu lencana status. HP: aksi turun ke bawah baris.
	 */
	import { keepTab, tabFrom } from '$lib/tabs';
	import '$lib/pages/orders.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	import { orderStatus, follow } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type O = { id: string; product_name: string; quantity: number; customer_name: string; customer_code: string; billing_cycle: string; created_at: string; notes: string | null; doc_number: string | null; quotation_id: string | null; review_note: string | null; status: string; location: string; coords: string; point_a: string; point_b: string; target: string; attachment_name: string | null };
	type I = { id: string; service_line: string; need: string; customer_id: string; customer_name: string; customer_code: string; created_at: string; location: string; coords: string; point_b: string; point_a: string; net_type: string; category: string | null; target: string; attachment_name: string | null; doc_number: string | null; quotation_id: string | null; review_note: string | null; status: string };
	type Data = { rows: O[]; inquiries: I[]; counts: { pending: number; inquiry: number; approved: number; rejected: number } };
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { PENDING_APPROVAL: 'orders', INQUIRY: 'inquiries' };
	let tab = $state(tabFrom(page.url, ['PENDING_APPROVAL', 'INQUIRY', 'APPROVED', 'REJECTED'], 'PENDING_APPROVAL', NAMES_URL));
	const pd = new PageData<Data>(() => `/backend/orders?tab=${tab}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const caps = $derived(session.me?.caps ?? {});
	const NET_TYPE: Record<string, string> = { FIBER: 'Fibre optic internet', BACKHAUL: 'Fibre optic backhaul', BANDWIDTH: 'Internet bandwidth', TRANSIT: 'Global transit & content' };
	// Isian lama berupa teks bebas ditampilkan apa adanya.
	const targetText = (v: string) => (/^\d{4}-\d{2}-\d{2}$/.test(v) ? date(v) : v);
	const CYCLE: Record<string, string> = { MONTHLY: 'Monthly', QUARTERLY: 'Quarterly', ANNUALLY: 'Annually' };
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	function switchTab() { keepTab(tab, NAMES_URL); pd.load(); }

	let busy = $state(false);
	let rejectOrder = $state<O | null>(null);
	let rejOpen = $state(false);
	let reason = $state('');
	async function review(o: O, action: string, note = '') {
		busy = true;
		const res = await postForm(`/backend/orders/${o.id}/review`, { action, note });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { rejOpen = false; reason = ''; if (action === 'approve' && res.redirect && res.redirect.includes('/billing/')) follow(res.redirect); else pd.load(true); }
	}
	let rejectInq = $state<I | null>(null);
	let inqOpen = $state(false);
	async function declineInquiry() {
		if (!rejectInq) return;
		busy = true;
		const res = await postForm(`/backend/inquiries/${rejectInq.id}/reject`, {});
		busy = false;
		inqOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	const short = (s: string) => (s.length > 90 ? `${s.slice(0, 89)}…` : s);
</script>

<div class="pg-orders" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<Tabs fit={450} bind:value={tab} onchange={switchTab} items={[{ key: 'PENDING_APPROVAL', label: t('Orders'), count: d?.counts.pending }, { key: 'INQUIRY', label: t('Inquiries'), count: d?.counts.inquiry }, { key: 'APPROVED', label: t('Approved'), count: d?.counts.approved }, { key: 'REJECTED', label: t('Rejected'), count: d?.counts.rejected }]} />
			{#if !caps.approve && tab === 'PENDING_APPROVAL'}<p class="cap">{t('Pre-orders are approved by C Level or the Administrator.')}</p>{/if}
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 200px; border-radius: 16px"></div>
			{:else if d && (d.rows.length || d.inquiries.length)}
				<ul class="wz-list">
					{#each d.rows as o (o.id)}
						{@const s = orderStatus(o.status)}
						<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{o.product_name} × {o.quantity}</p>
							<p class="wz-lrow__meta">{o.customer_name} ({o.customer_code}) · {t(CYCLE[o.billing_cycle] ?? o.billing_cycle).toLowerCase()} · {date(o.created_at)}{#if o.location && !(o.point_a && o.location.startsWith('Titik interkoneksi '))}{' · '}{o.location}{/if}{#if o.point_a}{' · '}{t('Point A')}: {o.point_a}{/if}{#if o.point_b}{' · '}{t('Point B')}: {o.point_b}{/if}{#if o.coords}{' · '}<a href="https://www.google.com/maps?q={o.coords.replace(/ /g, '')}" target="_blank" rel="noopener">{o.coords} · {t('Open in Maps')}</a>{/if}{#if o.target}{' · '}{t('Target Active')} {targetText(o.target)}{/if}{#if o.attachment_name}{' · '}<a href="/backend/orders/{o.id}/file" target="_blank" rel="noopener">{o.attachment_name}</a>{/if}{#if o.notes}{' · '}{o.notes}{/if}{#if o.doc_number}{' · '}{t('Quote')} <a class="code" href="/app/backend/billing/{o.quotation_id}">{o.doc_number}</a>{/if}{#if o.review_note}{' · '}{o.review_note}{/if}</p></div>
							<div class="wz-lrow__end">
								{#if caps.approve && o.status === 'PENDING_APPROVAL'}
									<button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => { rejectOrder = o; reason = ''; rejOpen = true; }}>{t('Reject')}</button>
									<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" disabled={busy} onclick={() => review(o, 'approve')}><Icon name="file-plus" class="wz-icon" />{t('Create Quote')}</button>
								{:else}<Badge tone={s[0]} text={t(s[1])} />{/if}
							</div></div></li>
					{/each}
					{#each d.inquiries as i (i.id)}
						<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{LINE[i.service_line] ?? i.service_line}{#if i.category}{' · '}{i.category}{:else if i.net_type}{' · '}{t(NET_TYPE[i.net_type] ?? i.net_type)}{/if} · {short(i.need)}</p>
							<p class="wz-lrow__meta">{i.customer_name} ({i.customer_code}) · {date(i.created_at)}{#if i.location && !(i.point_a && i.location.startsWith('Titik interkoneksi '))}{' · '}{i.location}{/if}{#if i.point_a}{' · '}{t('Point A')}: {i.point_a}{/if}{#if i.point_b}{' · '}{t('Point B')}: {i.point_b}{/if}{#if i.coords}{' · '}<a href="https://www.google.com/maps?q={i.coords.replace(/ /g, '')}" target="_blank" rel="noopener">{i.coords} · {t('Open in Maps')}</a>{/if}{#if i.target}{' · '}{t('Target Active')} {targetText(i.target)}{/if}{#if i.attachment_name}{' · '}<a href="/backend/inquiries/{i.id}/file" target="_blank" rel="noopener">1 {t('attachment')}</a>{/if}{#if i.doc_number}{' · '}{t('Quote')} <a class="code" href="/app/backend/billing/{i.quotation_id}">{i.doc_number}</a>{/if}{#if i.review_note}{' · '}{i.review_note}{/if}</p></div>
							<div class="wz-lrow__end">
								{#if i.status === 'OPEN' && (caps.sales || caps.approve)}
									<button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => { rejectInq = i; inqOpen = true; }}>{t('Reject')}</button>
									<a class="wz-btn wz-btn--primary wz-btn--sm" href="/app/backend/billing/new?customer={i.customer_id}&type=QUO&inquiry={i.id}" style="color: var(--primary-ink)"><Icon name="file-plus" class="wz-icon" />{t('Create Quote')}</a>
								{:else}<Badge tone={i.status === 'QUOTED' ? 'success' : i.status === 'REJECTED' ? 'danger' : 'warning'} text={t(i.status === 'QUOTED' ? 'Quote Prepared' : i.status === 'REJECTED' ? 'Declined' : 'Waiting')} />{/if}
							</div></div></li>
					{/each}
				</ul>
			{:else}
				<WzEmpty icon="shopping-cart" title={t('Nothing here')} text={t('Orders and service inquiries from the customer portal appear here.')} />
			{/if}
		</section>
	{/if}
</div>

<WzDialog bind:open={rejOpen} danger title={t('Reject this order?')} desc={rejectOrder ? `${rejectOrder.product_name} × ${rejectOrder.quantity} · ${rejectOrder.customer_name}` : ''} yes={t('Reject')} busy={busy} onconfirm={() => rejectOrder && review(rejectOrder, 'reject', reason)}>
	<label class="wz-field"><span class="wz-label">{t('Reason (Shown to Customer)')}</span><input placeholder={t('Example: stock is not available')} class="wz-input" bind:value={reason} maxlength="1000" required /></label>
</WzDialog>
<WzDialog bind:open={inqOpen} danger title={t('Decline this inquiry? The customer is notified.')} yes={t('Reject')} busy={busy} onconfirm={declineInquiry} />
