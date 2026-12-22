<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Ringkasan pelanggan (board kanvas c-dash, CSS halaman: $lib/pages/c-dash.css)
	 * Struktur: [kartu Layanan dalam Uji Coba] → wz-stats 4 angka → g.gmain (Pengeluaran 3/4 | Tiket per Kategori 1/4)
	 *   → g.g2 (Profil Perusahaan | Kontak, Dokumen Verifikasi | Layanan Saya).
	 * HP (<768): semua 1 kolom, angka 2×2, tombol uji coba sama lebar. Tablet (768–1023): angka 4 kolom, grafik & kategori
	 *   bertumpuk, g2 dua kolom. Desktop (≥1024): gmain 3:1, g2 dua kolom, kartu sejajar tinggi.
	 * Teks panjang: judul/metadata baris daftar truncate (wz-lrow), nilai kv rata kanan dan boleh membungkus, label kategori truncate.
	 */
	import '$lib/pages/c-dash.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date, filesize, idr } from '$lib/format';
	import { postForm } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Contact = { contact_type: string; name: string; position: string | null; email: string | null; phone: string | null };
	type Customer = { customer_code: string; customer_type: string; status: string; company_name: string | null; full_name: string | null; npwp_number: string | null; nib_number: string | null; kemenkumham_sk: string | null; director_name: string | null; ktp_number: string | null; rejection_reason: string | null; created_at: string };
	type Doc = { id: string; doc_type: string; original_name: string; file_size: number; status: string; review_note: string | null; reviewed_at: string | null };
	type Svc = { id: string; service_code: string; service_name: string; billing_cycle: string; unit_price: number; status: string; rack: string | null; u_position: string | null; service_line: string | null };
	type Month = { label: string; invoiced: number; paid: number; invoiced_pct: number; paid_pct: number };
	type Ov = { outstanding: number; paid_total: number; invoice_count: number; open_tickets: number; ticket_total: number; monitors_total: number; monitors_up: number; months: Month[]; ticket_categories: [string, number][] };
	type Trial = { bast_id: string; service_name: string; service_code: string; until: string; days_total: number; day: number; held: boolean; open_tickets: number; auto_date: string };
	type Data = { customer: Customer | null; contacts: Contact[]; documents: Doc[]; services: Svc[]; ov: Ov | null; trials: Trial[]; level: string | null };

	const pd = new PageData<Data>(() => '/user/dashboard');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const c = $derived(d?.customer ?? null);
	const ov = $derived(d?.ov ?? null);
	const ent = $derived(c?.customer_type === 'ENT');

	const LINE: Record<string, string> = { CLOUD: 'Wise Cloud', NETWORK: 'Wise Network', MANAGED: 'Wise Managed' };
	const CYCLE: Record<string, string> = { MONTHLY: 'monthly', QUARTERLY: 'quarterly', ANNUALLY: 'yearly' };
	const DOC: Record<string, string> = { KTP_DIRECTOR: 'Director KTP', KTP: 'KTP', NPWP: 'NPWP', AKTA: 'Deed of Establishment', AKTA_PERUBAHAN: 'Amendment Deed', SK_KEMENKUMHAM: 'Kemenkumham SK', NIB: 'NIB' };
	const CONTACT: Record<string, [string, string]> = { BILLING: ['Billing', 'info'], TECHNICAL: ['Technical', 'neutral'], ADMIN: ['Administration', 'neutral'], LEGAL: ['Legal', 'neutral'] };
	const CAT: Record<string, string> = { GENERAL: 'General', TECHNICAL: 'Technical support', VISIT_DC: 'Visit Datacenter', GOODS_IN: 'Goods In', GOODS_OUT: 'Goods Out', REACTIVATION: 'Re-activation', BILLING: 'Billing' };
	const docTone = (s: string) => (s === 'VERIFIED' ? 'success' : s === 'REJECTED' ? 'danger' : 'warning');
	const docText = (s: string) => t(s === 'VERIFIED' ? 'Verified' : s === 'REJECTED' ? 'Rejected' : 'Under review');

	const trialOf = (code: string) => d?.trials.find((x) => x.service_code === code);
	let svcTab = $state('active');
	const active = $derived((d?.services ?? []).filter((s) => s.status === 'ACTIVE' || s.status === 'PENDING_ACTIVATION'));
	const others = $derived((d?.services ?? []).filter((s) => s.status !== 'ACTIVE' && s.status !== 'PENDING_ACTIVATION'));
	const shown = $derived(svcTab === 'active' ? active : others);
	const svcMeta = (s: Svc) => {
		const parts = [LINE[s.service_line ?? ''] ?? '', t(CYCLE[s.billing_cycle] ?? s.billing_cycle)];
		if (s.rack) parts.push(`${t('rack')} ${s.rack}${s.u_position ? ' ' + s.u_position : ''}`);
		const tr = trialOf(s.service_code);
		if (tr) parts.push(t('trial day {} of {}').replace('{}', String(tr.day)).replace('{}', String(tr.days_total)));
		return parts.filter(Boolean).join(' · ');
	};
	const svcBadge = (s: Svc): [string, string] =>
		trialOf(s.service_code) ? ['info', t('Trial')] : s.status === 'ACTIVE' ? ['success', t('Active')] : s.status === 'SUSPENDED' ? ['warning', t('Suspended')] : s.status === 'PENDING_ACTIVATION' ? ['neutral', t('Pending activation')] : ['neutral', t('Terminated')];

	const profile = $derived(
		!c ? [] : ent
			? [[t('Company'), c.company_name], ['NPWP', c.npwp_number], ['NIB', c.nib_number], [t('Kemenkumham SK'), c.kemenkumham_sk], [t('Director'), c.director_name], [t('Registered'), date(c.created_at)]]
			: [[t('Full Name'), c.full_name], ['KTP', c.ktp_number], [t('Registered'), date(c.created_at)]]
	);
	const maxCat = $derived(Math.max(1, ...(ov?.ticket_categories ?? []).map((x) => x[1])));

	// Kontak (Ubah)
	const ROLES = ['billing', 'technical', 'admin', 'legal'] as const;
	const ROLE_KEY: Record<string, string> = { billing: 'BILLING', technical: 'TECHNICAL', admin: 'ADMIN', legal: 'LEGAL' };
	const ROLE_LABEL: Record<string, string> = { billing: 'Billing PIC', technical: 'Technical PIC', admin: 'Administration PIC', legal: 'Legal PIC' };
	let editOpen = $state(false);
	let saving = $state(false);
	let cf = $state<Record<string, string>>({});
	function openEdit() {
		const f: Record<string, string> = {};
		for (const r of ROLES) {
			const x = d?.contacts.find((k) => k.contact_type === ROLE_KEY[r]);
			f[`${r}_name`] = x?.name ?? ''; f[`${r}_position`] = x?.position ?? ''; f[`${r}_email`] = x?.email ?? ''; f[`${r}_phone`] = x?.phone ?? '';
		}
		cf = f;
		editOpen = true;
	}
	async function saveContacts() {
		saving = true;
		const res = await postForm('/user/contacts', cf);
		saving = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { editOpen = false; pd.load(true); }
	}

	// Uji coba
	let approve = $state<Trial | null>(null);
	let approving = $state(false);
	async function approveShc() {
		if (!approve) return;
		approving = true;
		const res = await postForm(`/user/handover/${approve.bast_id}/approve`, {});
		approving = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		approve = null;
		if (res.ok) pd.load(true);
	}
</script>

<div class="pg-c-dash" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="wz-stats">{#each [0, 1, 2, 3] as i (i)}<div class="wz-stat wz-skel" style="height: 104px"></div>{/each}</div>
	{:else if d && c}
		{#if c.status === 'PENDING_VERIFICATION'}
			<WzBanner tone="warning" title={t('Your account is being verified')}>{t('Ordering opens once our team has checked your documents.')}</WzBanner>
		{:else if c.status === 'REJECTED'}
			<WzBanner tone="danger" title={t('Verification rejected')}>{c.rejection_reason ?? t('Upload the corrected documents below.')}</WzBanner>
		{:else if c.status === 'SUSPENDED'}
			<WzBanner tone="danger" title={t('Account suspended')}>{t('Services are paused. Raise a re-activation ticket or contact our support.')}</WzBanner>
		{/if}

		{#each d.trials as tr (tr.bast_id)}
			<section class="wz-card trial-c">
				<CardHead title={t('Service in Trial')} />
				<div class="stack-s">
					<div style="display: flex; justify-content: space-between; gap: 4px 12px; align-items: baseline; flex-wrap: wrap">
						<b style="font-size: 15px">{t('Trial period: day {} of {}').replace('{}', String(tr.day)).replace('{}', String(tr.days_total))}</b>
						<span class="cap" style="min-width: 0">{tr.service_name} · {tr.service_code}</span>
					</div>
					<div style="display: grid; grid-template-columns: repeat({tr.days_total}, 1fr); gap: 4px" aria-hidden="true">
						{#each Array(tr.days_total) as _, i (i)}<span style="height: 6px; border-radius: 999px; background: {i < tr.day ? 'var(--primary)' : 'var(--line)'}"></span>{/each}
					</div>
					{#if tr.held}
						<p class="cap" style="margin: 0">{t('An open ticket holds the automatic handover. Once it is closed, the SHC is signed automatically 3 days later.')}</p>
					{:else}
						<p class="cap" style="margin: 0">{t('Please test your service. If there is no issue until')} <b>{date(tr.auto_date)}</b>{t(', the SHC is signed automatically and monthly billing starts.')}</p>
					{/if}
					<div style="display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end">
						<a class="wz-btn wz-btn--outline wz-btn--sm" href="{base}/user/tickets/new?category=TECHNICAL"><Icon name="alert-triangle" class="wz-icon" />{t('Report an Issue')}</a>
						{#if !tr.held}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" onclick={() => (approve = tr)}><Icon name="check" class="wz-icon" />{t('Approve SHC')}</button>{/if}
					</div>
				</div>
			</section>
		{/each}

		{#if ov}
			<div class="wz-stats">
				<div class="wz-stat"><p class="wz-stat__k">{t('Outstanding')}</p><p class="wz-stat__v"><Rp v={ov.outstanding} /></p><p class="wz-stat__h">{t('Unpaid invoices')}</p></div>
				<div class="wz-stat"><p class="wz-stat__k">{t('Total Paid')}</p><p class="wz-stat__v"><Rp v={ov.paid_total} /></p><p class="wz-stat__h">{ov.invoice_count} {t('invoices')}</p></div>
				<div class="wz-stat"><p class="wz-stat__k">{t('Open Tickets')}</p><p class="wz-stat__v">{ov.open_tickets}</p><p class="wz-stat__h">{ov.ticket_total} {t('tickets in total')}</p></div>
				<div class="wz-stat"><p class="wz-stat__k">{t('Network')}</p><p class="wz-stat__v">{ov.monitors_total ? `${ov.monitors_up}/${ov.monitors_total} ${t('up')}` : '—'}</p><p class="wz-stat__h">{ov.monitors_total ? `${Math.round((ov.monitors_up / ov.monitors_total) * 100)}% ${t('healthy')}` : t('No monitors assigned')}</p></div>
			</div>
			<div class="g gmain">
				<section class="wz-card">
					<CardHead title={t('Your Spending')} sub={t('Last 6 months · IDR')}>
						<div class="wz-legend"><span><i style="background: color-mix(in srgb, var(--primary) 35%, transparent)"></i>{t('Invoiced')}</span><span><i style="background: var(--primary)"></i>{t('Paid')}</span></div>
					</CardHead>
					<div class="wz-bars">
						{#each ov.months as m (m.label)}
							<div class="wz-bars__col" title="{t(m.label)} · {t('Invoiced')} {idr(m.invoiced)} · {t('Paid')} {idr(m.paid)}">
								<div class="wz-bars__pair"><i style="height: {m.invoiced_pct}%"></i><i style="height: {m.paid_pct}%"></i></div>
								<span class="wz-bars__label">{t(m.label)}</span>
							</div>
						{/each}
					</div>
				</section>
				<section class="wz-card">
					<CardHead title={t('Tickets by Category')} />
					{#if ov.ticket_categories.length}
						<ul style="display: flex; flex-direction: column; gap: 12px; margin: 0; padding: 0; list-style: none">
							{#each ov.ticket_categories as [cat, n] (cat)}
								<li style="display: grid; grid-template-columns: minmax(0, 8rem) minmax(0, 1fr) auto; align-items: center; gap: 12px; font-size: 12.5px">
									<span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink-2)">{t(CAT[cat] ?? cat)}</span>
									<span style="height: 8px; border-radius: 999px; background: var(--hover); overflow: hidden"><span style="display: block; height: 100%; width: {(n / maxCat) * 100}%; border-radius: 999px; background: var(--primary)"></span></span>
									<b>{n}</b>
								</li>
							{/each}
						</ul>
					{:else}
						<p class="cap" style="margin: 0">{t('No tickets yet.')}</p>
					{/if}
				</section>
			</div>
		{/if}

		<div class="g g2">
			<section class="wz-card">
				<CardHead title={ent ? t('Company Profile') : t('Profile')} sub="{t('Customer ID')} {c.customer_code}">
					{#if c.status === 'VERIFIED'}<Badge tone="success" text={t('Verified')} />{:else if c.status === 'SUSPENDED'}<Badge tone="danger" text={t('Suspended')} />{:else}<Badge tone="warning" text={t('Pending verification')} />{/if}
				</CardHead>
				<dl class="kv">{#each profile as [k, v] (k)}<dt>{k}</dt><dd>{v || '—'}</dd>{/each}</dl>
			</section>
			<section class="wz-card">
				<CardHead title={t('Contacts')} sub={t('People in charge of billing and technical matters.')}>
					{#if ent}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={openEdit}><Icon name="pencil" class="wz-icon" />{t('Edit')}</button>{/if}
				</CardHead>
				<ul class="wz-list">
					{#each d.contacts as ct (ct.contact_type)}
						<li><div class="wz-lrow">
							<div style="min-width: 0"><p class="wz-lrow__title">{ct.name}</p><p class="wz-lrow__meta">{[ct.position, ct.email, ct.phone].filter(Boolean).join(' · ')}</p></div>
							<div class="wz-lrow__end"><Badge tone={CONTACT[ct.contact_type]?.[1] ?? 'neutral'} text={t(CONTACT[ct.contact_type]?.[0] ?? ct.contact_type)} /></div>
						</div></li>
					{:else}
						<li><p class="cap" style="margin: 0">{t('No contacts recorded.')}</p></li>
					{/each}
				</ul>
			</section>
			<section class="wz-card">
				<CardHead title={t('Verification Documents')} sub={t('Files you submitted during registration.')} />
				<ul class="wz-list">
					{#each d.documents as doc (doc.id)}
						<li><a class="wz-lrow" href="/files/legal/{doc.id}" target="_blank" rel="noopener">
							<div style="min-width: 0"><p class="wz-lrow__title">{t(DOC[doc.doc_type] ?? doc.doc_type)}</p><p class="wz-lrow__meta">{doc.original_name} · {filesize(doc.file_size)}{doc.status === 'VERIFIED' && doc.reviewed_at ? ` · ${t('verified')} ${date(doc.reviewed_at)}` : ''}{doc.review_note ? ` · ${doc.review_note}` : ''}</p></div>
							<div class="wz-lrow__end"><Badge tone={docTone(doc.status)} text={docText(doc.status)} /></div>
						</a></li>
					{/each}
				</ul>
				{#if d.level === 'BASIC' && ent}
					<div class="row-end" style="margin-top: 12px"><a class="wz-btn wz-btn--outline wz-btn--sm" href="/user/verification">{t('Complete Advanced Verification')}</a></div>
				{/if}
			</section>
			<section class="wz-card">
				<CardHead title={t('My Services')} sub="{d.services.length} {t('services')}">
					<Tabs bind:value={svcTab} items={[{ key: 'active', label: t('Active'), count: active.length }, { key: 'other', label: t('Other'), count: others.length }]} />
				</CardHead>
				<ul class="wz-list">
					{#each shown as s (s.id)}
						{@const [tone, txt] = svcBadge(s)}
						<li><a class="wz-lrow" href="/user/services/{s.id}">
							<div style="min-width: 0"><p class="wz-lrow__title">{s.service_name}</p><p class="wz-lrow__meta"><span class="code">{s.service_code}</span> · {svcMeta(s)}</p></div>
							<div class="wz-lrow__end"><Rp v={s.unit_price} amount /><Badge {tone} text={txt} /></div>
						</a></li>
					{:else}
						<li><p class="cap" style="margin: 0">{svcTab === 'active' ? t('No active services yet.') : t('No other services.')}</p></li>
					{/each}
				</ul>
			</section>
		</div>
	{/if}
</div>

<WzDialog open={!!approve} title={t('Approve the handover now?')} desc={t('Monthly billing and the contract start today. This cannot be undone.')} icon="check" yes={t('Approve SHC')} busy={approving} onconfirm={approveShc} />

<WzDialog bind:open={editOpen} wide title={t('Edit Contacts')} desc={t('Keep your contacts current so invoices and alerts reach the right people.')} yes={t('Save Contacts')} busy={saving} onconfirm={saveContacts}>
	{#each ROLES as r (r)}
		{@const opt = r === 'admin' || r === 'legal'}
		<p class="wz-sec" style="margin: 0">{t(ROLE_LABEL[r])}{#if opt}&nbsp;<span class="cap">({t('Optional')})</span>{/if}</p>
		<div class="f2">
			<label class="wz-field"><span class="wz-label">{t('Name')}</span><input class="wz-input" bind:value={cf[`${r}_name`]} maxlength="120" required={!opt} /></label>
			<label class="wz-field"><span class="wz-label">{t('Position')}</span><input class="wz-input" bind:value={cf[`${r}_position`]} maxlength="100" /></label>
			<label class="wz-field"><span class="wz-label">{t('Email')}</span><input class="wz-input" type="email" bind:value={cf[`${r}_email`]} maxlength="200" required={!opt} /></label>
			<label class="wz-field"><span class="wz-label">{t('Phone')}</span><input class="wz-input" type="tel" inputmode="tel" bind:value={cf[`${r}_phone`]} maxlength="30" /></label>
		</div>
	{/each}
</WzDialog>
