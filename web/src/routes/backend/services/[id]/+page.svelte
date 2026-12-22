<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Layanan staf (board kanvas service / service-pending / service-suspended / service-trial)
	 * Header: kembali · kode layanan + lencana · "pelanggan". Banner ditangguhkan / pelanggan belum aktif.
	 * g.g2: kiri Status (masa uji coba, SAC/SHC, periode tagihan, Aktifkan, zona bahaya Tangguhkan/Hentikan) + Perubahan
	 *   Layanan (upgrade/downgrade); kanan Rincian & Inventaris (form). Bawah: Riwayat Tiket.
	 */
	import '$lib/pages/service.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, datetime, label } from '$lib/format';
	import { postForm } from '$lib/api';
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
	import MoneyInput from '$lib/wz/MoneyInput.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type S = Record<string, any> & { id: string; status: string; service_code: string; service_name: string; customer_id: string; customer_code: string; customer_name: string; customer_status: string; unit_price: number; setup_fee: number; billing_cycle: string };
	type Trial = { held: boolean; open_tickets: number; activation: string; day: number; days_total: number; until: string; auto_date: string; bast_id: string };
	type Data = { s: S; products: { id: string; code: string; name: string }[]; prorata: number | null; pending: { name: string; price: number; from: string } | null; changes: { id: string; number: string; new_name: string; effective: string; status: string }[]; tickets: { id: string; subject: string; no: string | null; created_at: string; status: string }[]; trial: Trial | null; open_ticket: [string, string] | null };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/services/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const s = $derived(d?.s);
	const SL: Record<string, [string, string]> = { ACTIVE: ['success', 'Active'], SUSPENDED: ['danger', 'Suspended'], TERMINATED: ['neutral', 'Terminated'], PENDING_ACTIVATION: ['warning', 'Pending Activation'] };
	const CYC: Record<string, string> = { MONTHLY: 'Monthly', QUARTERLY: 'Quarterly', ANNUALLY: 'Annually' };
	$effect(() => {
		if (!s) return;
		const b = SL[s.status] ?? ['neutral', s.status];
		setHead(s.service_code, `${s.customer_code} · ${s.customer_name}`, { back: `${base}/backend/services`, mobileTitle: 'Service', badges: [{ tone: b[0], text: b[1] }], btns: [{ href: `/backend/customers/${s.customer_id}`, icon: 'user', label: 'Open Customer', reload: true }] });
	});
	const KEYS = ['product_id', 'service_line', 'service_name', 'billing_cycle', 'unit_price', 'setup_fee', 'vlan', 'rack', 'u_position', 'ip_addresses', 'next_invoice_date', 'notes'];
	let f = $state<Record<string, string>>({});
	let setupBilled = $state(false);
	let init = '';
	$effect(() => {
		if (!s || init === s.id + s.status) return;
		init = s.id + s.status;
		f = Object.fromEntries(KEYS.map((k) => [k, s[k] != null ? String(s[k]) : '']));
		setupBilled = !!s.setup_billed;
	});
	let busy = $state(false);
	async function post(url: string, body: Record<string, string | undefined>, after?: () => void) {
		busy = true;
		const res = await postForm(url, body);
		busy = false;
		dlg = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { after?.(); pd.load(true); }
	}
	let dlg = $state('');
	let open = $state(false);
	$effect(() => { open = !!dlg; });
	let ch = $state({ new_name: '', new_price: '', otc_amount: '', otc_desc: '' });
	let chOpen = $state(false);
	const caps = $derived(session.me?.caps ?? {});
</script>

<div class="pg-service" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g2"><section class="wz-card wz-skel" style="height: 420px"></section><section class="wz-card wz-skel" style="height: 420px"></section></div>
	{:else if d && s}
		{#if s.status === 'SUSPENDED'}<WzBanner tone="danger" icon="ban" title={t('Service suspended')}>{t('Suspended since')} {datetime(s.suspended_at)}.</WzBanner>{/if}
		{#if s.customer_status !== 'VERIFIED' && ['PENDING_ACTIVATION', 'SUSPENDED'].includes(s.status)}
			<WzBanner tone="warning" icon="alert-triangle">{t('The customer account is')} <b style="display: inline">{label(s.customer_status)}</b>{t('. Re-activate the customer (and clear overdue invoices) before activating this service.')}</WzBanner>
		{/if}
		<div class="g g2">
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Status')} />
					{#if d.trial?.held}<WzBanner tone="warning" icon="alert-triangle">{t('Automatic SHC on hold:')} {#if d.open_ticket}<a href="{base}/backend/tickets/{d.open_ticket[0]}">{d.open_ticket[1]}</a>{:else}{d.trial.open_tickets} {t('ticket(s)')}{/if} {t('is still open. After the ticket is closed, the trial is extended by 3 days.')}</WzBanner>{/if}
					<dl class="kv">
						<dt>{t('Created')}</dt><dd>{datetime(s.created_at)}</dd>
						<dt>{t(d.trial ? 'Activated (SAC)' : 'Activated')}</dt><dd>{d.trial ? date(d.trial.activation) : s.activated_at ? datetime(s.activated_at) : '—'}</dd>
						{#if d.trial}
							<dt>{t('Trial')}</dt><dd>{#if d.trial.held}{t('Extended · ticket open')}{:else}{t('Day')} {d.trial.day} {t('of')} {d.trial.days_total} · {t('until')} {date(d.trial.until)}{/if}</dd>
							<dt>SHC</dt><dd>{#if d.trial.held}{t('On hold')}{:else}{t('Automatic')} {date(d.trial.auto_date)}{/if} · <a href="/backend/docs/{d.trial.bast_id}" data-sveltekit-reload>{t('open')}</a></dd>
						{/if}
						{#if s.suspended_at}<dt>{t('Suspended')}</dt><dd>{datetime(s.suspended_at)}</dd>{/if}
						{#if s.terminated_at}<dt>{t('Terminated')}</dt><dd>{datetime(s.terminated_at)}</dd>{/if}
						<dt>{t('Next Invoice Period')}</dt><dd>{s.next_invoice_date ? date(s.next_invoice_date) : d.trial ? t(d.trial.held ? 'Waiting for SHC' : 'From the SHC date') : '—'}</dd>
					</dl>
					{#if d.prorata != null}<p class="cap">{t('If activated today, the first-month pro-rata charge is')} <b>{idr(d.prorata)}</b>.</p>{/if}
					{#if ['PENDING_ACTIVATION', 'SUSPENDED'].includes(s.status)}<div class="row-end"><button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => post(`/backend/services/${s.id}/status`, { action: 'activate' })}><Icon name="player-play" class="wz-icon" />{t(s.status === 'SUSPENDED' ? 'Activate Again' : 'Activate')}</button></div>{/if}
					{#if s.status !== 'TERMINATED'}
						<div class="wz-danger"><span class="wz-danger__label">{t('Danger zone')}</span>
							{#if s.status === 'ACTIVE'}<button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => (dlg = 'suspend')}><Icon name="player-pause" class="wz-icon" />{t('Suspend')}</button>{/if}
							<button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => (dlg = 'terminate')}><Icon name="x" class="wz-icon" />{t('Terminate')}</button>
						</div>
					{/if}
				</section>
				{#if s.status === 'ACTIVE' || d.changes.length || d.pending}
					<section class="wz-card" id="change">
						<CardHead title={t('Service Change')} />
						{#if d.pending}<WzBanner tone="info" icon="info-circle">{t('Scheduled change')}: <b style="display: inline">{d.pending.name}</b> · {idr(d.pending.price)} {t('from')} {date(d.pending.from)}</WzBanner>{/if}
						{#if d.changes.length}<ul class="wz-list">{#each d.changes as c (c.id)}{@const b = docStatus(c.status)}<li><a class="wz-lrow" href="/backend/docs/{c.id}" data-sveltekit-reload><div style="min-width: 0"><p class="wz-lrow__title code">{c.number}</p><p class="wz-lrow__meta">→ {c.new_name} · {t('effective')} {date(c.effective)}</p></div><div class="wz-lrow__end"><Badge tone={b[0]} text={t(b[1])} /></div></a></li>{/each}</ul>{/if}
						{#if s.status === 'ACTIVE' && (caps.noc || caps.sales)}
							{#if !chOpen && d.changes.length}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" style="width: max-content" onclick={() => (chOpen = true)}><Icon name="plus" class="wz-icon" />{t('Upgrade / Downgrade')}</button>
							{:else}
								<form class="stack" onsubmit={(e) => { e.preventDefault(); post(`/backend/services/${s.id}/change`, ch, () => { ch = { new_name: '', new_price: '', otc_amount: '', otc_desc: '' }; chOpen = false; }); }}>
									<p class="cap">{t('Now')}: {s.service_name} · {idr(s.unit_price)} / {t('month')}. {t('An upgrade can start right away (difference billed pro-rata); a downgrade starts on the 1st of next month.')}</p>
									<div class="f2">
										<label class="wz-field"><span class="wz-label">{t('New Service')}</span><input class="wz-input" bind:value={ch.new_name} maxlength="200" required /></label>
										<label class="wz-field"><span class="wz-label">{t('New Monthly Price')}</span><MoneyInput bind:value={ch.new_price} required /></label>
										<label class="wz-field"><span class="wz-label">{t('One-Time Fee (Optional)')}</span><MoneyInput bind:value={ch.otc_amount} /></label>
										<label class="wz-field"><span class="wz-label">{t('One-Time Fee Description')}</span><input class="wz-input" bind:value={ch.otc_desc} maxlength="200" /></label>
									</div>
									<div class="row-end"><button class="wz-btn wz-btn--primary wz-btn--sm" type="submit" disabled={busy}>{t('Create Change')}</button></div>
								</form>
							{/if}
						{/if}
					</section>
				{/if}
			</div>
			<section class="wz-card">
				<CardHead title={t('Details & Inventory')} />
				{#if s.status === 'TERMINATED'}
					<dl class="kv">
						<dt>{t('Name')}</dt><dd>{s.service_name}</dd><dt>{t('Cycle')}</dt><dd>{t(CYC[s.billing_cycle] ?? s.billing_cycle)}</dd>
						<dt>{t('Price')}</dt><dd>{idr(s.unit_price)}</dd><dt>{t('Setup Fee')}</dt><dd>{idr(s.setup_fee)}</dd>
						<dt>{t('Rack / U')}</dt><dd>{s.rack || '—'} {s.u_position || ''}</dd><dt>IP</dt><dd>{s.ip_addresses || '—'}</dd><dt>VLAN</dt><dd>{s.vlan || '—'}</dd>
					</dl>
					<p class="cap">{t('Terminated services are read-only.')}</p>
				{:else}
					<form class="stack" onsubmit={(e) => { e.preventDefault(); post(`/backend/services/${s.id}`, { ...f, setup_billed: setupBilled ? '1' : undefined }); }}>
						<label class="wz-field"><span class="wz-label">{t('Product')}</span><select class="wz-input" bind:value={f.product_id}><option value="">{t('— Custom service —')}</option>{#each d.products as p (p.id)}<option value={p.id}>{p.code} · {p.name}</option>{/each}</select></label>
						<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" bind:value={f.service_line}><option value="CLOUD">Wise Cloud</option><option value="NETWORK">Wise Network</option><option value="MANAGED">Wise Managed</option></select></label>
						<label class="wz-field"><span class="wz-label">{t('Service Name')}</span><input class="wz-input" bind:value={f.service_name} maxlength="160" required /></label>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Billing Cycle')}</span><select class="wz-input" bind:value={f.billing_cycle}>{#each Object.entries(CYC) as [c, l] (c)}<option value={c}>{t(l)}</option>{/each}</select></label>
							<label class="wz-field"><span class="wz-label">{t('Price / Month')}</span><MoneyInput bind:value={f.unit_price} required /></label>
							<label class="wz-field"><span class="wz-label">{t('Setup Fee')}</span><MoneyInput bind:value={f.setup_fee} /></label>
							<label class="wz-field"><span class="wz-label">VLAN</span><input class="wz-input" bind:value={f.vlan} maxlength="60" /></label>
							<label class="wz-field"><span class="wz-label">{t('Rack')}</span><input class="wz-input" bind:value={f.rack} maxlength="60" /></label>
							<label class="wz-field"><span class="wz-label">{t('U Position')}</span><input class="wz-input" bind:value={f.u_position} maxlength="60" /></label>
						</div>
						<label class="wz-field"><span class="wz-label">{t('IP Addresses')}</span><input class="wz-input" bind:value={f.ip_addresses} maxlength="500" /></label>
						<label class="wz-field"><span class="wz-label">{t('Next Invoice Period Starts')}</span><input class="wz-input" type="date" bind:value={f.next_invoice_date} /><p class="wz-hint">{t('Recurring invoices are created automatically before this date. Empty = not billed automatically.')}</p></label>
						<label class="row" style="gap: 8px"><input type="checkbox" bind:checked={setupBilled} /> {t('Setup fee already invoiced')}</label>
						<label class="wz-field"><span class="wz-label">{t('Notes (Internal)')}</span><textarea class="wz-input" rows="2" maxlength="2000" bind:value={f.notes}></textarea></label>
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save Changes')}</button></div>
					</form>
				{/if}
			</section>
		</div>
		<section class="wz-card">
			<CardHead title={t('Ticket History')} sub="{d.tickets.length} {t('tickets')}" />
			{#if d.tickets.length}<ul class="wz-list">{#each d.tickets as tk (tk.id)}{@const b = docStatus(tk.status)}<li><a class="wz-lrow" href="{base}/backend/tickets/{tk.id}"><div style="min-width: 0"><p class="wz-lrow__title">{tk.subject}</p><p class="wz-lrow__meta"><span class="code">{tk.no ?? '—'}</span> · {datetime(tk.created_at)}</p></div><div class="wz-lrow__end"><Badge tone={b[0]} text={t(b[1])} /></div></a></li>{/each}</ul>
			{:else}<p class="muted">{t('No tickets linked to this service yet.')}</p>{/if}
		</section>
	{/if}
</div>

{#if dlg === 'suspend'}
	<WzDialog bind:open onclose={() => (dlg = '')} danger title="{t('Suspend service')} {s?.service_code}?" desc={t('The customer is notified. It can be activated again.')} yes={t('Suspend')} busy={busy} onconfirm={() => s && post(`/backend/services/${s.id}/status`, { action: 'suspend' })} />
{:else if dlg === 'terminate'}
	<WzDialog bind:open onclose={() => (dlg = '')} danger title="{t('Terminate service')} {s?.service_code}?" desc={t('The service stops for good and billing ends. This cannot be undone.')} code={s?.service_code ?? ''} yes={t('Terminate')} busy={busy} onconfirm={() => s && post(`/backend/services/${s.id}/status`, { action: 'terminate' })} />
{/if}
