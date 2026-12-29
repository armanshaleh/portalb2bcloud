<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Dokumen Tagihan staf (board kanvas billing-doc)
	 * Header: kembali · nomor + lencana status · "pelanggan · tanggal" · aksi Unduh PDF.
	 * Banner revisi / diterima pelanggan. g.gmain: kiri kertas dokumen (logo, jenis, kv penerima/tanggal, tabel item, total,
	 *   catatan) + Lampiran (terima/tolak bukti, tandai lunas); kanan Tindakan (setujui/revisi, kirim, tandai lunas/terkirim,
	 *   catat persetujuan pelanggan, menu ubah/batalkan), Dokumen Layanan, Riwayat.
	 */
	import '$lib/pages/billing-doc.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, datetime, filesize } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import { docStatus } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { id: string; doc_number: string | null; doc_type: string; status: string; customer_type: string; customer_name: string; customer_code: string | null; prospect_id: string | null; service_line: string | null; issue_date: string; due_date: string | null; subtotal: number; dpp: number; vat: number; total: number; notes: string | null; revision_note: string | null; accepted_at: string | null; accepted_name: string | null; accepted_via: string | null; sent_at: string | null; paid_at: string | null; created_at: string; dp70_allowed: boolean };
	type Item = { description: string; quantity: string | number; unit_price: number; amount: number; line_kind: string };
	type Att = { id: string; kind: string; original_name: string; file_size: number; created_at: string; review_note: string | null; status: string };
	type Data = { doc: Doc; items: Item[]; attachments: Att[]; label: string; can_approve: boolean; options: string[]; approver: string; can_tax: boolean; tax: { nsfp: string; original_name: string; file_size: number; created_at: string } | null; valid_until: string | null; service_docs: [string, string, string | null, string][] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/billing/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const doc = $derived(d?.doc);
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	const KINDS: Record<string, string> = { PROOF_OF_TRANSFER: 'Proof of transfer', PPH23_CERTIFICATE: 'PPh 23 certificate', SIGNED_DOCUMENT: 'Signed & stamped scan' };
	const LK: Record<string, string> = { MRC: 'MRC', OTC: 'NRC', JASA: 'Service', PERANGKAT: 'Device' };
	const VIA: Record<string, string> = { PORTAL: 'via the portal', LINK: 'via the emailed link', STAFF: 'uploaded by staff' };
	$effect(() => {
		if (!doc || !d) return;
		const s = docStatus(doc.status);
		setHead(doc.doc_number ?? t(d.label), `${doc.customer_name} ${doc.customer_code ?? ''} · ${date(doc.issue_date)}`, { back: `${base}/backend/billing`, mobileTitle: d.label, badges: [{ tone: s[0], text: s[1] }], acts: [{ href: `/files/billing/${doc.id}/pdf`, icon: 'download', label: t('Download PDF') }] });
	});
	const kso = $derived(!!doc && doc.customer_type === 'ENT' && doc.service_line === 'NETWORK' && doc.vat === 0 && doc.subtotal > 0);
	// Partnership: PPN hanya atas instalasi.
	const partial = $derived(!!doc && doc.dpp + 1 < Math.floor((doc.subtotal * 11) / 12));
	const canCancel = $derived(!!doc && !['PAID', 'CANCELLED'].includes(doc.status));
	const canEdit = $derived(doc?.status === 'PENDING_APPROVAL');
	const approved = $derived(!!doc && !['PENDING_APPROVAL', 'REJECTED', 'CANCELLED'].includes(doc.status));
	let busy = $state(false);
	async function transition(action: string, extra: Record<string, string> = {}) {
		busy = true;
		const res = await postForm(`/backend/billing/${id}/transition`, { action, ...extra });
		busy = false;
		dlg = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	async function sendQuote() {
		busy = true;
		const res = await postForm(`/backend/billing/${id}/send-quote`, {});
		busy = false;
		dlg = '';
		const sent = (res as { page?: { link?: string; email?: string; email_sent?: boolean; email_error?: string | null; smtp_configured?: boolean } }).page;
		if (sent?.link) { quoteSent = { link: sent.link, email: sent.email ?? '', ok: !!sent.email_sent, error: sent.email_error ?? null, smtp: !!sent.smtp_configured }; sentOpen = true; }
		else toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	let quoteSent = $state<{ link: string; email: string; ok: boolean; error: string | null; smtp: boolean } | null>(null);
	let sentOpen = $state(false);
	let dlg = $state('');
	let open = $state(false);
	$effect(() => { open = !!dlg; });
	let revNote = $state('');
	let menu = $state(false);
	let rejectFor = $state('');
	let rejectNote = $state('');
	let markPaid = $state<Record<string, boolean>>({});
	async function review(a: Att, action: string) {
		busy = true;
		const body: Record<string, string> = { action };
		if (action === 'reject') body.note = rejectNote;
		if (action === 'verify' && (markPaid[a.id] ?? true) && a.kind === 'PROOF_OF_TRANSFER' && ['APPROVED', 'SENT'].includes(doc?.status ?? '')) body.mark_paid = '1';
		const res = await postForm(`/backend/billing/${id}/attachments/${a.id}/review`, body);
		busy = false;
		rejectFor = '';
		rejectNote = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	let taxOpen = $state(false);
	async function uploadTax(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postMultipart(`/backend/billing/${id}/tax-invoice`, new FormData(e.currentTarget as HTMLFormElement));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { taxOpen = false; pd.load(true); }
	}
	let accOpen = $state(false);
	async function accept(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postMultipart(`/backend/billing/${id}/accept`, new FormData(e.currentTarget as HTMLFormElement));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { accOpen = false; pd.load(true); }
	}
	const cancelCode = $derived(doc?.doc_type === 'QUO' && doc.doc_number ? doc.doc_number.slice(-4) : '');
</script>

<div class="pg-billing-doc" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 560px"></section><section class="wz-card wz-skel" style="height: 360px"></section></div>
	{:else if d && doc}
		{#if doc.status === 'REJECTED' && doc.revision_note}<WzBanner tone="danger" icon="pencil" title={t('Revision requested')}>{doc.revision_note}</WzBanner>{/if}
		{#if doc.doc_type === 'QUO' && doc.accepted_at}<WzBanner tone="success" icon="circle-check" title={t('Accepted by customer')}>{datetime(doc.accepted_at)}{#if doc.accepted_name}{' · '}{doc.accepted_name}{/if}{#if doc.accepted_via}{' · '}{t(VIA[doc.accepted_via] ?? '')}{/if}</WzBanner>{/if}
		<div class="g gmain">
			<div class="stack">
				<div class="paper">
					<div class="paper__top"><img class="paper__logo wz-logo-light" src="/static/brand/wisezone-light.png?v={session.me?.asset_v ?? ''}" alt="Wise Zone" /><img class="paper__logo wz-logo-dark" src="/static/brand/wisezone-dark.png?v={session.me?.asset_v ?? ''}" alt="Wise Zone" />
						<div><p class="code">{t(d.label).toUpperCase()}</p><p class="cap">{doc.service_line ? LINE[doc.service_line] : 'Wise Zone'} · {t(kso ? 'Internet Partnership (without DPP/PPN)' : doc.customer_type === 'ENT' ? 'with tax invoice (PPN)' : 'without tax invoice')}</p></div></div>
					<dl class="kv">
						<dt>{t(doc.doc_type === 'QUO' ? 'To' : 'Bill to')}</dt><dd>{doc.customer_name}{#if doc.customer_code}{' · '}{doc.customer_code}{:else if doc.prospect_id}{' · '}<a href="{base}/backend/sales/prospects/{doc.prospect_id}">{t('Prospect')}</a>{/if}</dd>
						<dt>{t('Issue Date')}</dt><dd>{date(doc.issue_date)}</dd>
						{#if doc.doc_type === 'QUO'}<dt>{t('Valid Until')}</dt><dd>{date(d.valid_until ?? doc.due_date)}</dd>{:else if doc.due_date}<dt>{t('Due Date')}</dt><dd>{date(doc.due_date)}</dd>{/if}
					</dl>
					<div class="wz-table-wrap"><table class="wz-table wz-lines"><thead><tr><th>{t('Description')}</th><th class="num c-qty">{t('Qty')}</th><th class="num c-price">{t('Unit Price')}</th><th class="num">{t('Amount')}</th></tr></thead>
						<tbody>{#each d.items as i, k (k)}<tr><td class="desc"><b>{i.description}</b><small>{i.quantity} × <span class="rp">{idr(i.unit_price)}</span></small><span class="cap">{t(LK[i.line_kind] ?? i.line_kind)}</span></td><td class="num c-qty">{i.quantity}</td><td class="num c-price"><span class="rp">{idr(i.unit_price)}</span></td><td class="num"><span class="rp">{idr(i.amount)}</span></td></tr>{/each}</tbody></table></div>
					<dl class="wz-totals"><dt>{t('Subtotal')}</dt><dd><span class="rp">{idr(doc.subtotal)}</span></dd>
						{#if doc.customer_type === 'ENT' && !kso}<dt>{t(partial ? 'Installation DPP (11/12)' : 'DPP (11/12)')}</dt><dd><span class="rp">{idr(doc.dpp)}</span></dd><dt>{t(partial ? 'Installation PPN 12%' : 'PPN 12%')}</dt><dd><span class="rp">{idr(doc.vat)}</span></dd>{/if}
						<dt class="grand">{t('Total')}</dt><dd class="grand"><span class="rp">{idr(doc.total)}</span></dd></dl>
					{#if doc.notes}<p class="cap" style="white-space: pre-wrap">{doc.notes}</p>{/if}
				</div>
				<section class="wz-card">
					<CardHead title={t('Attachments')} />
					{#if d.attachments.length}
						<ul class="wz-list">
							{#each d.attachments as a (a.id)}
								<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title fn-t" title={a.original_name}><a href="/files/attachment/{a.id}" target="_blank" rel="noopener">{t(KINDS[a.kind] ?? a.kind)} · {a.original_name}</a></p>
									<p class="wz-lrow__meta">{filesize(a.file_size)} · {t('uploaded')} {datetime(a.created_at)}{#if a.review_note}{' · '}<span style="color: {a.status === 'REJECTED' ? 'var(--danger)' : 'inherit'}">{a.review_note}</span>{/if}</p>
									{#if a.status === 'PENDING'}
										{#if rejectFor === a.id}<form class="row" style="margin-top: 8px; flex-wrap: nowrap" onsubmit={(e) => { e.preventDefault(); review(a, 'reject'); }}><input class="wz-input" bind:value={rejectNote} placeholder={t('Reason (shown to the customer)')} aria-label={t('Reason (shown to the customer)')} maxlength="500" required /><button class="wz-btn wz-btn--outline wz-btn--sm" type="submit" disabled={busy}>{t('Send')}</button></form>{/if}
										{#if a.kind === 'PROOF_OF_TRANSFER' && ['APPROVED', 'SENT'].includes(doc.status)}<label class="row cap" style="gap: 6px; margin-top: 6px"><input type="checkbox" checked={markPaid[a.id] ?? true} onchange={(e) => (markPaid[a.id] = (e.currentTarget as HTMLInputElement).checked)} /> {t('and mark')} {t(d.label).toLowerCase()} {t('as paid')}</label>{/if}
									{/if}</div>
									<div class="wz-lrow__end"><Badge tone={a.status === 'VERIFIED' ? 'success' : a.status === 'REJECTED' ? 'danger' : 'warning'} text={t(a.status === 'VERIFIED' ? 'Accepted' : a.status === 'REJECTED' ? 'Rejected' : 'Awaiting Review')} />
										{#if a.status === 'PENDING'}<button type="button" class="wz-btn wz-btn--ghost wz-btn--sm" onclick={() => (rejectFor = rejectFor === a.id ? '' : a.id)}>{t('Reject')}</button><button class="wz-btn wz-btn--primary wz-btn--sm" type="button" disabled={busy} onclick={() => review(a, 'verify')}><Icon name="check" class="wz-icon" />{t('Accept')}</button>{/if}</div></div></li>
							{/each}
						</ul>
					{:else}
						<WzEmpty icon="paperclip" title={t('No attachments yet.')} text={t('Payment proofs and supporting files appear here.')} />
					{/if}
				</section>
			</div>
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Actions')}>
						{#if canEdit || canCancel}<div class="wz-menu"><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" aria-label={t('More actions')} aria-expanded={menu} onclick={() => (menu = !menu)}><Icon name="dots" class="wz-icon" /></button>
							{#if menu}<div class="wz-menu__pop">
								{#if canEdit}<a class="wz-menu__row" href="{base}/backend/billing/{doc.id}/edit"><Icon name="pencil" class="wz-icon" />{t('Edit Before Approval')}</a>{/if}
								{#if canCancel}<button class="wz-menu__row wz-menu__row--danger" type="button" onclick={() => { menu = false; dlg = 'cancel'; }}><Icon name="ban" class="wz-icon" />{t('Cancel Document')}</button>{/if}
							</div>{/if}</div>{/if}
					</CardHead>
					{#if d.can_approve && ['PENDING_APPROVAL', 'REJECTED'].includes(doc.status)}
						<div class="row-end">{#if doc.status === 'PENDING_APPROVAL'}<button type="button" class="wz-btn wz-btn--outline" onclick={() => (dlg = 'revise')}>{t('Request Revision')}</button>{/if}<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => transition('approve')}><Icon name="check" class="wz-icon" />{t('Approve')}</button></div>
					{:else if doc.status === 'PENDING_APPROVAL'}<p class="muted">{t('Waiting for approval by')} {t(d.approver)} — {t('cannot be sent yet.')}</p>{/if}
					{#if doc.status === 'REJECTED'}<div class="row-end"><a class="wz-btn wz-btn--primary" href="{base}/backend/billing/{doc.id}/edit" style="color: var(--primary-ink)"><Icon name="pencil" class="wz-icon" />{t('Revise per Note')}</a></div>{/if}
					{#if doc.doc_type === 'QUO'}
						{#if ['APPROVED', 'SENT'].includes(doc.status) && !doc.accepted_at}<div class="row-end"><button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => (doc.sent_at ? (dlg = 'resend') : sendQuote())}><Icon name="send" class="wz-icon" />{t(doc.sent_at ? 'Send Again by Email' : 'Send by Email')}</button></div>{/if}
					{:else}
						<div class="row-end">
							{#if ['APPROVED', 'SENT'].includes(doc.status)}<button class="wz-btn wz-btn--outline" type="button" onclick={() => (dlg = 'paid')}>{t('Mark as Paid')}</button>{/if}
							{#if doc.status === 'APPROVED'}<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => transition('send')}>{t('Mark as Sent')}</button>{/if}
						</div>
					{/if}
					{#if doc.doc_type === 'QUO' && ['APPROVED', 'SENT'].includes(doc.status) && !doc.accepted_at}
						{#if !accOpen}<button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" style="width: max-content" onclick={() => (accOpen = true)}><Icon name="upload" class="wz-icon" />{t("Record the Customer's Approval")}</button>
						{:else}
							<form class="stack" onsubmit={accept}>
								{#if d.options.length > 1}
									<label class="wz-field"><span class="wz-label">{t('Payment Method')}</span><select class="wz-input" name="payment_terms" required><option value="FULL">{t('Full payment up front')}</option>{#if d.options.includes('STAGED')}<option value="STAGED">{t('Project instalments 50% · 30% · 20%')}</option>{/if}{#if d.options.includes('DP70')}<option value="DP70">{t('Down payment 70% + 30% on delivery (our courier)')}</option>{/if}</select></label>
								{/if}
								<label class="wz-field"><span class="wz-label">{t('Preferred Installation Date')}</span><input class="wz-input" type="date" name="install_date" /></label>
								{#if d.items.some((i) => i.line_kind === 'MRC')}
									<label class="wz-field"><span class="wz-label">{t('Billing Period')}</span><select class="wz-input" name="bill_period"><option value="MONTHLY">{t('Every month')}</option><option value="QUARTERLY">{t('Every 3 months')}</option></select></label>
								{/if}
								<label class="wz-field"><span class="wz-label">{t('Name of the Person Approving')}</span><input placeholder="John Doe" class="wz-input" name="name" minlength="2" maxlength="120" required /></label>
								<label class="wz-field"><span class="wz-label">{t(doc.customer_type === 'ENT' ? 'Signed & Stamped Quotation' : 'Proof of Approval (Optional)')}</span><input type="file" name="file" accept=".pdf,.jpg,.jpeg,.png" required={doc.customer_type === 'ENT'} /></label>
								<p class="wz-hint">{t('Upload the copy the customer signed (logged in the audit trail). For a prospect, the registration invitation is emailed automatically.')}</p>
								<div class="row-end"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (accOpen = false)}>{t('Cancel')}</button><button class="wz-btn wz-btn--outline wz-btn--sm" type="submit" disabled={busy}>{t('Save Approval')}</button></div>
							</form>
						{/if}
					{/if}
					{#if ['PAID', 'CANCELLED'].includes(doc.status)}<p class="muted">{t('No further actions.')}</p>{/if}
				</section>
				{#if d.tax || d.can_tax}
					<section class="wz-card">
						<CardHead title={t('Tax Invoice')} />
						{#if d.tax}
							<ul class="wz-list"><li><a class="wz-lrow" href="/files/tax-invoice/{doc.id}" target="_blank" rel="noopener"><div style="min-width: 0"><p class="wz-lrow__title code">{d.tax.nsfp}</p><p class="wz-lrow__meta">{filesize(d.tax.file_size)} · {datetime(d.tax.created_at)}</p></div><div class="wz-lrow__end"><Icon name="download" class="wz-icon" /></div></a></li></ul>
						{/if}
						{#if d.can_tax}
							{#if d.tax && !taxOpen}<button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" style="width: max-content" onclick={() => (taxOpen = true)}><Icon name="upload" class="wz-icon" />{t('Replace and Send Again')}</button>
							{:else}
								<form class="stack" onsubmit={uploadTax}>
									<label class="wz-field"><span class="wz-label">{t('Tax Invoice Serial Number')}</span><input placeholder="010.000-26.00000001" class="wz-input" name="nsfp" maxlength="40" required /></label>
									<label class="wz-field"><span class="wz-label">{t('Tax Invoice (PDF)')}</span><input type="file" name="file" accept=".pdf" required /></label>
									<p class="wz-hint">{t('Emailed to the customer from finance with the PDF attached.')}</p>
									<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Upload and Send')}</button></div>
								</form>
							{/if}
						{/if}
					</section>
				{/if}
				{#if d.service_docs.length}
					<section class="wz-card">
						<CardHead title={t('Service Documents')} />
						<ul class="wz-list">{#each d.service_docs as sd (sd[0])}{@const s = docStatus(sd[3])}<li><a class="wz-lrow" href="/app/backend/docs/{sd[0]}"><div style="min-width: 0"><p class="wz-lrow__title code">{sd[2]}</p></div><div class="wz-lrow__end"><Badge tone={s[0]} text={t(s[1])} /></div></a></li>{/each}</ul>
					</section>
				{/if}
				<section class="wz-card">
					<CardHead title={t('History')} />
					<div class="tl">
						<div class="tl__step"><span class="tl__dot"><Icon name="check" class="wz-icon" /></span><div><p class="tl__t">{t('Created')}</p><p class="cap">{datetime(doc.created_at)}</p></div></div>
						<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!approved}><Icon name={approved ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t('Approval')}</p><p class="cap">{t(approved ? 'Approved' : doc.status === 'REJECTED' ? 'Needs Revision' : doc.status === 'CANCELLED' ? 'Cancelled' : 'Pending Approval')}</p></div></div>
						<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!doc.sent_at}><Icon name={doc.sent_at ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t('Sent to Customer')}</p><p class="cap">{doc.sent_at ? datetime(doc.sent_at) : '—'}</p></div></div>
						{#if doc.doc_type === 'QUO'}<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!doc.accepted_at}><Icon name={doc.accepted_at ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t('Accepted')}</p><p class="cap">{doc.accepted_at ? datetime(doc.accepted_at) : '—'}</p></div></div>
						{:else}<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!doc.paid_at}><Icon name={doc.paid_at ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{t('Paid')}</p><p class="cap">{doc.paid_at ? datetime(doc.paid_at) : '—'}</p></div></div>{/if}
					</div>
				</section>
			</div>
		</div>
	{/if}
</div>

{#if dlg === 'cancel'}
	<WzDialog bind:open onclose={() => (dlg = '')} danger title={cancelCode ? `${t('Cancel quotation')} ${doc?.doc_number}?` : t('Cancel this document? This cannot be undone.')} desc={cancelCode ? t('Cancel this document? This cannot be undone.') : ''} code={cancelCode} yes={t(cancelCode ? 'Cancel Quotation' : 'Cancel Document')} busy={busy} onconfirm={(typed) => transition('cancel', { confirm: typed })} />
{:else if dlg === 'revise'}
	<WzDialog bind:open onclose={() => (dlg = '')} title={t('Request Revision')} yes={t('Send')} busy={busy} onconfirm={() => transition('reject', { note: revNote })}>
		<label class="wz-field"><span class="wz-label">{t('What needs to change?')}</span><textarea class="wz-input" rows="2" bind:value={revNote} placeholder={t('Sent to the creator with the document')} maxlength="1000" required></textarea></label>
	</WzDialog>
{:else if dlg === 'paid'}
	<WzDialog bind:open onclose={() => (dlg = '')} icon="check" title={t('Mark this invoice as paid?')} yes={t('Mark as Paid')} busy={busy} onconfirm={() => transition('mark_paid')} />
{:else if dlg === 'resend'}
	<WzDialog bind:open onclose={() => (dlg = '')} icon="send" title={t('Send again? The previous link stops working.')} yes={t('Send Again by Email')} busy={busy} onconfirm={sendQuote} />
{/if}

<WzDialog bind:open={sentOpen} wide icon="send" title="{t('Quotation Sent to')} {quoteSent?.email ?? ''}" desc={t('With this private link the customer can view, download and accept the quotation. Sending again replaces the link.')} yes={t('Done')} onconfirm={() => (sentOpen = false)}>
	{#if quoteSent}
		{#if quoteSent.ok}<WzBanner tone="success" icon="circle-check">{t('The quotation PDF and the approval link are queued and will be emailed to')} <b>{quoteSent.email}</b> {t('in a moment (Settings → Email queue).')}</WzBanner>
		{:else if quoteSent.error}<WzBanner tone="danger" icon="alert-triangle">{t('The email could not be sent:')} {quoteSent.error}. {t('Copy the link below and send it manually.')}</WzBanner>
		{:else if !quoteSent.smtp}<WzBanner tone="info" icon="info-circle">{t('Email is not configured (SMTP), so copy the link below and send it manually.')}</WzBanner>{/if}
		<div class="row" style="flex-wrap: nowrap"><input class="wz-input" readonly value={quoteSent.link} style="font-family: ui-monospace, monospace; font-size: 12.5px" /><button class="wz-btn wz-btn--outline" type="button" onclick={() => { navigator.clipboard?.writeText(quoteSent?.link ?? ''); toast(t('Copied'), 'success'); }}><Icon name="copy" class="wz-icon" />{t('Copy')}</button></div>
	{/if}
</WzDialog>
