<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Faktur / Penawaran pelanggan (board kanvas c-invoice, c-sph)
	 * Header: kembali · nomor + lencana (+ lini untuk penawaran) · subjudul tanggal; ikon Unduh PDF & Cetak di kanan.
	 * Desktop: g.gmain 2 kolom: kiri kertas dokumen (logo, judul, Ditagihkan Kepada + tanggal, tabel baris, total),
	 *   kanan Pembayaran + Kirim Bukti Bayar (faktur) atau Setujui Penawaran (penawaran terkirim). Tablet/HP: 1 kolom.
	 * Teks panjang: deskripsi baris membungkus; nominal nowrap rata kanan sejajar kolom Jumlah; tabel penawaran Managed
	 *   menumpuk di HP (wz-table--stack).
	 */
	import '$lib/pages/c-invoice.css';
	import '$lib/pages/c-sph.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date, datetime, filesize } from '$lib/format';
	import { postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { billBadge, KIND, todayWib } from '$lib/billing';
	import { LINE } from '$lib/svc';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { id: string; doc_type: string; doc_number: string; status: string; issue_date: string; due_date: string | null; subtotal: number; dpp: number; vat: number; stamp_duty: number; total: number; customer_name: string; customer_code: string | null; customer_type: string; service_line: string | null; accepted_at: string | null; accepted_name: string | null; dp70_allowed: boolean; notes: string | null; paid_at: string | null };
	type Item = { description: string; quantity: string | number; unit_price: number; amount: number; line_kind: string };
	type Att = { id: string; kind: string; original_name: string; file_size: number; status: string; review_note: string | null; created_at: string };
	type Data = { doc: Doc; items: Item[]; attachments: Att[]; can_upload: boolean; payment: string[]; has_work: boolean; options: string[]; me_name: string | null; tax: { nsfp: string; file_size: number; created_at: string } | null };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/user/billing/${id}`);
	const today = todayWib();
	async function load(silent = false) {
		await pd.load(silent);
	}
	// Header ikut bahasa (t() reaktif terhadap tabel terjemahan yang dimuat belakangan).
	$effect(() => {
		const x = pd.data?.doc;
		if (!x) return;
		const [tone, text] = billBadge(x, today);
		const quo = x.doc_type === 'QUO';
		const badges = [{ tone, text }];
		if (quo && x.service_line) badges.push({ tone: 'neutral', text: LINE[x.service_line] });
		setHead(x.doc_number, quo ? `${t('Price Quotation')} · ${t('valid until')} ${date(x.due_date)}` : `${t('Issued')} ${date(x.issue_date)}${x.due_date ? ' · ' + t('due') + ' ' + date(x.due_date) : ''}`, {
			back: `${base}/user/billing`, mobileTitle: quo ? 'Quotation Details' : 'Invoice Details', badges,
			acts: [{ href: `/files/billing/${x.id}/pdf`, icon: 'download', label: t('Download PDF') }, ...(quo ? [] : [{ href: `/files/billing/${x.id}/pdf`, icon: 'printer', label: t('Print') }])]
		});
	});
	onMount(() => load());
	const d = $derived(pd.data);
	const doc = $derived(d?.doc);
	const quo = $derived(doc?.doc_type === 'QUO');
	const project = $derived(quo && doc?.service_line === 'MANAGED' && !d?.items.some((i) => i.line_kind === 'MRC'));
	const ent = $derived(doc?.customer_type === 'ENT');
	const qty = (q: string | number) => Number(q).toLocaleString('id-ID');

	// Bukti bayar
	let proof: HTMLInputElement | undefined = $state();
	let proofName = $state('');
	let uploading = $state(false);
	async function upload(e: SubmitEvent) {
		e.preventDefault();
		if (!proof?.files?.length) return toast(t('Choose a file first.'), 'error');
		const fd = new FormData(e.currentTarget as HTMLFormElement);
		uploading = true;
		const res = await postMultipart(`/user/billing/${id}/attachments`, fd);
		uploading = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { proofName = ''; (e.currentTarget as HTMLFormElement).reset(); load(true); }
	}
	const attTone = (s: string) => (s === 'VERIFIED' ? 'success' : s === 'REJECTED' ? 'danger' : 'warning');
	const attText = (s: string) => t(s === 'VERIFIED' ? 'Verified' : s === 'REJECTED' ? 'Rejected' : 'Under review');

	// Setujui penawaran
	let terms = $state('FULL');
	let accName = $state('');
	let agree = $state(false);
	let scan: HTMLInputElement | undefined = $state();
	let scanName = $state('');
	let accepting = $state(false);
	let installDate = $state('');
	let billPeriod = $state('MONTHLY');
	const monthly = $derived(!!d?.items.some((i) => i.line_kind === 'MRC'));
	$effect(() => { if (d && !accName) accName = d.me_name ?? ''; });
	async function accept(e: SubmitEvent) {
		e.preventDefault();
		const fd = new FormData();
		fd.set('name', accName);
		fd.set('payment_terms', terms);
		fd.set('install_date', installDate);
		if (monthly) fd.set('bill_period', billPeriod);
		if (ent && scan?.files?.[0]) fd.set('file', scan.files[0]);
		if (!ent && agree) fd.set('agree', '1');
		accepting = true;
		const res = await postMultipart(`/user/billing/${id}/accept`, fd);
		accepting = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) load(true);
	}
	const options = $derived.by(() => {
		if (!doc) return [];
		const o = [{ v: 'FULL', b: t('Paid in full'), c: `${t('before work starts')}`, rp: doc.total }];
		if (d?.options?.includes('STAGED')) o.push({ v: 'STAGED', b: t('Instalments 50 · 30 · 20'), c: t('DP 50% · 30% at the work order · 20% after SHC'), rp: 0 });
		if (d?.options?.includes('DP70')) o.push({ v: 'DP70', b: t('DP 70% + 30%'), c: t('70% up front · 30% when the goods are shipped'), rp: 0 });
		return o;
	});
</script>

<div class="pg-c-invoice pg-c-sph" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 420px"></section>
	{:else if d && doc}
		{#if quo && doc.accepted_at}
			<WzBanner tone="success" title={t('Quotation accepted')}>{datetime(doc.accepted_at)}{doc.accepted_name ? ` · ${doc.accepted_name}` : ''}</WzBanner>
		{/if}
		<div class="g gmain">
			<div class="stack">
				<div class="paper">
					<div class="paper__top">
						<img class="paper__logo wz-logo-light" src="/static/brand/wisezone-light.png" alt="Wise Zone" /><img class="paper__logo wz-logo-dark" src="/static/brand/wisezone-dark.png" alt="Wise Zone" />
						{#if quo}<p class="code">{t('PRICE QUOTATION')}</p>
						{:else}<div style="text-align: right"><p class="code">{doc.status === 'PAID' ? t('PAID INVOICE') : t('INVOICE')}</p><p class="cap">{ent ? t('With tax invoice (VAT)') : t('Without tax invoice')}</p></div>{/if}
					</div>
					{#if !quo}
						<div style="display: grid; grid-template-columns: minmax(0,1fr) auto auto; column-gap: 12px; align-items: baseline">
							<p style="margin: 0; font-size: 12px; color: var(--ink-3)">{t('Billed To')}</p><span style="font-size: 13px; color: var(--ink-3); padding-left: 12px">{t('Issue Date')}</span><b style="font-size: 13px; font-weight: 600; text-align: right">{date(doc.issue_date)}</b>
							<p style="margin: 4px 0 0; font-size: 14px; font-weight: 650">{doc.customer_name}</p><span style="font-size: 13px; color: var(--ink-3); padding-left: 12px">{doc.status === 'PAID' ? t('Paid') : t('Due Date')}</span><b style="font-size: 13px; font-weight: 600; text-align: right">{doc.status === 'PAID' ? date(doc.paid_at) : date(doc.due_date)}</b>
							<p style="margin: 2px 0 0; font-size: 12.5px; color: var(--ink-2); grid-column: 1 / -1">{doc.customer_code ?? ''}</p>
						</div>
					{/if}
					{#if project}
						<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
							<thead><tr><th>{t('Type')}</th><th>{t('Description')}</th><th class="num">{t('Qty')}</th><th class="num">{t('Amount')}</th></tr></thead>
							<tbody>{#each d.items as it, i (i)}<tr><td data-label={t('Type')}>{t(KIND[it.line_kind] ?? it.line_kind)}</td><td data-label={t('Description')}>{it.description}</td><td data-label={t('Qty')} class="num">{qty(it.quantity)}</td><td data-label={t('Amount')} class="num"><Rp v={it.amount} /></td></tr>{/each}</tbody>
						</table></div>
						<dl class="wz-totals"><dt class="grand">{t('Project Value')}</dt><dd class="grand"><Rp v={doc.total} /></dd></dl>
					{:else}
						<div class="wz-table-wrap"><table class="wz-table wz-lines">
							<thead><tr><th>{t('Description')}</th><th class="num c-qty">{t('Qty')}</th><th class="num c-price">{t('Unit Price')}</th><th class="num">{t('Amount')}</th></tr></thead>
							<tbody>{#each d.items as it, i (i)}<tr><td class="desc"><b>{it.description}</b><small>{qty(it.quantity)} × <Rp v={it.unit_price} /></small><span class="cap">{t(KIND[it.line_kind] ?? it.line_kind)}</span></td><td class="num c-qty">{qty(it.quantity)}</td><td class="num c-price"><Rp v={it.unit_price} /></td><td class="num"><Rp v={it.amount} /></td></tr>{/each}</tbody>
						</table></div>
						<dl class="wz-totals">
							<dt>{t('Subtotal')}</dt><dd><Rp v={doc.subtotal} /></dd>
							{#if doc.vat > 0}<dt>{t(doc.dpp + 1 < Math.floor((doc.subtotal * 11) / 12) ? 'Installation DPP (11/12)' : 'DPP (11/12)')}</dt><dd><Rp v={doc.dpp} /></dd><dt>{t(doc.dpp + 1 < Math.floor((doc.subtotal * 11) / 12) ? 'Installation PPN 12%' : 'PPN 12%')}</dt><dd><Rp v={doc.vat} /></dd>{/if}
							{#if doc.stamp_duty > 0}<dt>{t('Stamp duty')}</dt><dd><Rp v={doc.stamp_duty} /></dd>{/if}
							<dt class="grand">{t('Total')}</dt><dd class="grand"><Rp v={doc.total} /></dd>
						</dl>
					{/if}
				</div>
			</div>
			<div class="stack">
				{#if quo}
					{#if doc.status === 'SENT' && !doc.accepted_at}
						<section class="wz-card">
							<CardHead title={t('Accept Price Quotation')} sub={project ? t('Choose how to pay, then accept') : t('Check the quotation, then accept')} />
							<form class="stack" onsubmit={accept}>
								<dl class="kv kv-r" style="grid-template-columns: auto minmax(0, 1fr)">
									<dt>{project ? t('Project Value') : t('Total')}</dt><dd><Rp v={doc.total} /></dd>
									{#if project}<dt>{t('Type')}</dt><dd>{d.has_work ? t('Devices + installation') : t('Devices only')}</dd>{/if}
									<dt>{t('Valid Until')}</dt><dd>{date(doc.due_date)}</dd>
								</dl>
								{#if options.length > 1}
									<div class="wz-field">
										<span class="wz-label">{t('Payment of the Project Value')}</span>
										<div style="display: flex; flex-direction: column; gap: 8px" role="radiogroup">
											{#each options as o (o.v)}
												<label style="display: flex; gap: 10px; align-items: center; padding: 10px 12px; border-radius: 12px; border: 1px solid {terms === o.v ? 'var(--primary)' : 'var(--line)'}; background: {terms === o.v ? 'var(--primary-soft)' : 'transparent'}">
													<input type="radio" name="np" value={o.v} bind:group={terms} style="margin: 0; flex: none" />
													<span style="min-width: 0"><b style="display: block; font-size: 13.5px">{o.b}</b><span class="cap">{#if o.rp}<Rp v={o.rp} />&nbsp;{/if}{o.c}</span></span>
												</label>
											{/each}
										</div>
									</div>
								{/if}
								<label class="wz-field"><span class="wz-label">{t('Preferred Installation Date')}</span><input class="wz-input" type="date" min={today} bind:value={installDate} required /></label>
								{#if monthly}
									<label class="wz-field"><span class="wz-label">{t('Billing Period')}</span><select class="wz-input" bind:value={billPeriod}><option value="MONTHLY">{t('Every month')}</option><option value="QUARTERLY">{t('Every 3 months')}</option></select><p class="wz-hint">{t('Invoices are issued on the 1st.')}</p></label>
								{/if}
								<label class="wz-field"><span class="wz-label">{t('Name of the Person Approving')}</span><input placeholder="John Doe" class="wz-input" bind:value={accName} minlength="2" maxlength="120" required /></label>
								{#if ent}
									<label class="wz-field"><span class="wz-label">{t('Signed & Stamped Quotation')}</span>
										<div class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 10px 12px; background: var(--surface-2); flex-wrap: nowrap">
											<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => scan?.click()}><Icon name="paperclip" class="wz-icon" />{t('Choose File')}</button>
											<span class="cap" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{scanName || t('No file yet')}</span>
										</div>
										<input bind:this={scan} type="file" accept=".pdf,.jpg,.jpeg,.png" hidden onchange={() => (scanName = scan?.files?.[0]?.name ?? '')} />
										<p class="wz-hint">{t('Download the PDF, sign it, stamp it with the company seal, then upload the scan.')}</p>
									</label>
								{:else}
									<label class="row" style="gap: 8px"><input type="checkbox" bind:checked={agree} required /> {t('I agree to this quotation and its terms.')}</label>
								{/if}
								<div class="row-end">
									<a class="wz-btn wz-btn--outline wz-btn--sm" href="{base}/user/tickets/new?category=GENERAL">{t('Request a Revision')}</a>
									<button class="wz-btn wz-btn--primary" type="submit" disabled={accepting || (ent && !scanName)}><Icon name="check" class="wz-icon" />{t('Accept Quotation')}</button>
								</div>
							</form>
						</section>
					{:else}
						<section class="wz-card">
							<CardHead title={t('Status')} />
							<p class="muted" style="margin: 0">{doc.accepted_at ? t('Accepted. Our team will prepare your subscription form and the next steps.') : t('This quotation can no longer be accepted.')}</p>
						</section>
					{/if}
				{:else}
					<section class="wz-card">
						<CardHead title={t('Payment')} />
						{#if d.payment.length}
							<ul style="margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 6px; font-size: 13.5px">{#each d.payment as l (l)}<li>{l}</li>{/each}</ul>
						{:else}
							<dl class="kv"><dt>{t('Account Number')}</dt><dd>[NOMOR REKENING]</dd></dl>
						{/if}
						<p class="cap">{t('Put the invoice number in the transfer note.')}</p>
					</section>
					{#if doc.status !== 'PAID' && d.can_upload}
						<section class="wz-card">
							<CardHead title={t('Send Proof of Payment')} />
							<form class="stack" onsubmit={upload}>
								<input type="hidden" name="kind" value="PROOF_OF_TRANSFER" />
								<label class="wz-field"><span class="wz-label">{t('Transfer Receipt')}</span>
									<div class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 10px 12px; background: var(--surface-2); flex-wrap: nowrap">
										<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => proof?.click()}><Icon name="paperclip" class="wz-icon" />{t('Choose File')}</button>
										<span class="cap" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{proofName || t('No file yet')}</span>
									</div>
									<input bind:this={proof} name="file" type="file" accept=".jpg,.jpeg,.png,.pdf" hidden onchange={() => (proofName = proof?.files?.[0]?.name ?? '')} />
									<p class="wz-hint">{t('Photo max 2 MB · PDF max 10 MB')}</p>
								</label>
								<button class="wz-btn wz-btn--primary" type="submit" disabled={uploading}><Icon name="upload" class="wz-icon" />{t('Upload Proof')}</button>
							</form>
						</section>
					{/if}
				{/if}
				{#if d.tax}
					<section class="wz-card">
						<CardHead title={t('Tax Invoice')} />
						<ul class="wz-list"><li><a class="wz-lrow" href="/files/tax-invoice/{doc.id}" target="_blank" rel="noopener"><div style="min-width: 0"><p class="wz-lrow__title code">{d.tax.nsfp}</p><p class="wz-lrow__meta">{filesize(d.tax.file_size)} · {date(d.tax.created_at)}</p></div><div class="wz-lrow__end"><Icon name="download" class="wz-icon" /></div></a></li></ul>
					</section>
				{/if}
				{#if d.attachments.length}
					<section class="wz-card">
						<CardHead title={t('Attachments')} />
						<ul class="wz-list">{#each d.attachments as a (a.id)}<li><a class="wz-lrow" href="/files/attachment/{a.id}" target="_blank" rel="noopener"><div style="min-width: 0"><p class="wz-lrow__title fn-t" title={a.original_name}>{a.original_name}</p><p class="wz-lrow__meta">{filesize(a.file_size)} · {date(a.created_at)}{a.review_note ? ` · ${a.review_note}` : ''}</p></div><div class="wz-lrow__end"><Badge tone={attTone(a.status)} text={attText(a.status)} /></div></a></li>{/each}</ul>
					</section>
				{/if}
			</div>
		</div>
	{/if}
</div>
