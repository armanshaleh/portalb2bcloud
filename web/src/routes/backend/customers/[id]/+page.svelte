<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Pelanggan staf (board kanvas customer / customer-verif)
	 * Header: kembali ke Pelanggan · nama + lencana status & level verifikasi · email.
	 * g.gmain: kiri Layanan (Gabungkan Faktur + Tambah Layanan di kepala kartu) → Janji Bayar (kosong + form) → Catatan Internal;
	 *   kanan Identitas (kv ringkas, Detail Lengkap, Ubah Alamat & Telepon) → Dokumen KYC (terima / minta unggah ulang saat menunggu)
	 *   → Kontak & Akun (keputusan verifikasi, tangguhkan, tautan reset, arsip). Tablet/HP 1 kolom.
	 */
	import '$lib/pages/customer.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, datetime, filesize, label } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CoverageCard, { type Check } from '$lib/wz/CoverageCard.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';
	import ManagerCard from '$lib/wz/ManagerCard.svelte';

	type C = Record<string, any> & { id: string; status: string; customer_code: string; customer_type: string; archived_at: string | null; merge_invoices: boolean; verified_email: string };
	type Doc = { id: string; doc_type: string; original_name: string; file_size: number; status: string; review_note: string | null };
	type Ct = { contact_type: string; name: string; position: string | null; email: string; phone: string | null };
	type Svc = { id: string; service_name: string; service_code: string; service_line: string | null; billing_cycle: string; rack: string | null; u_position: string | null; ip_addresses: string | null; unit_price: number; status: string };
	type Data = { manager: { id: string; name: string } | null; managers: { id: string; name: string }[]; can_move: boolean; coverage: Check[]; can_check: boolean; interconnect_points: string[]; coverage_suggest: [string, string, string, string, string] | null; c: C; contacts: Ct[]; documents: Doc[]; notes: { note: string; author_email: string | null; created_at: string }[]; services: Svc[]; kyc: Record<string, string | null>; promises: { promise_date: string; note: string | null; created_by_name: string | null; created_at: string }[] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/customers/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const c = $derived(d?.c);
	const CST: Record<string, [string, string]> = { VERIFIED: ['success', 'Verified'], PENDING_VERIFICATION: ['warning', 'Pending Verification'], SUSPENDED: ['danger', 'Suspended'], REJECTED: ['danger', 'Rejected'] };
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	const CYC: Record<string, string> = { MONTHLY: 'monthly', QUARTERLY: 'quarterly', ANNUALLY: 'annually' };
	const ROLE: Record<string, string> = { BILLING: 'Billing', TECHNICAL: 'Technical', ADMIN: 'Administration', LEGAL: 'Legal' };
	const DOCN: Record<string, string> = { NPWP: 'NPWP Photo', KTP_DIRECTOR: 'Director KTP Photo', KTP: 'KTP Photo', AKTA: 'Deed of Establishment', AKTA_PERUBAHAN: 'Latest Deed of Amendment', SK_KEMENKUMHAM: 'Kemenkumham SK', NIB: 'NIB' };
	const svcTone = (s: string) => (s === 'ACTIVE' ? 'success' : s === 'SUSPENDED' ? 'danger' : s === 'TERMINATED' ? 'neutral' : 'warning');
	$effect(() => {
		if (!c || !d) return;
		const s = CST[c.status] ?? ['neutral', c.status];
		const lv = d.kyc.level;
		const badges = c.status === 'VERIFIED' ? [{ tone: lv === 'ADVANCED' ? 'success' : 'info', text: lv === 'ADVANCED' ? 'Advanced Verification' : 'Basic Verification' }] : [{ tone: s[0], text: s[1] }];
		badges.push({ tone: 'neutral', text: c.customer_code });
		if (c.archived_at) badges.push({ tone: 'danger', text: 'Archived' });
		setHead(c.company_name ?? c.full_name ?? c.customer_code, c.verified_at ? `${t('Registered & verified')} ${datetime(c.verified_at)}` : `${t('Registered')} ${datetime(c.created_at)}`, { back: `${base}/users?tab=customers`, mobileTitle: 'Customer', badges });
	});
	const caps = $derived(session.me?.caps ?? {});
	let busy = $state(false);
	async function post(url: string, body: Record<string, string>, after?: () => void) {
		busy = true;
		const res = await postForm(url, body);
		busy = false;
		dlg = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { after?.(); pd.load(true); }
	}
	let addrOpen = $state(false);
	let more = $state(false);
	let addr = $state({ address: '', phone: '' });
	let reup = $state('');
	let reupNote = $state('');
	let rejectNote = $state('');
	let promise = $state({ promise_date: '', note: '' });
	let note = $state('');
	let dlg = $state('');
	let open = $state(false);
	$effect(() => { open = !!dlg; });
</script>

<div class="pg-customer" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g2"><section class="wz-card wz-skel" style="height: 520px"></section><section class="wz-card wz-skel" style="height: 520px"></section></div>
	{:else if d && c}
		<div class="g gmain">
			<div class="stack">
			<section class="wz-card">
			<CardHead title={t('Services')} sub={t(c.merge_invoices ? 'Merged into one invoice (company logo, earliest due date).' : 'One invoice per service line (Cloud / Network / Managed).')}><div class="row" style="flex-wrap: nowrap"><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" disabled={busy} onclick={() => post(`/backend/customers/${c.id}/merge-invoices`, c.merge_invoices ? {} : { merge: '1' })}>{t(c.merge_invoices ? 'Split Invoices' : 'Merge Invoices')}</button>{#if c.status === 'VERIFIED' && !c.archived_at}<a class="wz-btn wz-btn--primary wz-btn--sm" href="{base}/backend/services?customer={c.id}" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('Service')}</a>{/if}</div></CardHead>
			{#if d.services.length}
				<ul class="wz-list">
					{#each d.services as s (s.id)}
						<li><a class="wz-lrow" href="{base}/backend/services/{s.id}"><div style="min-width: 0"><p class="wz-lrow__title">{s.service_name}</p><p class="wz-lrow__meta"><span class="code">{s.service_code}</span>{#if s.service_line}{' · '}{LINE[s.service_line]}{/if} · {t(CYC[s.billing_cycle] ?? s.billing_cycle)}{#if s.rack}{' · '}{t('rack')} {s.rack}{#if s.u_position} U{s.u_position}{/if}{/if}{#if s.ip_addresses}{' · '}{s.ip_addresses}{/if}</p></div>
							<div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(s.unit_price)}</span></span><Badge tone={svcTone(s.status)} text={t(label(s.status))} /></div></a></li>
					{/each}
				</ul>
			{:else}<p class="muted">{t('No services yet.')}</p>{/if}
		</section>
			{#if caps.finance || caps.customers}
				<section class="wz-card" id="promises">
					<CardHead title={t('Payment Promises')} />
					{#if d.promises.length}<ul class="wz-list">{#each d.promises as p, i (i)}<li><div class="wz-lrow"><div><p class="wz-lrow__title">{date(p.promise_date)}</p><p class="wz-lrow__meta">{#if p.note}{p.note}{' · '}{/if}{p.created_by_name ?? ''} · {datetime(p.created_at)}</p></div></div></li>{/each}</ul>
					{:else}<div class="wz-empty" style="padding: 20px 0"><span class="wz-empty__icon"><Icon name="calendar" class="wz-icon" /></span><p class="wz-empty__title">{t('No payment promise yet')}</p><p class="wz-empty__text">{t('A payment promise postpones the automatic suspension (after 3 unpaid months) until that date.')}</p></div>{/if}
					<form class="stack" onsubmit={(e) => { e.preventDefault(); post(`/backend/customers/${c.id}/promises`, promise, () => (promise = { promise_date: '', note: '' })); }}>
						<div class="f2"><label class="wz-field"><span class="wz-label">{t('Promised Payment Date')}</span><input data-empty={promise.promise_date ? undefined : ''} class="wz-input" type="date" bind:value={promise.promise_date} required /></label>
							<label class="wz-field"><span class="wz-label">{t('Note')}</span><input placeholder={t('Example: short note for the team')} class="wz-input" bind:value={promise.note} maxlength="500" /></label></div>
						<div class="row-end"><button class="wz-btn wz-btn--outline" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Record Promise')}</button></div>
					</form>
				</section>
			{/if}
			<CoverageCard checks={d.coverage} customerId={c.id} canAdd={d.can_check} suggest={d.coverage_suggest} points={d.interconnect_points} onsaved={() => pd.load(true)} />
			<section class="wz-card">
				<CardHead title={t('Internal Notes')} sub={t('Hidden from customers.')} />
				<form class="stack" onsubmit={(e) => { e.preventDefault(); post(`/backend/customers/${c.id}/notes`, { note }, () => (note = '')); }}><textarea class="wz-input" rows="3" bind:value={note} maxlength="2000" placeholder={t('Add an internal note…')} required aria-label={t('Internal Notes')}></textarea><div class="row-end"><button class="wz-btn wz-btn--outline" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div></form>
				{#if d.notes.length}<ul class="wz-list">{#each d.notes as n, i (i)}<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__meta" style="color: var(--ink)">{n.note}</p><p class="wz-lrow__meta">{n.author_email ?? t('System')} · {datetime(n.created_at)}</p></div></div></li>{/each}</ul>{/if}
			</section>
			</div>
			<div class="stack">
			<ManagerCard manager={d.manager} managers={d.managers} canMove={d.can_move} url="/backend/customers/{c.id}/manager" onmoved={() => pd.load(true)} />
			<section class="wz-card">
				<CardHead title={t('Identity')} />
				<dl class="kv">
					<dt>{t('Type')}</dt><dd>{t(c.customer_type === 'ENT' ? 'Enterprise (company)' : 'Personal')}</dd>
					{#if c.customer_type === 'ENT'}
						<dt>{t('Company')}</dt><dd>{c.company_name}</dd><dt>NPWP</dt><dd>{c.npwp_number || '—'}</dd><dt>NIB</dt><dd>{c.nib_number || '—'}</dd>
						<dt>{t('Kemenkumham SK')}</dt><dd>{c.kemenkumham_sk || '—'}{#if d.kyc.sk_date}{' · '}{d.kyc.sk_date}{/if}</dd>
						<dt>{t('Director')}</dt><dd>{c.director_name || '—'}</dd>
						{#if more}<dt>{t('Director KTP')}</dt><dd>{c.director_ktp_number || '—'}</dd>
						{#if d.kyc.director_position}<dt>{t('Person in Charge')}</dt><dd>{d.kyc.director_position}{#if d.kyc.director_phone}{' · '}{d.kyc.director_phone}{/if}</dd>{/if}
						{#if d.kyc.website}<dt>{t('Website')}</dt><dd>{d.kyc.website}</dd>{/if}
						{#if d.kyc.business_type}<dt>{t('Business Type')}</dt><dd>{d.kyc.business_type}</dd>{/if}
						<dt>{t('Deed of Establishment')}</dt><dd>{d.kyc.akta_pendirian || '—'}</dd>
						<dt>{t('Latest Deed of Amendment')}</dt><dd>{d.kyc.akta_perubahan === 'none' ? t('No deed of amendment') : d.kyc.akta_perubahan || '—'}</dd>{/if}
					{:else}
						<dt>{t('Full Name')}</dt><dd>{c.full_name}</dd><dt>KTP</dt><dd>{c.ktp_number || '—'}</dd>
					{/if}
					<dt>{t('Address')}</dt><dd style="white-space: pre-line">{c.address || '—'}</dd>
					{#if more && d.kyc.city}<dt>{t('City')}</dt><dd>{d.kyc.city}, {d.kyc.province} {d.kyc.postal_code}</dd>{/if}
					{#if more && d.kyc.billing_address}<dt>{t('Billing Address')}</dt><dd style="white-space: pre-line">{d.kyc.billing_address}</dd>{/if}
					<dt>{t('Phone')}</dt><dd>{c.phone || '—'}</dd>
					{#if more}<dt>{t('Registered')}</dt><dd>{datetime(c.created_at)}</dd>
					{#if c.verified_at}<dt>{t('Verified')}</dt><dd>{datetime(c.verified_at)}</dd>{/if}{/if}
					{#if c.status === 'REJECTED' && c.rejection_reason}<dt>{t('Rejection Reason')}</dt><dd style="color: var(--danger)">{c.rejection_reason}</dd>{/if}
				</dl>
				<div class="row-end">
					<button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (more = !more)}><Icon name={more ? 'chevron-up' : 'chevron-down'} class="wz-icon" />{t(more ? 'Fewer Details' : 'All Details')}</button>
					{#if !c.archived_at && !addrOpen}<button class="wz-btn wz-btn--outline" type="button" onclick={() => { addr = { address: c.address ?? '', phone: c.phone ?? '' }; addrOpen = true; }}><Icon name="pencil" class="wz-icon" />{t('Edit Address & Phone')}</button>{/if}
				</div>
				{#if addrOpen}
					<form class="stack" onsubmit={(e) => { e.preventDefault(); post(`/backend/customers/${c.id}/address`, addr, () => (addrOpen = false)); }}>
						<label class="wz-field"><span class="wz-label">{t('Address')}</span><textarea placeholder={t('Jl. Contoh No. 1, South Jakarta')} class="wz-input" rows="3" maxlength="300" required bind:value={addr.address}></textarea><p class="wz-hint">{t('Printed on invoices and contracts. Up to four lines.')}</p></label>
						<label class="wz-field"><span class="wz-label">{t('Phone')}</span><input placeholder="+62 812-0000-0000" class="wz-input" type="tel" maxlength="32" required bind:value={addr.phone} /></label>
						<div class="row-end"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (addrOpen = false)}>{t('Cancel')}</button><button class="wz-btn wz-btn--primary wz-btn--sm" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
					</form>
				{/if}
			</section>
				<section class="wz-card">
					<CardHead title={t('Documents')} sub="{d.documents.length} {t('KYC documents')}" />
					{#if d.documents.length}
						<ul class="wz-list">
							{#each d.documents as x (x.id)}
								<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title"><a href="/files/legal/{x.id}" target="_blank" rel="noopener">{t(DOCN[x.doc_type] ?? label(x.doc_type))}</a></p><p class="wz-lrow__meta fm"><span class="fn" title={x.original_name}>{x.original_name}</span><span class="fx">&nbsp;· {filesize(x.file_size)}</span></p>{#if x.review_note}<p class="wz-lrow__meta" style="color: var(--danger)">{x.review_note}</p>{/if}
									{#if reup === x.id}<form class="row" style="margin-top: 8px; flex-wrap: nowrap" onsubmit={(e) => { e.preventDefault(); post(`/backend/customers/${c.id}/documents/${x.id}/review`, { action: 'reject', note: reupNote }, () => { reup = ''; reupNote = ''; }); }}><input class="wz-input" bind:value={reupNote} placeholder={t('What must the customer fix?')} aria-label={t('What must the customer fix?')} maxlength="500" required /><button class="wz-btn wz-btn--outline wz-btn--sm" type="submit" disabled={busy}>{t('Send')}</button></form>{/if}</div>
									<div class="wz-lrow__end"><Badge tone={x.status === 'VERIFIED' ? 'success' : x.status === 'REJECTED' ? 'danger' : 'warning'} text={t(label(x.status))} />
										{#if !c.archived_at}
											{#if x.status === 'PENDING'}<button type="button" class="wz-btn wz-btn--ghost wz-btn--sm" onclick={() => (reup = reup === x.id ? '' : x.id)}>{t('Ask Re-upload')}</button>{/if}
											{#if x.status === 'PENDING'}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" disabled={busy} onclick={() => post(`/backend/customers/${c.id}/documents/${x.id}/review`, { action: 'verify' })}>{t('Accept')}</button>{/if}
										{/if}</div></div></li>
							{/each}
						</ul>
					{:else}<p class="muted">{t('No documents uploaded.')}</p>{/if}
				</section>
				<section class="wz-card">
					<CardHead title={t('Contacts & Account')} />
					{#if d.contacts.length}
						<dl class="kv">{#each d.contacts as ct (ct.contact_type)}<dt>{t(ROLE[ct.contact_type] ?? ct.contact_type)}</dt><dd>{ct.name}{#if ct.position}{' · '}{ct.position}{/if}<br /><span class="cap">{ct.email}{#if ct.phone}{' · '}{ct.phone}{/if}</span></dd>{/each}</dl>
					{:else}<p class="muted">{t('No contacts recorded.')}</p>{/if}
					{#if !c.archived_at}
						{#if c.status === 'PENDING_VERIFICATION'}
							<p class="wz-sec">{t('Verification Decision')}</p>
							<label class="wz-field"><span class="wz-label">{t('Revision Notes (Required for Rejection)')}</span><textarea class="wz-input" rows="2" maxlength="1000" placeholder={t('Shown to the customer')} bind:value={rejectNote}></textarea></label>
							<div class="row-end"><button class="wz-btn wz-btn--danger-ghost" type="button" disabled={busy || !rejectNote.trim()} onclick={() => post(`/backend/customers/${c.id}/status`, { action: 'reject', note: rejectNote })}>{t('Reject')}</button><button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => post(`/backend/customers/${c.id}/status`, { action: 'verify' })}><Icon name="check" class="wz-icon" />{t('Approve')}</button></div>
						{:else if c.status === 'REJECTED'}
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => post(`/backend/customers/${c.id}/status`, { action: 'verify' })}>{t('Verify After Revision')}</button></div>
						{:else if c.status === 'VERIFIED'}
							<div class="wz-danger"><span class="wz-danger__label">{t('Suspending stops all services of this customer.')}</span><button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => (dlg = 'suspend')}><Icon name="ban" class="wz-icon" />{t('Suspend Customer')}</button></div>
						{:else if c.status === 'SUSPENDED'}
							<WzBanner tone="danger" icon="ban" title={t('Customer suspended')} />
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => post(`/backend/customers/${c.id}/status`, { action: 'reactivate' })}>{t('Re-activate Customer')}</button></div>
						{/if}
					{/if}
					<p class="wz-sec">{t('Account')}</p>
					<div class="row-end">
						{#if c.archived_at}
							<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => (dlg = 'restore')}><Icon name="refresh" class="wz-icon" />{t('Restore')}</button>
						{:else}
							<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => post(`/backend/users/${c.user_id}/reset-link`, { back: `/backend/customers/${c.id}` })}><Icon name="mail" class="wz-icon" />{t('Email Reset Link')}</button>
							<button class="wz-btn wz-btn--danger-ghost" type="button" onclick={() => (dlg = 'archive')}><Icon name="archive" class="wz-icon" />{t('Archive')}</button>
						{/if}
					</div>
				</section>
			</div>
		</div>
	{/if}
</div>

{#if dlg === 'archive'}
	<WzDialog bind:open onclose={() => (dlg = '')} danger title={t('Archive this customer?')} desc={t('Login is blocked and active services are suspended. Invoices, documents and history are kept.')} code={c?.customer_code ?? ''} yes={t('Archive')} busy={busy} onconfirm={(code) => c && post(`/backend/customers/${c.id}/archive`, { archive: 'true', confirm: code })} />
{:else if dlg === 'restore'}
	<WzDialog bind:open onclose={() => (dlg = '')} title={t('Restore this customer?')} desc={t('Login is re-enabled; suspended services stay suspended.')} yes={t('Restore')} busy={busy} onconfirm={() => c && post(`/backend/customers/${c.id}/archive`, { archive: 'false' })} />
{/if}
{#if dlg === 'suspend'}
	<WzDialog bind:open onclose={() => (dlg = '')} danger title={t('Suspend this customer? Their services stop and they are notified.')} yes={t('Suspend Customer')} busy={busy} onconfirm={() => c && post(`/backend/customers/${c.id}/status`, { action: 'suspend' })} />
{/if}
