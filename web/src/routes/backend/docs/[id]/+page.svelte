<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Dokumen Layanan staf (board kanvas doc)
	 * Header: kembali ke Dokumen · nomor + lencana status · "jenis · pelanggan"; ikon Unduh PDF (+ Salinan TTD bila ada).
	 * Desktop g.gmain: kiri = Item (tabel stack) → isian per jenis (SOF: Lokasi Instalasi / formulir; BA: Jadwal & Pembayaran;
	 *   BA ke-2: Perubahan; SAC/SHC/MSA: Rincian), kanan = Riwayat (tl) → Jadwal & Pembayaran (kv-r) → Tindak Lanjut (wz-list)
	 *   → SPK (daftar + Terbitkan SPK) → Tindakan (setujui / minta revisi / catat salinan TTD / batalkan). Tablet/HP: 1 kolom.
	 * Teks panjang: kv membungkus; nomor dokumen mono; tombol rata kanan dan membungkus di HP.
	 */
	import '$lib/pages/c-doc.css';
	import '$lib/pages/doc.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date, datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import { DOC_KIND } from '$lib/docs';
	import { KIND } from '$lib/billing';
	import { docStatus, spkStatus } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import FabForm from '$lib/wz/FabForm.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = Record<string, any> & { id: string; doc_kind: string; doc_number: string | null; status: string; service_line: string | null; customer_name: string; customer_code: string; customer_type: string; data: Record<string, string> };
	type Item = { description: string; quantity: string; unit_price: number; amount: number; line_kind: string };
	type Child = { id: string; doc_number: string | null; doc_kind: string; status: string };
	type Inv = { id: string; number: string; due: string | null; total: number; status: string };
	type Wo = { id: string; wo_number: string; executor: string; vendor_name: string | null; assignees: string | null; scheduled_at: string | null; status: string };
	type Tech = { id: string; name: string; email: string };
	type Data = { doc: Doc; items: Item[]; variant: string; children?: Child[]; invoices?: Inv[]; work_orders?: Wo[]; technicians?: Tech[] | null; can_approve: boolean; paid: boolean };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/docs/${id}`);
	const d = $derived(pd.data);
	const doc = $derived(d?.doc);
	const caps = $derived(session.me?.caps ?? {});
	const v = (k: string) => doc?.data?.[k] ?? '';
	const isBa = $derived(doc?.doc_kind === 'BA');
	const isChange = $derived(isBa && v('change') === '1');
	const later = $derived(['BAA', 'BAST', 'PKS'].includes(doc?.doc_kind ?? ''));
	const draft = $derived(doc?.status === 'DRAFT');
	const otc = $derived((d?.items ?? []).filter((i) => i.line_kind !== 'MRC').reduce((a, i) => a + i.amount, 0));
	const isOrder = $derived(isBa && v('auto') === '1');
	const kindName = $derived(isOrder ? t('Order') : isChange ? t('Service change (BA ke-2)') : t(DOC_KIND[doc?.doc_kind ?? ''] ?? doc?.doc_kind ?? ''));

	let f = $state<Record<string, string>>({});
	let initFor = '';
	$effect(() => {
		if (!doc || initFor === `${doc.id}:${doc.status}`) return;
		initFor = `${doc.id}:${doc.status}`;
		const keys = ['device_list', 'install_address', 'site_coords', 'site_pic', 'site_phone', 'install_date', 'install_time', 'tech_mtu', 'tech_rdns', 'site_name', 'site_building', 'site_device', 'site_backup', 'site_bm', 'site_hours', 'site_rules', 'bgp_asn', 'bgp_asset', 'bgp_prefix', 'bgp_down_asn', 'bgp_down_prefix', 'otc_due_date', 'otc_custom', 'notes', 'activation_date', 'service_detail', 'device_sn', 'device_ip', 'bandwidth', 'public_ip', 'vlan', 'test_optic', 'test_down', 'test_up', 'test_latency', 'test_loss', 'handover_date', 'trial_notes', 'serial_numbers', 'contract_months', 'start_date', 'new_name', 'new_price', 'effective_date', 'otc_amount', 'otc_desc'];
		f = { ...Object.fromEntries(keys.map((k) => [k, ''])), otc_terms: doc.doc_kind === 'FAB' ? 'FULL' : '', tech_ip_mode: 'Routing', tech_ipv6: 'Tidak', tech_jumbo: 'Tidak', otc_interval: '30', with_install: '1', ...doc.data };
		if (!f.otc_terms && doc.doc_kind !== 'FAB') f.otc_terms = 'FULL';
		wo = { ...wo, scheduled_date: doc.data.install_date ?? '', scheduled_time: doc.data.install_time ?? '', site_coords: doc.data.site_coords ?? '' };
	});
	onMount(() => pd.load());
	$effect(() => {
		if (!doc) return;
		const b = docStatus(doc.status);
		const acts = isOrder ? [] : [{ href: `/files/docs/${doc.id}/pdf`, icon: 'download', label: t('Download PDF') }];
		if (doc.signed_original_name) acts.push({ href: `/files/docs/${doc.id}/signed`, icon: 'paperclip', label: t('Signed Copy') });
		const LN: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
		const badges = [{ tone: b[0], text: t(b[1]) }];
		if (doc.service_line && LN[doc.service_line]) badges.push({ tone: 'neutral', text: LN[doc.service_line] });
		setHead(doc.doc_number ?? t('Document'), [kindName, `${doc.customer_name} ${doc.customer_code}`, doc.quotation_number, doc.parent_number].filter(Boolean).join(' · '), { back: `${base}/backend/docs`, mobileTitle: 'Document Details', badges, acts });
	});

	let busy = $state(false);
	async function done(res: { ok: boolean; message?: string }, after?: () => void) {
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { after?.(); initFor = ''; pd.load(true); }
	}
	async function save(submit: boolean) {
		busy = true;
		done(await postForm(`/backend/docs/${id}`, { ...f, ...(submit ? { submit: '1' } : {}) }));
	}
	async function review(action: 'approve' | 'reject') {
		busy = true;
		done(await postForm(`/backend/docs/${id}/review`, action === 'reject' ? { action, note: revNote } : { action }), () => { revOpen = false; revNote = ''; });
	}
	let revOpen = $state(false);
	let revNote = $state('');
	let cancelOpen = $state(false);
	async function cancelDoc() {
		busy = true;
		done(await postForm(`/backend/docs/${id}/cancel`, {}), () => (cancelOpen = false));
	}
	let signOpen = $state(false);
	let signName = $state('');
	let signFile: HTMLInputElement | undefined = $state();
	async function sign() {
		const fd = new FormData();
		fd.set('name', signName);
		if (signFile?.files?.[0]) fd.set('file', signFile.files[0]);
		busy = true;
		done(await postMultipart(`/backend/docs/${id}/sign`, fd), () => (signOpen = false));
	}
	let wo = $state<Record<string, string>>({ executor: 'TEKNISI', vendor_name: '', vendor_pic: '', vendor_phone: '', scheduled_date: '', scheduled_time: '', instructions: '', site_coords: '', materials: '', checklist: '' });
	let woTechs = $state<string[]>([]);
	let woOpen = $state(false);
	async function issueWo() {
		busy = true;
		done(await postForm('/backend/spk', { ...wo, ba_id: id, technicians: woTechs }), () => { woOpen = false; woTechs = []; });
	}
	const termsText = (x: string) => ({ STAGED: t('Termin 50% DP · 30% after BAA · 20% after BAST'), DP70: t('DP 70% · 30% on delivery (BAST)'), HALF: t('2 instalments (50/50)'), CUSTOM: `${v('otc_custom')} % · ${v('otc_interval')} ${t('days apart')}` } as Record<string, string>)[x] ?? t('Paid in full');
	const approver = $derived(isChange && Number(v('new_price') || 0) + Number(v('otc_amount') || 0) >= 10_000_000 ? 'Administrator' : ({ PKS: 'Administrator', BAA: 'NOC Manager / C Level / Administrator' } as Record<string, string>)[doc?.doc_kind ?? ''] ?? 'C Level / Administrator');
	const via: Record<string, string> = { PORTAL: 'in the portal', STAFF: 'uploaded by staff', AUTO: 'automatically' };
	const canIssue = $derived(!!d && d.technicians != null && doc?.status === 'SIGNED' && !!caps.noc_manage && ((d.technicians?.length ?? 0) > 0 || !(d.work_orders?.length)));
</script>

<svelte:head><title>{doc?.doc_number ?? t('Document')} · Wise Zone</title></svelte:head>

<div class="pg-c-doc pg-doc" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 420px"></section>
	{:else if d && doc}
		{#if doc.revision_note && draft}<WzBanner tone="danger" title={t('Please correct:')}>{doc.revision_note}</WzBanner>{/if}
		<div class="g gmain">
			<div class="stack">
				{#if d.items.length}
					<section class="wz-card">
						<CardHead title={t('Items')} />
						<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
							<thead><tr><th>{t('Type')}</th><th>{t('Description')}</th><th class="num">{t('Qty')}</th><th class="num">{t('Amount')}</th></tr></thead>
							<tbody>{#each d.items as it, i (i)}<tr><td data-label={t('Type')}>{t(KIND[it.line_kind] ?? it.line_kind)}</td><td data-label={t('Description')}>{it.description}</td><td data-label={t('Qty')} class="num">{Number(it.quantity).toLocaleString('id-ID')}</td><td data-label={t('Amount')} class="num"><Rp v={it.amount} /></td></tr>{/each}</tbody>
						</table></div>
					</section>
				{/if}
				{#if later}
					<section class="wz-card">
						<CardHead title={t('Details')} />
						{#if draft}
							<div class="stack">
								{#if doc.doc_kind === 'BAA'}
									<label class="wz-field"><span class="wz-label">{t('Activation Date')}</span><input class="wz-input" type="date" bind:value={f.activation_date} /></label>
									<label class="wz-field"><span class="wz-label">{t('Service Details')}</span><textarea class="wz-input" rows="2" maxlength="1000" bind:value={f.service_detail} placeholder={t('e.g. 50 Mbps dedicated, port 3, VLAN 120')}></textarea></label>
									<div class="f2">
										<label class="wz-field"><span class="wz-label">{t('Device Serial Number')}</span><input class="wz-input" maxlength="200" bind:value={f.device_sn} /></label>
										<label class="wz-field"><span class="wz-label">{t('Device IP')}</span><input class="wz-input" maxlength="200" bind:value={f.device_ip} /></label>
									</div>
									<div class="f3">
										<label class="wz-field"><span class="wz-label">{t('Bandwidth')}</span><input class="wz-input" maxlength="80" bind:value={f.bandwidth} placeholder="100 Mbps (1:1)" /></label>
										<label class="wz-field"><span class="wz-label">{t('Public IP')}</span><input class="wz-input" maxlength="80" bind:value={f.public_ip} /></label>
										<label class="wz-field"><span class="wz-label">{t('VLAN')}</span><input class="wz-input" maxlength="80" bind:value={f.vlan} /></label>
									</div>
									<div class="wz-field">
										<span class="wz-label">{t('Activation Test Results (Optional)')}</span>
										<div class="f3">
											{#each [['test_optic', 'Optical attenuation', '-18,6 dBm'], ['test_down', 'Download speed', '100,4 Mbps'], ['test_up', 'Upload speed', '99,8 Mbps'], ['test_latency', 'Latency to IIX', '3 ms'], ['test_loss', 'Packet loss', '0%']] as [k, l, ph] (k)}
												<input class="wz-input" maxlength="80" bind:value={f[k]} placeholder="{t(l)} · {ph}" aria-label={t(l)} />
											{/each}
										</div>
										<p class="wz-hint">{t('Printed on the activation report. Leave empty if not tested.')}</p>
									</div>
								{:else if doc.doc_kind === 'BAST'}
									<label class="wz-field"><span class="wz-label">{t('Handover Date')}</span><input class="wz-input" type="date" bind:value={f.handover_date} /><span class="wz-hint">{t('Monthly billing starts from this date.')}</span></label>
									<label class="wz-field"><span class="wz-label">{t('Trial Notes')}</span><textarea class="wz-input" rows="2" maxlength="2000" bind:value={f.trial_notes} placeholder={t('Adjustments made during the trial')}></textarea>{#if doc.service_line === 'MANAGED'}<span class="wz-hint">{t('For work: one per line, Work | Result.')}</span>{/if}</label>
									<label class="wz-field"><span class="wz-label">{t('Serial Numbers & Warranty')}</span><textarea class="wz-input" rows="2" maxlength="2000" bind:value={f.serial_numbers} placeholder={t('One per line: device — SN — warranty')}></textarea>{#if doc.service_line === 'MANAGED'}<span class="wz-hint">{t('For goods: one per line, Name | Qty | SN | Warranty.')}</span>{/if}</label>
								{:else}
									<div class="f2">
										<label class="wz-field"><span class="wz-label">{t('Contract Length (Months)')}</span><input class="wz-input" type="number" min="1" max="120" bind:value={f.contract_months} /></label>
										<label class="wz-field"><span class="wz-label">{t('Start Date')}</span><input class="wz-input" type="date" bind:value={f.start_date} /></label>
									</div>
								{/if}
								<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea class="wz-input" rows="2" maxlength="1000" bind:value={f.notes}></textarea></label>
								<div class="row-end">
									<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => save(false)}><Icon name="device-floppy" class="wz-icon" />{t('Save')}</button>
									<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => save(true)}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button>
								</div>
							</div>
						{:else}
							<dl class="kv">
								{#if doc.doc_kind === 'BAA'}
									<dt>{t('Activation Date')}</dt><dd>{v('activation_date') ? date(v('activation_date')) : '—'}</dd>
									{#if v('trial_until')}<dt>{t('Trial Until')}</dt><dd>{date(v('trial_until'))}</dd>{:else if Number(v('trial_days')) > 0}<dt>{t('Trial')}</dt><dd>{v('trial_days')} {t('days')}</dd>{/if}
									<dt>{t('Service Details')}</dt><dd>{v('service_detail') || '—'}</dd>
									<dt>{t('Device Serial Number')}</dt><dd>{v('device_sn') || '—'}</dd>
									<dt>{t('Device IP')}</dt><dd>{v('device_ip') || '—'}</dd>
								{:else if doc.doc_kind === 'BAST'}
									<dt>{t('Handover Date')}</dt><dd>{v('handover_date') ? date(v('handover_date')) : '—'}</dd>
									<dt>{t('Trial Notes')}</dt><dd style="white-space: pre-line">{v('trial_notes') || '—'}</dd>
									<dt>{t('Serial Numbers & Warranty')}</dt><dd style="white-space: pre-line">{v('serial_numbers') || '—'}</dd>
								{:else}
									<dt>{t('Contract Length')}</dt><dd>{v('contract_months') || '—'} {t('months')}</dd>
									<dt>{t('Start Date')}</dt><dd>{v('start_date') ? date(v('start_date')) : '—'}</dd>
								{/if}
								{#if v('notes')}<dt>{t('Notes')}</dt><dd>{v('notes')}</dd>{/if}
							</dl>
						{/if}
						{#if v('install_address')}<dl class="kv" style="margin-top: 12px"><dt>{t('Installation Site')}</dt><dd style="white-space: pre-line">{v('install_address')}</dd></dl>{/if}
					</section>
				{:else if isChange}
					<section class="wz-card">
						<CardHead title={t('Change')} />
						<dl class="kv" style="margin-bottom: 12px"><dt>{t('Service')}</dt><dd class="code">{v('service_code')}</dd><dt>{t('Now')}</dt><dd>{v('old_name')} · <Rp v={Number(v('old_price') || 0)} /></dd></dl>
						{#if draft}
							<div class="stack">
								<label class="wz-field"><span class="wz-label">{t('New Service')}</span><input class="wz-input" maxlength="200" bind:value={f.new_name} /></label>
								<div class="f2">
									<label class="wz-field"><span class="wz-label">{t('New Monthly Price')}</span><input class="wz-input" inputmode="numeric" bind:value={f.new_price} /></label>
									<label class="wz-field"><span class="wz-label">{t('Effective Date')}</span><input class="wz-input" type="date" bind:value={f.effective_date} /></label>
								</div>
								<p class="wz-hint">{t('Upgrade: from today, the difference is billed pro-rata. Downgrade: from the 1st of next month.')}</p>
								<div class="f2">
									<label class="wz-field"><span class="wz-label">{t('One-Time Fee (Optional)')}</span><input class="wz-input" inputmode="numeric" bind:value={f.otc_amount} /></label>
									<label class="wz-field"><span class="wz-label">{t('One-Time Fee Description')}</span><input class="wz-input" maxlength="200" bind:value={f.otc_desc} /></label>
									<label class="wz-field"><span class="wz-label">{t('Instalments')}</span><select class="wz-input" bind:value={f.otc_terms}><option value="FULL">{t('Paid in full')}</option><option value="HALF">{t('2 instalments (50/50)')}</option><option value="CUSTOM">{t('Custom percentages')}</option></select></label>
									<label class="wz-field"><span class="wz-label">{t('Payment Date of the One-Time Fee')}</span><input class="wz-input" type="date" bind:value={f.otc_due_date} /></label>
									{#if f.otc_terms === 'CUSTOM'}
										<label class="wz-field"><span class="wz-label">{t('Custom Split (%)')}</span><input class="wz-input" maxlength="40" bind:value={f.otc_custom} placeholder="30,70" /></label>
										<label class="wz-field"><span class="wz-label">{t('Days Between Instalments')}</span><input class="wz-input" type="number" min="1" max="180" bind:value={f.otc_interval} /></label>
									{/if}
								</div>
								<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea class="wz-input" rows="2" maxlength="1000" bind:value={f.notes}></textarea></label>
								<div class="row-end">
									<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => save(false)}><Icon name="device-floppy" class="wz-icon" />{t('Save')}</button>
									<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => save(true)}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button>
								</div>
							</div>
						{:else}
							<dl class="kv">
								<dt>{t('New Service')}</dt><dd>{v('new_name')} · <Rp v={Number(v('new_price') || 0)} /></dd>
								<dt>{t('Type')}</dt><dd>{Number(v('new_price') || 0) >= Number(v('old_price') || 0) ? t('Upgrade') : t('Downgrade')}</dd>
								<dt>{t('Effective Date')}</dt><dd>{date(v('effective_date'))}</dd>
								{#if Number(v('otc_amount') || 0) > 0}<dt>{t('One-Time Fee')}</dt><dd><Rp v={Number(v('otc_amount'))} />{v('otc_desc') ? ` · ${v('otc_desc')}` : ''}</dd>{/if}
								{#if v('notes')}<dt>{t('Notes')}</dt><dd>{v('notes')}</dd>{/if}
							</dl>
						{/if}
					</section>
				{:else if isBa}
					{#if draft}
						<section class="wz-card">
							<CardHead title={t('Schedule & Payment')} />
							<div class="stack">
								<div class="f2">
									<label class="wz-field"><span class="wz-label">{t('Installation Date')}</span><input class="wz-input" type="date" bind:value={f.install_date} /></label>
									<label class="wz-field"><span class="wz-label">{t('Time (WIB)')}</span><input class="wz-input" type="time" bind:value={f.install_time} /></label>
								</div>
								<label class="wz-field"><span class="wz-label">{t('OTC Payment Date')}</span><input class="wz-input" type="date" bind:value={f.otc_due_date} /><span class="wz-hint">{t('Due date of the first (or only) instalment.')}</span></label>
								<label class="wz-field"><span class="wz-label">{t('Instalments')}</span>
									<select class="wz-input" bind:value={f.otc_terms}>
										<option value="FULL">{t('Paid in full')}</option>
										<option value="STAGED">{t('Termin 50% DP · 30% after BAA · 20% after BAST')}</option>
										{#if doc.service_line === 'MANAGED'}<option value="DP70">{t('DP 70% · 30% on delivery (BAST)')}</option>{/if}
										<option value="HALF">{t('2 instalments (50/50)')}</option>
										<option value="CUSTOM">{t('Custom percentages')}</option>
									</select></label>
								{#if f.otc_terms === 'CUSTOM'}
									<div class="f2">
										<label class="wz-field"><span class="wz-label">{t('Custom Split (%)')}</span><input class="wz-input" maxlength="40" bind:value={f.otc_custom} placeholder="30,70" /></label>
										<label class="wz-field"><span class="wz-label">{t('Days Between Instalments')}</span><input class="wz-input" type="number" min="1" max="180" bind:value={f.otc_interval} /></label>
									</div>
								{/if}
								{#if doc.service_line === 'MANAGED'}
									<div class="wz-field" role="radiogroup" aria-label={t('Scope')}>
										<span class="wz-label">{t('Scope')}</span>
										<label class="check"><input type="radio" value="1" bind:group={f.with_install} /> {t('With installation / work (work order → BAA → BAST)')}</label>
										<label class="check"><input type="radio" value="0" bind:group={f.with_install} /> {t('Goods only (handover without work order)')}</label>
									</div>
								{/if}
								<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea class="wz-input" rows="2" maxlength="1000" bind:value={f.notes}></textarea></label>
								<div class="row-end">
									<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => save(false)}><Icon name="device-floppy" class="wz-icon" />{t('Save')}</button>
									<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => save(true)}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button>
								</div>
							</div>
						</section>
					{/if}
					<section class="wz-card">
						<CardHead title={t(doc.service_line === 'CLOUD' ? 'Service Location' : 'Installation Site')} />
						<dl class="kv">
							{#if doc.service_line === 'CLOUD'}<dt>{t('Data Center Location')}</dt><dd>Data Center Wise Cloud</dd>{#if v('device_list')}<dt>{t('Device List')}</dt><dd style="white-space: pre-line">{v('device_list')}</dd>{/if}{:else}
							<dt>{t('Address')}</dt><dd style="white-space: pre-line">{v('install_address') || '—'}</dd>
							{#if v('site_coords')}<dt>{t('Coordinates')}</dt><dd><span class="code">{v('site_coords')}</span><br /><a class="wz-btn wz-btn--link wz-btn--sm" style="padding: 0; min-height: 0" href="https://www.google.com/maps?q={v('site_coords').replace(/ /g, '')}" target="_blank" rel="noopener">{t('Open in Maps')}</a></dd>{/if}{/if}
							<dt>{t('Site Contact')}</dt><dd>{v('site_pic') || '—'}</dd>
							{#if v('site_phone')}<dt>{t('Phone')}</dt><dd>{v('site_phone')}</dd>{/if}
						</dl>
					</section>
				{:else if draft}
					<FabForm bind:f variant={d.variant} serviceLine={doc.service_line} {otc} colo={(d.items ?? []).some((i) => /colocation/i.test(i.description))} />
					<div class="row-end">
						<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => save(false)}><Icon name="device-floppy" class="wz-icon" />{t('Save')}</button>
						<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => save(true)}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button>
					</div>
				{:else}
					<section class="wz-card">
						<CardHead title={t(doc.service_line === 'CLOUD' ? 'Service Location' : 'Installation Site')} />
						<dl class="kv">
							<dt>{t('Address')}</dt><dd style="white-space: pre-line">{v('install_address') || '—'}</dd>
							{#if v('site_coords')}<dt>{t('Coordinates')}</dt><dd><span class="code">{v('site_coords')}</span><br /><a class="wz-btn wz-btn--link wz-btn--sm" style="padding: 0; min-height: 0" href="https://www.google.com/maps?q={v('site_coords').replace(/ /g, '')}" target="_blank" rel="noopener">{t('Open in Maps')}</a></dd>{/if}
							<dt>{t('Site Contact')}</dt><dd>{v('site_pic') || '—'}</dd>
							<dt>{t('Phone')}</dt><dd>{v('site_phone') || '—'}</dd>
							{#if v('install_date')}<dt>{t('Schedule')}</dt><dd>{date(v('install_date'))}{v('install_time') ? ` · ${v('install_time')} WIB` : ''}</dd>{/if}
							{#if otc > 0 && doc.service_line === 'NETWORK'}<dt>{t('Installation Fee Payment')}</dt><dd>{v('otc_terms') === 'STAGED' ? t('Instalments 50% · 30% · 20%') : t('Paid in full')}</dd>{/if}
						</dl>
					</section>
				{/if}
			</div>

			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('History')} />
					<div class="tl">
						<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!doc.approved_at}><Icon name={doc.approved_at ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{doc.approved_at ? t('Approved') : doc.status === 'CANCELLED' ? t('Cancelled') : doc.status === 'PENDING_APPROVAL' ? t('Pending Approval') : t('Approval')}</p><p class="cap">{doc.approved_at ? datetime(doc.approved_at) : '—'}</p></div></div>
						<div class="tl__step"><span class="tl__dot" class:tl__dot--todo={!doc.signed_at}><Icon name={doc.signed_at ? 'check' : 'clock'} class="wz-icon" /></span><div><p class="tl__t">{doc.signed_at ? t('Signed') : t('Signature')}</p><p class="cap">{#if doc.signed_at}{datetime(doc.signed_at)}{doc.signed_name ? ` · ${doc.signed_name}` : ''}{via[doc.signed_via] ? ` · ${t(via[doc.signed_via])}` : ''}{:else}{doc.status === 'APPROVED' ? t("Waiting for the customer's signature.") : '—'}{/if}</p></div></div>
					</div>
				</section>

				{#if isBa && !isChange && !draft}
					<section class="wz-card">
						<CardHead title={t('Schedule & Payment')} />
						<dl class="kv kv-r" style="grid-template-columns: auto minmax(0, 1fr)">
							<dt>{t('Installation Schedule')}</dt><dd>{v('install_date') ? date(v('install_date')) : '—'}{v('install_time') ? ` · ${v('install_time')}` : ''}</dd>
							<dt>{t('OTC Payment Date')}</dt><dd>{v('otc_due_date') ? date(v('otc_due_date')) : '—'}</dd>
							<dt>{t('Instalments')}</dt><dd>{termsText(v('otc_terms'))}</dd>
							{#if v('notes')}<dt>{t('Notes')}</dt><dd>{v('notes')}</dd>{/if}
						</dl>
					</section>
				{/if}

				{#if d.children?.length || d.invoices?.length}
					<section class="wz-card">
						<CardHead title={t('Follow-Up')} />
						<ul class="wz-list">
							{#each d.children ?? [] as c (c.id)}
								{@const b = docStatus(c.status)}
								<li><a class="wz-lrow" href="{base}/backend/docs/{c.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{c.doc_number ?? '—'}</p><p class="wz-lrow__meta">{t(DOC_KIND[c.doc_kind] ?? c.doc_kind)}</p></div><div class="wz-lrow__end"><Badge tone={b[0]} text={t(b[1])} /></div></a></li>
							{/each}
							{#each d.invoices ?? [] as i (i.id)}
								{@const b = docStatus(i.status)}
								<li><a class="wz-lrow" href="{base}/backend/billing/{i.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{i.number}</p><p class="wz-lrow__meta">{t('OTC invoice')}{i.due ? ` · ${t('due')} ${date(i.due)}` : ''} · <Rp v={i.total} /></p></div><div class="wz-lrow__end"><Badge tone={b[0]} text={t(b[1])} /></div></a></li>
							{/each}
						</ul>
					</section>
				{/if}

				{#if d.work_orders?.length || d.technicians?.length || canIssue}
					<section class="wz-card">
						<CardHead title={t('Work Orders (SPK)')}>
							{#if canIssue}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" onclick={() => (woOpen = true)}><Icon name="plus" class="wz-icon" />{t('Issue a Work Order')}</button>{/if}
						</CardHead>
						{#if d.work_orders?.length}
							<ul class="wz-list">
								{#each d.work_orders as w (w.id)}
									{@const b = spkStatus(w.status)}
									<li><a class="wz-lrow" href="{base}/backend/spk/{w.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{w.wo_number}</p><p class="wz-lrow__meta">{w.executor === 'VENDOR' ? `${w.vendor_name ?? ''} (${t('vendor')})` : w.assignees || '—'}{w.scheduled_at ? ` · ${datetime(w.scheduled_at)}` : ''}</p></div><div class="wz-lrow__end"><Badge tone={b[0]} text={t(b[1])} /></div></a></li>
								{/each}
							</ul>
						{:else}<p class="cap" style="margin: 0">{t('No work order yet.')}</p>{/if}
						{#if d.technicians?.length && !d.paid}<WzBanner tone="warning">{t('The first invoice (DP or OTC) is not paid yet. Only C Level or the Administrator can issue the work order now.')}</WzBanner>{/if}
					</section>
				{/if}

				{#if doc.status !== 'SIGNED' && doc.status !== 'CANCELLED'}
					<section class="wz-card">
						<CardHead title={t('Actions')} />
						<div class="stack">
							{#if doc.status === 'PENDING_APPROVAL'}
								{#if d.can_approve}
									<div class="row-end">
										<button class="wz-btn wz-btn--outline" type="button" onclick={() => (revOpen = true)}><Icon name="pencil" class="wz-icon" />{t('Request Revision')}</button>
										<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => review('approve')}><Icon name="check" class="wz-icon" />{t('Approve & Issue')}</button>
									</div>
								{:else}<p class="cap" style="margin: 0">{t('Waiting for approval by')} {t(approver)}.</p>{/if}
							{:else if draft}
								<p class="cap" style="margin: 0">{later || isChange ? t('Fill in the details, then submit for approval.') : isBa ? t('Fill in the installation schedule and the OTC payment, then submit it for approval.') : t('Waiting for the installation site. The customer can fill it in the portal, or you can fill it in here.')}</p>
							{:else if doc.status === 'APPROVED'}
								<p class="cap" style="margin: 0">{t("Waiting for the customer's signature.")}</p>
								<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" onclick={() => { signName = ''; signOpen = true; }}><Icon name="upload" class="wz-icon" />{t('Record the Signed Copy')}</button></div>
							{/if}
							{#if caps.approve}
								<div class="row-end" style="border-top: 1px solid var(--line); padding-top: 12px"><button class="wz-btn wz-btn--danger-link wz-btn--sm" type="button" onclick={() => (cancelOpen = true)}><Icon name="ban" class="wz-icon" />{t('Cancel Document')}</button></div>
							{/if}
						</div>
					</section>
				{/if}
			</div>
		</div>
	{/if}
</div>

<WzDialog bind:open={revOpen} title={t('Request Revision')} desc={t('What must be corrected (shown to the customer)')} yes={t('Send')} busy={busy} onconfirm={() => { if (revNote.trim()) review('reject'); }}>
	<label class="wz-field"><span class="wz-label">{t('What needs to change?')}</span><textarea class="wz-input" rows="3" maxlength="1000" required bind:value={revNote}></textarea></label>
</WzDialog>

<WzDialog bind:open={cancelOpen} danger title={t('Cancel this document?')} desc={doc ? `${doc.doc_number ?? kindName} · ${doc.customer_name}` : ''} yes={t('Cancel Document')} busy={busy} onconfirm={cancelDoc} />

<WzDialog bind:open={signOpen} title={t('Record the Signed Copy')} desc={t('Recorded in the audit trail as uploaded by you.')} yes={t('Save')} busy={busy} onconfirm={() => { if (signName.trim().length >= 2) sign(); }}>
	<label class="wz-field"><span class="wz-label">{t('Name of the Person Signing')}</span><input class="wz-input" minlength="2" maxlength="120" required bind:value={signName} /></label>
	<label class="wz-field"><span class="wz-label">{doc?.customer_type === 'ENT' ? t('Signed & Stamped Scan') : t('Proof of Approval (Optional)')}</span><input class="wz-input" bind:this={signFile} type="file" accept=".pdf,.jpg,.jpeg,.png" required={doc?.customer_type === 'ENT'} /></label>
</WzDialog>

<WzDialog bind:open={woOpen} wide title={t('Issue a Work Order')} desc={doc?.doc_number ?? ''} yes={t('Issue Work Order')} busy={busy} onconfirm={issueWo}>
	<div class="wz-field" role="radiogroup" aria-label={t('Done by')}>
		<span class="wz-label">{t('Done by')}</span>
		<label class="check"><input type="radio" value="TEKNISI" bind:group={wo.executor} /> {t('Our teknisi')}</label>
		<label class="check"><input type="radio" value="VENDOR" bind:group={wo.executor} /> {t('A vendor (recorded by NOC)')}</label>
	</div>
	{#if wo.executor === 'TEKNISI'}
		<div class="wz-field">
			<span class="wz-label">{t('Teknisi')}</span>
			{#each d?.technicians ?? [] as tk (tk.id)}<label class="check"><input type="checkbox" value={tk.id} bind:group={woTechs} /> {tk.name} <span class="cap">{tk.email}</span></label>
			{:else}<p class="cap">{t('No teknisi accounts yet. Add one in Users & clients with the Teknisi role.')}</p>{/each}
		</div>
	{:else}
		<label class="wz-field"><span class="wz-label">{t('Vendor Name')}</span><input class="wz-input" maxlength="120" bind:value={wo.vendor_name} /></label>
		<div class="f2">
			<label class="wz-field"><span class="wz-label">{t('Vendor PIC')}</span><input class="wz-input" maxlength="120" bind:value={wo.vendor_pic} /></label>
			<label class="wz-field"><span class="wz-label">{t('Vendor Phone')}</span><input class="wz-input" type="tel" maxlength="32" bind:value={wo.vendor_phone} /></label>
		</div>
	{/if}
	<div class="f2">
		<label class="wz-field"><span class="wz-label">{t('Schedule Date')}</span><input class="wz-input" type="date" bind:value={wo.scheduled_date} /></label>
		<label class="wz-field"><span class="wz-label">{t('Time (WIB)')}</span><input class="wz-input" type="time" bind:value={wo.scheduled_time} /></label>
	</div>
	<label class="wz-field"><span class="wz-label">{t('Instructions')}</span><textarea class="wz-input" rows="2" maxlength="2000" bind:value={wo.instructions}></textarea></label>
	<label class="wz-field"><span class="wz-label">{t('Site Coordinates (Optional)')}</span><input class="wz-input" maxlength="60" placeholder="-6.208815, 106.829437" bind:value={wo.site_coords} /></label>
	<label class="wz-field"><span class="wz-label">{t('Devices / Materials')}</span><textarea class="wz-input" rows="3" maxlength="6000" placeholder="ONT ZTE F670L | 1 | ZTE123456" bind:value={wo.materials}></textarea><span class="wz-hint">{t('One per line: Name | Qty | SN. Leave the SN empty if there is none.')}</span></label>
	<label class="wz-field"><span class="wz-label">{t('Work Checklist')}</span><textarea class="wz-input" rows="3" maxlength="4000" bind:value={wo.checklist}></textarea><span class="wz-hint">{t('One task per line. Printed as tick boxes on the work order.')}</span></label>
</WzDialog>
