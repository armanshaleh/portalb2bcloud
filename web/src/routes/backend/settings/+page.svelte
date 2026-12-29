<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pengaturan (board kanvas settings / settings-pay / settings-email / settings-sk), hanya Administrator/Direktur
	 * Satu kartu: wz-tabsx (Perusahaan · Pembayaran · Email · S&K Penawaran; jadi dropdown bila tidak muat, HP selalu dropdown).
	 * Perusahaan: set-g 2 kolom (Telepon maks 4 | Website + NPWP; Email Sales | Billing, Finance | Procurement, Legal), kotak 3 kantor
	 *   of-g, kaki wz-foot (Terakhir Diubah kiri, Simpan Pengaturan kanan). Pembayaran: pay-sec Rekening (2 textarea) + Jatuh Tempo
	 *   (pay-t), kaki sama. Email: banner Sistem, nr-g (Tes Sistem | Jeda Antar Email), mb-g kartu mailbox, Antrean Email (belum terkirim:
	 *   cari + Per Halaman, tabel stack Masuk Antrean/Kepada/Subjek/Akun, pager). S&K: komponen QuoteTerms.
	 * Tablet/HP: semua 1 kolom; alamat kantor textarea 4 baris; nilai panjang membungkus.
	 */
	import { keepTab, tabFrom } from '$lib/tabs';
	import '$lib/pages/settings.css';
	import '$lib/pages/settings-pay.css';
	import '$lib/pages/settings-email.css';
	import '$lib/pages/settings-sk.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import type { PagerData } from '$lib/pager';
	import Icon from '$lib/components/Icon.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Pager from '$lib/wz/Pager.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';
	import QuoteTerms, { type Tpl } from '$lib/wz/QuoteTerms.svelte';

	type S = { phone: string; email_billing: string; email_sales: string; email_finance: string; email_procurement: string; email_legal: string; website: string; npwp: string; legal_name: string; peering_asn: string; interconnect_points: string; partner_bhp_pct: string; partner_uso_pct: string; noc_phone: string; noc_email: string; escalation: string; payment_info: string; payment_info_personal: string; due_cloud: number; due_network: number; due_managed: number; due_merged: number };
	type Mb = { key: string; address: string; enabled: boolean; host: string; port: number; security: string; username: string; saved_pw: boolean; active: boolean };
	type Q = { to_addr: string; subject: string; mailbox: string | null; via: string | null; status: string; attempts: number; last_error: string | null; created_at: string };
	type Data = { s: S; phones: string[]; offices: { label: string; address: string }[]; updated_at: string | null; updated_by: string | null; mailboxes: Mb[]; noreply: { from: string } | null; queue: Q[]; queued: number; interval_secs: number; qpager: PagerData; quote_terms: Tpl[]; maintenance: { on: boolean; until: string; note: string } };

	const TABS = ['company', 'payments', 'email', 'terms'];
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { terms: 'quotation-terms' };
	let tab = $state(tabFrom(page.url, TABS, TABS.includes(page.url.hash.slice(1)) ? page.url.hash.slice(1) : page.url.searchParams.has('sk') ? 'terms' : 'company', NAMES_URL));
	let q = $state('');
	let qPage = $state(1);
	let qPer = $state(25);
	const pd = new PageData<Data>(() => `/backend/settings?status=QUEUED&q=${encodeURIComponent(q)}&page=${qPage}&per=${qPer}`);
	const d = $derived(pd.data);
	onMount(() => pd.load());
	$effect(() => setHead(t('Settings'), t('Letterhead, payment accounts and payment terms')));
	function pickTab(k: string) { keepTab(k, NAMES_URL); }

	let f = $state<Record<string, string>>({});
	let phones = $state<string[]>(['']);
	let points = $state<string[]>([]);
	let offices = $state<{ label: string; address: string }[]>([]);
	let mbs = $state<Record<string, Record<string, string | boolean>>>({});
	let interval = $state('2');
	let mt = $state({ on: false, until: '', note: '' });
	let testTo = $state('');
	let initKey = '';
	$effect(() => {
		if (!d) return;
		const k = `${d.updated_at}`;
		if (initKey === k) return;
		initKey = k;
		const s = d.s;
		f = { website: s.website, npwp: s.npwp, legal_name: s.legal_name ?? '', peering_asn: s.peering_asn ?? '', partner_bhp_pct: s.partner_bhp_pct ?? '', partner_uso_pct: s.partner_uso_pct ?? '', noc_phone: s.noc_phone ?? '', noc_email: s.noc_email ?? '', escalation: s.escalation ?? '', email_sales: s.email_sales, email_billing: s.email_billing, email_finance: s.email_finance, email_procurement: s.email_procurement, email_legal: s.email_legal, payment_info: s.payment_info ?? '', payment_info_personal: s.payment_info_personal ?? '', due_cloud: String(s.due_cloud), due_network: String(s.due_network), due_managed: String(s.due_managed), due_merged: String(s.due_merged) };
		phones = d.phones.length ? [...d.phones] : [''];
		points = (d.s.interconnect_points ?? '').split(',').map((x) => x.trim()).filter(Boolean);
		offices = d.offices.map((o) => ({ ...o }));
		mbs = Object.fromEntries(d.mailboxes.map((m) => [m.key, { enabled: m.enabled, host: m.host, port: String(m.port), security: m.security, username: m.username, password: '', clear_password: false }]));
		interval = String(d.interval_secs);
		mt = { ...d.maintenance };
		if (!testTo) testTo = session.me?.user.email ?? '';
	});

	let busy = $state('');
	async function act(k: string, url: string, body: Record<string, string | string[] | boolean | undefined>) {
		busy = k;
		const res = await postForm(url, body);
		busy = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { initKey = ''; pd.load(true); }
	}
	function saveSettings() {
		const body: Record<string, string | string[]> = { ...f, office_label: offices.map((o) => o.label), office_address: offices.map((o) => o.address) };
		// Koma adalah pemisah di penyimpanan, jadi tidak boleh ada di dalam nama titik.
		body.interconnect_points = points.map((x) => x.replaceAll(',', ' ').trim()).filter(Boolean).join(', ');
		[0, 1, 2, 3].forEach((i) => (body[`phone${i + 1}`] = phones[i] ?? ''));
		act('settings', '/backend/settings', body);
	}
	function saveMb(key: string) {
		const m = mbs[key];
		act(`mb-${key}`, `/backend/settings/smtp/${key}`, { enabled: m.enabled ? '1' : undefined, host: String(m.host), port: String(m.port), security: String(m.security), username: String(m.username), password: String(m.password), clear_password: m.clear_password ? '1' : undefined });
	}
	const MB_LABEL: Record<string, string> = { billing: 'Billing', sales: 'Sales', finance: 'Finance', procurement: 'Procurement', legal: 'Legal' };
	let qTimer: ReturnType<typeof setTimeout> | undefined;
	function search() { clearTimeout(qTimer); qTimer = setTimeout(() => { qPage = 1; pd.load(true); }, 300); }
</script>


{#snippet foot()}
	<div class="wz-foot" style="flex-wrap: wrap; justify-content: flex-end">
		{#if d?.updated_at}<div class="wz-foot__total"><span>{t('Last Changed')}</span><b style="font-size: 13px">{datetime(d.updated_at)}{d.updated_by ? ` · ${d.updated_by}` : ''}</b></div>
		{:else}<span class="wz-badge wz-badge--warning" title={t('Nothing has been saved here yet, so documents use the values from the server configuration. Save once to keep them here.')}>{t('Using server defaults')}</span>{/if}
		<button class="wz-btn wz-btn--primary" type="submit" disabled={busy === 'settings'}><Icon name="device-floppy" class="wz-icon" />{t('Save Settings')}</button>
	</div>
{/snippet}

<div class="pg-settings pg-settings-pay pg-settings-email pg-settings-sk" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 520px"></section>
	{:else if d}
		<section class="wz-card">
			<Tabs fit={410} bind:value={tab} onchange={pickTab} items={[{ key: 'company', label: t('Company') }, { key: 'payments', label: t('Payments') }, { key: 'email', label: t('Email') }, { key: 'terms', label: t('Quotation Terms') }]} />

			{#if tab === 'company'}
				<form onsubmit={(e) => { e.preventDefault(); saveSettings(); }}>
					<div class="set-g">
						<label class="set-f"><span class="wz-label">{t('Company Legal Name')}</span><input placeholder="PT Arta Teletama Teknologi" class="wz-input" maxlength="120" bind:value={f.legal_name} /><p class="cap">{t('Printed on every document and email.')}</p></label>
						<label class="set-f"><span class="wz-label">{t('Company NPWP')}</span><input class="wz-input" data-kind="npwp" maxlength="16" inputmode="numeric" placeholder="0000000000000000" bind:value={f.npwp} /><p class="cap">{t('Printed on enterprise invoices, subscription forms and purchase orders.')}</p></label>
						<label class="set-f"><span class="wz-label">{t('Website')}</span><input placeholder="www.example.com" class="wz-input" minlength="3" maxlength="100" required bind:value={f.website} /></label>
						<label class="set-f"><span class="wz-label">{t('Our Peering ASN')}</span><input placeholder="AS64500" class="wz-input" maxlength="60" bind:value={f.peering_asn} /><p class="cap">{t('Printed on IP Transit subscription forms and activation certificates.')}</p></label>
						<div class="set-f">
							<p class="wz-label">{t('Interconnection points')}</p>
							<div style="display: flex; flex-direction: column; gap: 8px">
								<div class="tel-g">
									{#each points as _, i (i)}
										<div style="display: flex; gap: 8px"><input placeholder="CYBER1" style="flex: 1 1 auto; min-width: 0" class="wz-input" maxlength="40" aria-label="{t('Interconnection points')} {i + 1}" bind:value={points[i]} />
											<button class="wz-iconbtn" type="button" aria-label={t('Remove point')} onclick={() => (points = points.filter((_, j) => j !== i))}><Icon name="x" class="wz-icon" /></button></div>
									{/each}
								</div>
								<div><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (points = [...points, ''])}><Icon name="plus" class="wz-icon" />{t('Interconnection point')}</button></div>
							</div>
							<p class="cap">{t('Offered as point A on orders, service requests and coverage checks, and printed on Wise Network quotations.')}</p>
						</div>
						<div class="set-f">
							<p class="wz-label">{t('Phone')}</p>
							<div style="display: flex; flex-direction: column; gap: 8px">
								<div class="tel-g">
									{#each phones as _, i (i)}
										<div style="display: flex; gap: 8px"><input placeholder="+62 21-0000-0000" style="flex: 1 1 auto; min-width: 0" class="wz-input" type="tel" maxlength="30" required={i === 0} aria-label="{t('Phone')} {i + 1}" bind:value={phones[i]} />
											<button class="wz-iconbtn" type="button" aria-label={t('Remove number')} disabled={phones.length === 1} onclick={() => (phones = phones.filter((_, j) => j !== i))}><Icon name="x" class="wz-icon" /></button></div>
									{/each}
								</div>
								{#if phones.length < 4}<div><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (phones = [...phones, ''])}><Icon name="plus" class="wz-icon" />{t('Number')}</button></div>{/if}
							</div>
							<p class="cap">{t('Max 4 numbers. All numbers are printed on the letterhead, separated by “ / ”.')}</p>
						</div>
						{#each [['email_sales', 'Sales Email', 'Sender and letterhead of quotations; customer replies arrive here.'], ['email_billing', 'Billing Email', 'Sender and letterhead of invoices and due-date reminders.'], ['email_finance', 'Finance Email', 'Sender and letterhead of receipts and tax invoices.'], ['email_procurement', 'Procurement Email', 'Sender and letterhead of purchase orders to vendors.'], ['email_legal', 'Legal Email', 'Sender and letterhead of subscription forms, work orders, certificates and agreements.']] as [k, l, h] (k)}
							<label class="set-f"><span class="wz-label">{t(l)}</span><input class="wz-input" type="email" maxlength="120" required={k === 'email_billing'} placeholder={k === 'email_billing' ? 'billing@example.com' : f.email_billing || 'billing@example.com'} bind:value={f[k]} /><p class="cap">{t(h)}</p></label>
						{/each}
						<label class="set-f"><span class="wz-label">{t('BHP Remittance (%)')}</span><input class="wz-input" inputmode="decimal" maxlength="6" placeholder="0" bind:value={f.partner_bhp_pct} /><p class="cap">{t('Printed on Internet Partnership subscription forms.')}</p></label>
						<label class="set-f"><span class="wz-label">{t('USO Remittance (%)')}</span><input class="wz-input" inputmode="decimal" maxlength="6" placeholder="0" bind:value={f.partner_uso_pct} /><p class="cap">{t('Printed on Internet Partnership subscription forms.')}</p></label>
					</div>
					<div class="of-wrap">
						<div><p class="wz-label">{t('Fault Contacts & Escalation')}</p><p class="cap">{t('Printed on the handover certificate (SHC). Empty phone and email fall back to the company phone and legal email.')}</p></div>
						<div class="set-g" style="padding: 0">
							<label class="set-f"><span class="wz-label">{t('24-Hour Fault Phone')}</span><input class="wz-input" maxlength="60" placeholder="0800-000-000" bind:value={f.noc_phone} /></label>
							<label class="set-f"><span class="wz-label">{t('Fault Email')}</span><input class="wz-input" type="email" maxlength="120" placeholder="noc@example.com" bind:value={f.noc_email} /></label>
						</div>
						<label class="set-f"><span class="wz-label">{t('Escalation Levels')}</span><textarea class="wz-input" rows="4" maxlength="800" placeholder={t('One level per line: Person in charge | Mobile number | Escalate after')} bind:value={f.escalation}></textarea><p class="cap">{t('Max 6 levels, e.g. NOC helpdesk | 0812-0000-0000 | 15 minutes.')}</p></label>
					</div>
					<div class="of-wrap">
						<div><p class="wz-label">{t('Office Addresses')}</p><p class="cap">{t('Max 3 offices. Every address is printed in the footer of each document exactly as typed (up to 4 lines per address). Office names can be changed; leave an address empty to hide that office.')}</p></div>
						<div class="of-g">
							{#each offices as o, i (i)}
								<div class="of-c"><div class="of-h"><input placeholder="Head Office" class="wz-input" aria-label="{t('Office Name')} {i + 1}" maxlength="40" bind:value={o.label} /></div><textarea placeholder={t('Jl. Contoh No. 1, South Jakarta')} class="wz-input" rows="4" maxlength="300" aria-label="{t('Address')} {i + 1}" bind:value={o.address}></textarea></div>
							{/each}
						</div>
					</div>
					{@render foot()}
				</form>
				<form class="of-wrap" onsubmit={(e) => { e.preventDefault(); act('mt', '/backend/settings/maintenance', { on: mt.on ? '1' : undefined, until: mt.until, note: mt.note }); }}>
					<div style="display: flex; justify-content: space-between; gap: 12px; align-items: flex-start">
						<div><p class="wz-label">{t('Maintenance Mode')}</p><p class="cap">{t('Customers and visitors see the maintenance page. Only the Administrator and C-level can still use the portal.')}</p></div>
						{#if d.maintenance.on}<Badge tone="warning" text={t('Active')} />{/if}
					</div>
					<label class="check"><input type="checkbox" bind:checked={mt.on} /><span>{t('Turn on maintenance mode')}</span></label>
					<div class="set-g" style="padding: 0">
						<label class="set-f"><span class="wz-label">{t('Estimated Finish')}</span><input class="wz-input" maxlength="40" required={mt.on} placeholder="03:00 WIB" bind:value={mt.until} /></label>
						<label class="set-f"><span class="wz-label">{t('Notes (optional)')}</span><input class="wz-input" maxlength="200" placeholder={t('Example: system upgrade')} bind:value={mt.note} /></label>
					</div>
					<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy === 'mt'}><Icon name="device-floppy" class="wz-icon" />{t('Save')}</button></div>
				</form>
			{:else if tab === 'payments'}
				<form onsubmit={(e) => { e.preventDefault(); saveSettings(); }}>
					<div class="pay-sec"><h3>{t('Payment Accounts')}</h3><p class="cap">{t('One account per line, e.g. “BCA [NOMOR REKENING] a.n. PT Arta Teletama Teknologi”. Only the Administrator and the Director can see this section.')}</p>
						<div class="set-g" style="padding: 0">
							<label class="wz-field"><span class="wz-label">{t('Enterprise (with Tax Invoice)')}</span><textarea placeholder={t('Bank Contoh, account 000-000-0000, on behalf of PT Contoh Jaya')} class="wz-input" rows="4" maxlength="1000" bind:value={f.payment_info}></textarea><p class="wz-hint">{t('Company accounts, max 2 accounts.')}</p></label>
							<label class="wz-field"><span class="wz-label">{t('Personal (Without Tax Invoice)')}</span><textarea placeholder={t('Bank Contoh, account 000-000-0000, on behalf of John Doe')} class="wz-input" rows="4" maxlength="1000" bind:value={f.payment_info_personal}></textarea><p class="wz-hint">{t("The director's personal accounts, max 4 accounts.")}</p></label>
						</div></div>
					<div class="pay-sec"><h3>{t('Payment Terms')}</h3><p class="cap">{t('Days from the issue date until an invoice is due.')}</p>
						<div class="pay-t">
							{#each [['due_cloud', 'Wise Cloud'], ['due_network', 'Wise Network'], ['due_managed', 'Wise Managed'], ['due_merged', 'Merged Invoice']] as [k, l] (k)}
								<label class="wz-field"><span class="wz-label">{t(l)}</span><div class="pay-ig"><input placeholder="7" class="wz-input" type="number" min="1" max="90" required bind:value={f[k]} /><span>{t('days')}</span></div></label>
							{/each}
						</div></div>
					<div style="margin-top: 20px">{@render foot()}</div>
				</form>
			{:else if tab === 'email'}
				<div class="stack" style="margin-top: 16px">
					{#if d.noreply}
						<WzBanner tone="info" icon="info-circle" title="{t('System')} · {d.noreply.from}">{t('Sends invitations, password resets, notifications, and the emails of any mailbox below that is not active. This address is set in the server and cannot be changed here.')}</WzBanner>
					{:else}
						<WzBanner tone="danger" icon="alert-triangle" title={t('No-reply is not configured')}>{t('Set SMTP_HOST, SMTP_PORT, SMTP_USERNAME, SMTP_PASSWORD and SMTP_FROM in the server environment. Until then invitations, password resets and notifications cannot be emailed.')}</WzBanner>
					{/if}
					<div class="nr-g">
						{#if d.noreply}
							<form class="nr" onsubmit={(e) => { e.preventDefault(); act('test-nr', '/backend/settings/noreply/test', { to: testTo }); }}><label class="wz-field"><span class="wz-label">{t('Test System: Send to')}</span>
								<div class="ig"><input placeholder="john.doe@example.com" class="wz-input" type="email" maxlength="255" required bind:value={testTo} /><button class="wz-btn wz-btn--outline" type="submit" disabled={busy === 'test-nr'}><Icon name="send" class="wz-icon" />{t('Send Test')}</button></div>
								<p class="wz-hint">{t('Sends a short test email through the System account.')}</p></label></form>
						{/if}
						<form class="nr" onsubmit={(e) => { e.preventDefault(); act('interval', '/backend/settings/email-interval', { interval_secs: interval }); }}><label class="wz-field"><span class="wz-label">{t('Seconds Between Emails (per Account)')}</span>
							<div class="ig"><input placeholder="5" class="wz-input" type="number" min="1" max="60" required bind:value={interval} /><span class="cap" style="align-self: center">{t('seconds')}</span><button class="wz-btn wz-btn--outline" type="submit" disabled={busy === 'interval'}>{t('Save')}</button></div>
							<p class="wz-hint">{t('Every email waits in a queue and goes out at most one per account every this many seconds (1–60). Failed emails are retried up to 5 times.')}</p></label></form>
					</div>
					<div class="sec-h"><h3>{t('Company Mailboxes')}</h3><span class="cap">{t('Failed emails are recorded in the Audit Log')}</span></div>
					<div class="mb-g">
						{#each d.mailboxes as m (m.key)}
							{@const v = mbs[m.key]}
							{#if v}
								<form class="mb" onsubmit={(e) => { e.preventDefault(); saveMb(m.key); }}>
									<div class="mb-h"><div style="min-width: 0"><h3>{t(MB_LABEL[m.key] ?? m.key)}</h3><p class="cap">{m.address}</p></div>{#if m.active}<Badge tone="success" text={t('Own Mailbox')} />{:else}<Badge tone="info" text={t('Via System')} />{/if}</div>
									<label class="check"><input type="checkbox" bind:checked={v.enabled as boolean} /><span>{t('Send from this mailbox')}</span></label>
									{#if v.enabled}
										<div class="f3"><label class="wz-field" style="grid-column: span 2"><span class="wz-label">{t('Host')}</span><input class="wz-input" maxlength="255" placeholder="mail.wise.net.id" autocomplete="off" bind:value={v.host as string} /></label>
											<label class="wz-field"><span class="wz-label">{t('Port')}</span><input class="wz-input" placeholder="465" type="number" min="1" max="65535" bind:value={v.port as string} /></label></div>
										<label class="wz-field"><span class="wz-label">{t('Security')}</span><select class="wz-input" bind:value={v.security as string}><option value="starttls">STARTTLS (587)</option><option value="tls">SSL/TLS (465)</option><option value="none">{t('None (local relay)')}</option></select></label>
										<div class="f2"><label class="wz-field"><span class="wz-label">{t('Username')}</span><input class="wz-input" maxlength="255" placeholder={m.address} autocomplete="off" bind:value={v.username as string} /></label>
											<label class="wz-field"><span class="wz-label">{t('Password')}</span><input class="wz-input" type="password" maxlength="255" autocomplete="new-password" placeholder={m.saved_pw ? t('Saved — leave empty to keep') : ''} bind:value={v.password as string} /></label></div>
										{#if m.saved_pw}<label class="check"><input type="checkbox" bind:checked={v.clear_password as boolean} /><span>{t('Remove the Saved Password')}</span></label>{/if}
									{:else}
										<p class="cap">{t('Emails from this address go out through the System until this mailbox is enabled.')}</p>
									{/if}
									<div class="mb-act">
										<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" disabled={busy === `test-${m.key}`} onclick={() => act(`test-${m.key}`, `/backend/settings/smtp/${m.key}/test`, {})}><Icon name="send" class="wz-icon" />{t('Send Test')}</button>
										<button class="wz-btn wz-btn--primary wz-btn--sm" type="submit" disabled={busy === `mb-${m.key}`}><Icon name="check" class="wz-icon" />{t('Save')}</button>
									</div>
								</form>
							{/if}
						{/each}
					</div>
					<p class="cap">{t('Passwords are stored encrypted and never shown again. Empty username = log in with the mailbox address.')}</p>
					<div class="sec-h"><h3>{t('Email Queue')}</h3><span class="cap">{d.queued} {t('waiting')}</span></div>
					<div class="lt-bar q-bar">
						<div class="row" style="flex: 1 1 auto; min-width: 0"><input class="wz-input" type="search" placeholder={t('Search recipient or subject')} aria-label={t('Search recipient or subject')} bind:value={q} oninput={search} /></div>
						<Pager perOnly p={d.qpager} onper={(n) => { qPer = n; qPage = 1; pd.load(true); }} />
					</div>
					{#if d.queue.length}
						<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
							<thead><tr><th>{t('Queued At')}</th><th>{t('To')}</th><th>{t('Subject')}</th><th>{t('Account')}</th></tr></thead>
							<tbody>{#each d.queue as r, i (i)}<tr><td data-label={t('Queued At')} class="nowrap">{datetime(r.created_at)}</td><td data-label={t('To')} style="word-break: break-all">{r.to_addr}</td><td data-label={t('Subject')}>{r.subject}{#if r.attempts}<span class="cap">{' · '}{r.attempts}× {t('attempts')}</span>{/if}</td><td data-label={t('Account')} class="nowrap">{r.via || r.mailbox || t('System')}</td></tr>{/each}</tbody>
						</table></div>
						<Pager p={d.qpager} onpage={(n) => { qPage = n; pd.load(true); }} />
					{:else}
						<p class="cap" style="margin: 0">{q ? t('No emails found.') : t('No emails waiting. Sent emails leave the queue.')}</p>
					{/if}
				</div>
			{:else}
				<div style="margin-top: 16px"><QuoteTerms templates={d.quote_terms} back="/backend/settings" onchanged={() => pd.load(true)} /></div>
			{/if}
		</section>
	{/if}
</div>
