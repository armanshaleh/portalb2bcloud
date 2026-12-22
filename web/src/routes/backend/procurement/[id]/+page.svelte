<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail PO (board kanvas po)
	 * Header: kembali · nomor PO + lencana status · "vendor" · aksi PDF.
	 * Draf: banner revisi (bila ada) + kartu isian PO (sama dengan PO Baru) + zona Batalkan PO.
	 * Lainnya: g.gmain — kiri kartu PO (kv vendor/tanggal/pembayaran/SPH/layanan, tabel item, total) + Berkas; kanan Langkah
	 *   (timeline) + Langkah Berikutnya (setujui/revisi, kirim ke vendor, konfirmasi, terima, faktur vendor, bayar).
	 */
	import '$lib/pages/po.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { poStatus } from '$lib/staff';
	import { poBody, PO_KEYS, type PoLine } from '$lib/po';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import MoneyInput from '$lib/wz/MoneyInput.svelte';
	import PoFields from '$lib/wz/PoFields.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Po = Record<string, any> & { id: string; status: string; po_number: string | null; vendor_id: string; vendor_name: string; vendor_email: string | null; total: number; subtotal: number; vat: number; with_vat: boolean; vendor_invoice_amount: number | null };
	type Item = { description: string; quantity: string | number; unit_price: number; amount: number; cost_class: string; monthly: boolean; item_kind: string; unit: string };
	type F = { id: string; kind: string; original_name: string; created_at: string; uploaded_by_name: string | null };
	type Data = { po: Po; items: Item[]; files: F[]; can_approve: boolean; approver: string; mismatch: boolean; vendors: { id: string; vendor_code: string; name: string }[]; quotes: { id: string; label: string }[]; services: { id: string; label: string }[] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/procurement/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const po = $derived(d?.po);
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	const FILE_KIND: Record<string, string> = { CONFIRMATION: 'Vendor confirmation', RECEIPT: 'Receipt / BAST vendor', VENDOR_INVOICE: 'Vendor invoice', PAYMENT: 'Payment proof' };
	$effect(() => {
		if (!po) return;
		const s = poStatus(po.status);
		setHead(po.po_number ?? t('Draft'), po.vendor_name, { back: `${base}/backend/procurement`, mobileTitle: 'Purchase Order', badges: [{ tone: s[0], text: s[1] }], acts: [{ href: `/files/po/${po.id}/pdf`, icon: 'download', label: 'PDF' }] });
	});
	let f = $state<Record<string, string>>({});
	let lines = $state<PoLine[]>([]);
	let init = '';
	$effect(() => {
		if (!d || !po || init === po.id + po.status) return;
		init = po.id + po.status;
		f = Object.fromEntries(PO_KEYS.map((k) => [k, k === 'with_vat' ? (po.with_vat ? '1' : '') : po[k] != null ? String(po[k]) : '']));
		lines = d.items.length ? d.items.map((i) => ({ class: i.cost_class, kind: i.item_kind, desc: i.description, qty: String(i.quantity), unit: i.unit, price: String(i.unit_price), monthly: i.monthly ? '1' : '0' })) : [{ class: 'OPEX', kind: 'GOODS', desc: '', qty: '1', unit: 'pcs', price: '', monthly: '0' }];
	});
	let busy = $state(false);
	let formEl: HTMLFormElement | undefined = $state();
	async function saveDraft(submit: boolean) {
		if (!formEl?.reportValidity()) return;
		busy = true;
		const res = await postForm(`/backend/procurement/${id}`, poBody(f, lines, submit));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	async function act(path: string, body: Record<string, string> = {}) {
		busy = true;
		const res = await postForm(`/backend/procurement/${id}${path}`, body);
		busy = false;
		cancelOpen = false;
		revOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	async function step(e: SubmitEvent, path: string) {
		e.preventDefault();
		busy = true;
		const res = await postMultipart(`/backend/procurement/${id}${path}`, new FormData(e.currentTarget as HTMLFormElement));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	let cancelOpen = $state(false);
	let revOpen = $state(false);
	let revNote = $state('');
	let menu = $state(false);
	let inv = $state('');
	let paid = $state('');
	$effect(() => { if (po) { inv = String(po.total); paid = String(po.vendor_invoice_amount ?? po.total); } });
	type Step = [boolean, string, string];
	const steps = $derived<Step[]>(po ? [
		[!!po.approved_at, 'Approved', `${po.approved_at ? datetime(po.approved_at) : ''}${po.approved_name ? ` · ${po.approved_name}` : ''}`],
		[!!po.sent_at, 'Sent to Vendor', po.sent_at ? datetime(po.sent_at) : ''],
		[!!po.confirmed_at, 'Confirmed by Vendor', po.confirmed_at ? datetime(po.confirmed_at) : ''],
		[!!po.received_at, 'Received', `${po.received_at ? datetime(po.received_at) : ''}${po.received_note ? ` · ${po.received_note}` : ''}`]
	] : []);
</script>

<div class="pg-po" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 480px"></section><section class="wz-card wz-skel" style="height: 360px"></section></div>
	{:else if d && po}
		{#if po.revision_note && po.status === 'DRAFT'}<WzBanner tone="danger" title={t('Please correct:')}>{po.revision_note}</WzBanner>{/if}
		{#if po.status === 'DRAFT'}
			<form class="wz-card sectioned" bind:this={formEl} onsubmit={(e) => { e.preventDefault(); saveDraft(true); }}>
				<CardHead title={t('Purchase Order')} sub={po.po_number ?? t('Draft')} />
				<PoFields vendors={d.vendors} quotes={d.quotes} services={d.services} bind:f bind:lines />
				<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => saveDraft(false)}>{t('Save Draft')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button></div>
			</form>
			<div class="wz-danger"><span class="wz-danger__label"></span><button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => (cancelOpen = true)}><Icon name="ban" class="wz-icon" />{t('Cancel Purchase Order')}</button></div>
		{:else}
			<div class="g gmain"><div class="stack">
				<div class="wz-card">
					<CardHead title={t('Purchase Order')} sub={po.po_number ?? t('Draft')}>{#if po.service_line}<Badge tone="info" text={LINE[po.service_line] ?? po.service_line} />{/if}</CardHead>
					<dl class="kv">
						<dt>{t('Vendor')}</dt><dd><a href="{base}/backend/procurement/vendors/{po.vendor_id}">{po.vendor_name}</a>{#if po.attn} · Attn {po.attn}{/if}</dd>
						<dt>{t('Order Date')}</dt><dd>{date(po.order_date)}</dd>
						<dt>{t('Time of Delivery')}</dt><dd>{po.delivery_date ? date(po.delivery_date) : '—'}</dd>
						<dt>{t('Payment')}</dt><dd>{po.payment_terms || '—'}</dd>
						{#if po.quotation_number}<dt>{t('Customer Quotation')}</dt><dd><a class="code" href="/backend/billing/{po.quotation_id}" data-sveltekit-reload>{po.quotation_number}</a></dd>{/if}
						{#if po.service_name}<dt>{t('Customer Service')}</dt><dd><a href="/backend/services/{po.service_id}" data-sveltekit-reload>{po.service_name}</a></dd>{/if}
					</dl>
					<div class="wz-table-wrap"><table class="wz-table wz-lines">
						<thead><tr><th>{t('Type')}</th><th>{t('Description')}</th><th class="num c-qty">{t('Qty')}</th><th class="num c-price">{t('Unit Price')}</th><th class="num">{t('Amount')}</th></tr></thead>
						<tbody>{#each d.items as i, k (k)}<tr><td style="white-space: nowrap; font-size: 12.5px">{i.cost_class}{#if i.monthly} <span class="muted">· {t('monthly')}</span>{/if}</td><td class="desc"><b>{i.description}</b><small>{i.quantity} {i.unit} × {idr(i.unit_price)}</small></td><td class="num c-qty">{i.quantity} {i.unit}</td><td class="num c-price">{idr(i.unit_price)}</td><td class="num">{idr(i.amount)}</td></tr>{/each}</tbody>
					</table></div>
					<dl class="wz-totals"><dt>{t('Subtotal')}</dt><dd><span class="rp">{idr(po.subtotal)}</span></dd>
						{#if po.with_vat}<dt>{t('PPN 12% (DPP 11/12)')}</dt><dd><span class="rp">{idr(po.vat)}</span></dd>{/if}
						<dt class="grand">{t('Total')}</dt><dd class="grand"><span class="rp">{idr(po.total)}</span></dd></dl>
				</div>
				<section class="wz-card">
					<CardHead title={t('Files')} sub="{d.files.length} {t('files')}" />
					{#if d.files.length}
						<ul class="wz-list">{#each d.files as x (x.id)}<li><a class="wz-lrow" href="/files/po/{po.id}/f/{x.id}" target="_blank" rel="noopener"><div style="min-width: 0"><p class="wz-lrow__title">{x.original_name}</p><p class="wz-lrow__meta">{t(FILE_KIND[x.kind] ?? x.kind)} · {date(x.created_at)}{#if x.uploaded_by_name} · {x.uploaded_by_name}{/if}</p></div><div class="wz-lrow__end"><Icon name="download" class="wz-icon" /></div></a></li>{/each}</ul>
					{:else}<p class="muted">{t('No files yet.')}</p>{/if}
				</section>
			</div><div class="stack">
				<section class="wz-card">
					<CardHead title={t('Steps')} />
					<div class="tl">
						{#each steps as [done, title, cap] (title)}
							<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!done}><Icon name={done ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t(title)}</p><p class="cap">{done ? cap : '—'}</p></div></div>
						{/each}
						<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!po.vendor_invoice_no}><Icon name={po.vendor_invoice_no ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t('Vendor Invoice')}</p><p class="cap">{#if po.vendor_invoice_no}{po.vendor_invoice_no} · <span class="rp">{idr(po.vendor_invoice_amount)}</span>{#if d.mismatch} <Badge tone="warning" text={t('Differs from PO')} />{/if}{#if po.invoice_match_note} · {po.invoice_match_note}{/if}{:else}—{/if}</p></div></div>
						<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!po.paid_at}><Icon name={po.paid_at ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t('Paid')}</p><p class="cap">{po.paid_at ? `${date(po.paid_at)}${po.paid_ref ? ` · ${po.paid_ref}` : ''}` : '—'}</p></div></div>
					</div>
				</section>
				<div class="wz-card">
					<CardHead title={t('Next Step')}>
						{#if !['PAID', 'CANCELLED'].includes(po.status)}<div class="wz-menu"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" aria-label={t('More actions')} aria-expanded={menu} onclick={() => (menu = !menu)}><Icon name="dots" class="wz-icon" /></button>{#if menu}<div class="wz-menu__pop"><button class="wz-menu__row wz-menu__row--danger" type="button" onclick={() => { menu = false; cancelOpen = true; }}><Icon name="ban" class="wz-icon" />{t('Cancel Purchase Order')}</button></div>{/if}</div>{/if}
					</CardHead>
					{#if po.status === 'PENDING_APPROVAL'}
						{#if d.can_approve}
							<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" onclick={() => (revOpen = true)}><Icon name="pencil" class="wz-icon" />{t('Request Revision')}</button><button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => act('/review', { action: 'approve' })}><Icon name="check" class="wz-icon" />{t('Approve')}</button></div>
						{:else}<p class="cap">{t('Waiting for approval by')} {t(d.approver)}.</p>{/if}
					{:else if po.status === 'APPROVED' || po.status === 'SENT'}
						<div class="stack-s"><button class="wz-btn {po.status === 'SENT' ? 'wz-btn--outline' : 'wz-btn--primary'}" type="button" disabled={busy} onclick={() => act('/send')}><Icon name="send" class="wz-icon" />{t(po.vendor_email ? 'Email PDF to Vendor' : 'Mark as Sent')}</button><p class="wz-hint">{po.vendor_email || t('The vendor has no email address; send the PDF yourself.')}</p></div>
						{#if po.status === 'SENT'}
							<form class="stack-s" onsubmit={(e) => step(e, '/step/confirm')}><label class="wz-field"><span class="wz-label">{t('Vendor Confirmation (Optional)')}</span><input type="file" name="file" accept=".pdf,.jpg,.jpeg,.png" /></label><div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Vendor Confirmed')}</button></div></form>
						{/if}
					{:else if po.status === 'CONFIRMED'}
						<form class="stack-s" onsubmit={(e) => step(e, '/step/receive')}>
							<label class="wz-field"><span class="wz-label">{t('Receipt / BAST Vendor (Optional)')}</span><input type="file" name="file" accept=".pdf,.jpg,.jpeg,.png" /></label>
							<label class="wz-field"><span class="wz-label">{t('Note')}</span><input class="wz-input" name="note" maxlength="1000" placeholder={t('e.g. received complete, SN …')} /></label>
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Goods / Service Received')}</button></div>
						</form>
					{:else if po.status === 'RECEIVED'}
						<form class="stack-s" onsubmit={(e) => step(e, '/step/invoice')}>
							<label class="wz-field"><span class="wz-label">{t('Vendor Invoice Number')}</span><input class="wz-input" name="invoice_no" maxlength="80" required /></label>
							<label class="wz-field"><span class="wz-label">{t('Invoice Date')}</span><input class="wz-input" type="date" name="invoice_date" required /></label>
							<label class="wz-field"><span class="wz-label">{t('Invoice Amount')}</span><MoneyInput name="amount" bind:value={inv} required /><p class="wz-hint">{t('PO total')}: {idr(po.total)}</p></label>
							<label class="wz-field"><span class="wz-label">{t('Invoice Copy')}</span><input type="file" name="file" accept=".pdf,.jpg,.jpeg,.png" required /></label>
							<label class="wz-field"><span class="wz-label">{t('Explanation If the Amount Differs (Optional)')}</span><input class="wz-input" name="match_note" maxlength="1000" /></label>
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="file-invoice" class="wz-icon" />{t('Record Vendor Invoice')}</button></div>
						</form>
					{:else if po.status === 'BILLED'}
						<form class="stack-s" onsubmit={(e) => step(e, '/step/pay')}>
							<label class="wz-field"><span class="wz-label">{t('Payment Date')}</span><input class="wz-input" type="date" name="paid_at" required /></label>
							<label class="wz-field"><span class="wz-label">{t('Amount Paid')}</span><MoneyInput name="amount" bind:value={paid} required /></label>
							<label class="wz-field"><span class="wz-label">{t('Reference')}</span><input class="wz-input" name="reference" maxlength="120" placeholder={t('Transfer reference')} /></label>
							<label class="wz-field"><span class="wz-label">{t('Payment Proof (Optional)')}</span><input type="file" name="file" accept=".pdf,.jpg,.jpeg,.png" /></label>
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="credit-card" class="wz-icon" />{t('Record Payment')}</button></div>
						</form>
					{:else if po.status === 'PAID'}<p class="cap">{t('Completed.')}</p>
					{:else}<p class="cap">{t('Cancelled.')}</p>{/if}
				</div>
			</div></div>
		{/if}
	{/if}
</div>

<WzDialog bind:open={cancelOpen} danger title={t('Cancel this purchase order?')} yes={t('Cancel Purchase Order')} busy={busy} onconfirm={() => act('/cancel')} />
<WzDialog bind:open={revOpen} title={t('Request Revision')} desc={t('What needs to change?')} yes={t('Send')} busy={busy} onconfirm={() => act('/review', { action: 'reject', note: revNote })}>
	<label class="wz-field"><span class="wz-label">{t('What must be corrected')}</span><input class="wz-input" bind:value={revNote} maxlength="1000" required /></label>
</WzDialog>
