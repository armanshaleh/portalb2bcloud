<script lang="ts">
	/*
	 * KONTRAK LAYOUT - Detail Prospek (board kanvas prospect)
	 * Header: kembali, nama + lencana status, subjudul undangan, tombol Buka Pelanggan (bila terdaftar).
	 * g.gmain: kiri Penawaran (+ SPH Baru di kepala kartu bila Aktif/Diundang, daftar SPH + status); kanan Prospek
	 *   (form ubah bila Aktif/Batal, selain itu kv) + zona "Tandai Batal" / "Buka Lagi". Tablet/HP satu kolom.
	 */
	import '$lib/pages/prospect.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, datetime } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { docStatus, prospectStatus } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';
	import ManagerCard from '$lib/wz/ManagerCard.svelte';
	import CoverageCard, { type Check } from '$lib/wz/CoverageCard.svelte';

	type P = { id: string; customer_type: string; name: string; email: string; phone: string; pic_name: string; notes: string | null; status: string; customer_id: string | null };
	type Q = { id: string; doc_number: string | null; service_line: string | null; issue_date: string; sent_at: string | null; accepted_at: string | null; total: number; status: string };
	type Data = { p: P; quotes: Q[]; invitation: [string, boolean, boolean] | null; coverage: Check[]; interconnect_points: string[]; can_check: boolean; manager: { id: string; name: string } | null; managers: { id: string; name: string }[]; can_move: boolean };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/sales/prospects/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	$effect(() => {
		if (!d) return;
		const s = prospectStatus(d.p.status);
		const inv = d.invitation;
		const sub = inv ? `${t('Invitation sent')} ${datetime(inv[0])}, ${t(inv[1] ? 'registered' : inv[2] ? 'expired' : 'awaiting sign-up')}` : t('Prospect');
		setHead(d.p.name, sub, {
			back: `${base}/backend/sales`, mobileTitle: 'Prospect Details', badges: [{ tone: s[0], text: s[1] }, ...(d.p.status === 'OPEN' && d.coverage[0]?.result === 'NOT_COVERED' ? [{ tone: 'danger' as const, text: 'Not Covered' }] : [])],
			btns: d.p.customer_id ? [{ href: `/app/backend/customers/${d.p.customer_id}`, icon: 'external-link', label: 'Open Customer' }] : []
		});
	});
	let f = $state<Record<string, string>>({});
	let init = '';
	$effect(() => {
		if (!d || init === d.p.id) return;
		init = d.p.id;
		f = { customer_type: d.p.customer_type, name: d.p.name, email: d.p.email, phone: d.p.phone, pic_name: d.p.pic_name, notes: d.p.notes ?? '' };
	});
	let busy = $state(false);
	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm(`/backend/sales/prospects/${id}`, f);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	let lostOpen = $state(false);
	async function setStatus(status: string) {
		busy = true;
		const res = await postForm(`/backend/sales/prospects/${id}/status`, { status });
		busy = false;
		lostOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	const canQuote = $derived(!!d && ['OPEN', 'INVITED'].includes(d.p.status));
</script>

<div class="pg-prospect" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 320px"></section><section class="wz-card wz-skel" style="height: 320px"></section></div>
	{:else if d}
		<div class="g gmain">
			<div class="stack">
			<CoverageCard checks={d.coverage} prospectId={d.p.id} points={d.interconnect_points} canAdd={d.can_check && ['OPEN', 'INVITED', 'LOST'].includes(d.p.status)} onsaved={() => pd.load(true)} />
			<section class="wz-card">
				<CardHead title={t('Quotations')}>{#if canQuote}<a class="wz-btn wz-btn--primary wz-btn--sm" href="/app/backend/billing/new?prospect={d.p.id}" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('New Quotation')}</a>{/if}</CardHead>
				{#if d.quotes.length}
					<ul class="wz-list">
						{#each d.quotes as x (x.id)}
							{@const s = docStatus(x.status)}
							<li><a class="wz-lrow" href="/app/backend/billing/{x.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{x.doc_number ?? t('Draft')}</p><p class="wz-lrow__meta">{LINE[x.service_line ?? ''] ?? '-'}, {date(x.issue_date)}{#if x.sent_at}{', '}{t('sent')} {date(x.sent_at)}{/if}{#if x.accepted_at}{', '}{t('accepted')} {date(x.accepted_at)}{/if}</p></div><div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(x.total)}</span></span>{#if x.accepted_at}<Badge tone="success" text={t('Accepted by customer')} />{:else}<Badge tone={s[0]} text={t(s[1])} />{/if}</div></a></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="file-text" title={t('No quotations yet.')} />
				{/if}
			</section>
			</div>
			<div class="stack">
			<ManagerCard manager={d.manager} managers={d.managers} canMove={d.can_move} url="/backend/sales/prospects/{d.p.id}/manager" onmoved={() => pd.load(true)} />
			<section class="wz-card">
				<CardHead title={t('Prospect')} />
				{#if d.p.status === 'OPEN' || d.p.status === 'LOST'}
					<form class="stack" onsubmit={save}>
						<label class="wz-field"><span class="wz-label">{t('Type')}</span><select class="wz-input" bind:value={f.customer_type}><option value="ENT">{t('Enterprise (company)')}</option><option value="IND">{t('Personal')}</option></select></label>
						<label class="wz-field"><span class="wz-label">{t('Company / Full Name')}</span><input placeholder="PT Contoh Jaya" class="wz-input" bind:value={f.name} minlength="2" maxlength="200" required /></label>
						<label class="wz-field"><span class="wz-label">{t('Email')}</span><input placeholder="john.doe@example.com" class="wz-input" type="email" bind:value={f.email} maxlength="255" required /></label>
						<label class="wz-field"><span class="wz-label">{t('PIC Name')}</span><input class="wz-input" bind:value={f.pic_name} maxlength="120" required={f.customer_type === 'ENT'} placeholder="John Doe" /></label>
						<label class="wz-field"><span class="wz-label">{t('Mobile No.')}</span><input placeholder="+62 812-0000-0000" class="wz-input" type="tel" bind:value={f.phone} maxlength="32" required /></label>
						<label class="wz-field"><span class="wz-label">{t('Notes (Optional)')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="3" maxlength="2000" bind:value={f.notes}></textarea></label>
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
					</form>
					<div class="wz-danger">
						<span class="wz-danger__label">{t(d.p.status === 'OPEN' ? 'Prospect no longer interested?' : 'Interested again?')}</span>
						{#if d.p.status === 'OPEN'}<button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => (lostOpen = true)}>{t('Mark as Cancelled')}</button>
						{:else}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" disabled={busy} onclick={() => setStatus('OPEN')}>{t('Reopen')}</button>{/if}
					</div>
				{:else}
					<dl class="kv">
						<dt>{t('Type')}</dt><dd>{t(d.p.customer_type === 'ENT' ? 'Enterprise (company)' : 'Personal')}</dd>
						<dt>{t('Email')}</dt><dd>{d.p.email}</dd>
						{#if d.p.pic_name}<dt>{t('PIC Name')}</dt><dd>{d.p.pic_name}</dd>{/if}
						<dt>{t('Mobile No.')}</dt><dd>{d.p.phone}</dd>
						{#if d.p.notes}<dt>{t('Notes')}</dt><dd style="white-space: pre-line">{d.p.notes}</dd>{/if}
					</dl>
				{/if}
			</section>
			</div>
		</div>
	{/if}
</div>

<WzDialog bind:open={lostOpen} danger title={t('Mark this prospect as cancelled?')} yes={t('Mark as Cancelled')} busy={busy} onconfirm={() => setStatus('LOST')} />
