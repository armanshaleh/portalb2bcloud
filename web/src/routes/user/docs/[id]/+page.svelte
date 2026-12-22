<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Dokumen Layanan pelanggan (board kanvas c-doc)
	 * Header: kembali · nomor + lencana · subjudul "jenis dokumen · nomor penawaran"; ikon Unduh PDF.
	 * Desktop: g.gmain 2 kolom: kiri kertas (logo, judul, tabel baris, kv isian, kotak tanda tangan dua pihak),
	 *   kanan: SOF draf → "Isi Formulir" (alamat, peta koordinat, PIC, jadwal, cara bayar OTC) + "Kelengkapan Teknis" (Network);
	 *   disetujui → "Tanda Tangan" (nama + unggah scan / centang setuju); lainnya → Status. Tablet/HP: 1 kolom.
	 * Teks panjang: nilai kv membungkus rata kanan; nama file truncate; tombol aksi rata kanan dan membungkus di HP.
	 */
	import '$lib/pages/c-doc.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date, datetime, idr } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { DOC_KIND, DOC_TITLE, docBadges } from '$lib/docs';
	import { KIND } from '$lib/billing';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Rp from '$lib/wz/Rp.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import MapPicker from '$lib/wz/MapPicker.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { id: string; doc_kind: string; doc_number: string | null; quotation_number: string | null; status: string; service_line: string | null; customer_name: string; customer_type: string; data: Record<string, string>; revision_note: string | null; signed_at: string | null; signed_name: string | null; approved_at: string | null };
	type Item = { description: string; quantity: string; unit_price: number; amount: number; line_kind: string };
	type Data = { doc: Doc; items: Item[]; variant: string };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/user/docs/${id}`);
	let f = $state<Record<string, string>>({});
	async function load(silent = false) {
		await pd.load(silent);
		if (pd.data) {
			const keys = ['install_address', 'site_coords', 'site_pic', 'site_phone', 'install_date', 'install_time', 'tech_ip_mode', 'tech_ipv6', 'tech_jumbo', 'tech_mtu', 'tech_rdns', 'site_name', 'site_building', 'site_device', 'site_backup', 'site_bm', 'site_hours', 'site_rules', 'bgp_asn', 'bgp_asset', 'bgp_prefix', 'bgp_down_asn', 'bgp_down_prefix'];
			const base: Record<string, string> = Object.fromEntries(keys.map((k) => [k, '']));
			f = { ...base, otc_terms: 'FULL', tech_ip_mode: 'Routing', tech_ipv6: 'Tidak', tech_jumbo: 'Tidak', ...pd.data.doc.data };
		}
	}
	onMount(() => load());
	$effect(() => {
		const x = pd.data?.doc;
		if (!x) return;
		setHead(x.doc_number ?? t('Document'), [t(DOC_KIND[x.doc_kind] ?? x.doc_kind), x.quotation_number].filter(Boolean).join(' · '), {
			back: `${base}/user/contracts`, mobileTitle: 'Document Details',
			badges: docBadges(x).slice(0, 1).map(([tone, text]) => ({ tone, text })),
			acts: x.doc_number ? [{ href: `/files/docs/${x.id}/pdf`, icon: 'download', label: t('Download PDF') }] : []
		});
	});
	const d = $derived(pd.data);
	const doc = $derived(d?.doc);
	const fab = $derived(doc?.doc_kind === 'FAB');
	const editing = $derived(fab && doc?.status === 'DRAFT' && 'site_coords' in f);
	const network = $derived(d?.variant === 'NETWORK' || d?.variant === 'TRANSIT');
	const otc = $derived((d?.items ?? []).filter((i) => i.line_kind !== 'MRC').reduce((a, i) => a + i.amount, 0));
	const v = (k: string) => doc?.data?.[k] ?? '';
	const sched = (dt: string, tm: string) => (dt ? `${date(dt)}${tm ? ' · ' + tm : ''}` : '—');
	const kv = $derived.by((): [string, string][] => {
		if (!doc) return [];
		switch (doc.doc_kind) {
			case 'FAB': {
				const out: [string, string][] = [[t('Installation Address'), v('install_address').replace(/\n/g, ', ') || '—'], [t('Coordinates'), v('site_coords') || '—'], [t('Site Contact'), [v('site_pic'), v('site_phone')].filter(Boolean).join(' · ') || '—'], [doc.service_line === 'CLOUD' ? t('Activation Schedule') : t('Installation Schedule'), sched(v('install_date'), v('install_time'))]];
				if (otc > 0 && doc.service_line === 'NETWORK') out.push([t('OTC Payment'), v('otc_terms') === 'STAGED' ? t('Instalments 50% · 30% · 20%') : t('Paid in full')]);
				return out;
			}
			case 'BAA': return [[t('Activated'), date(v('activation_date'))], ...(Number(v('trial_days')) > 0 ? [[t('Trial Until'), date(v('trial_until'))] as [string, string]] : []), ...(v('device_sn') ? [[t('Device SN'), v('device_sn')] as [string, string]] : [])];
			case 'BAST': return [[t('Handover Date'), date(v('handover_date'))]];
			case 'PKS': return [[t('Start'), date(v('start_date'))], [t('Contract'), `${v('contract_months') || 12} ${t('months')}`]];
			default: return [];
		}
	});

	let busy = $state(false);
	async function save(submit: boolean) {
		busy = true;
		const res = await postForm(`/user/docs/${id}`, { ...f, ...(submit ? { submit: '1' } : {}) });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) load(true);
	}
	let signName = $state('');
	let agree = $state(false);
	let scan: HTMLInputElement | undefined = $state();
	let scanName = $state('');
	$effect(() => { if (doc && !signName) signName = doc.signed_name ?? ''; });
	async function sign(e: SubmitEvent) {
		e.preventDefault();
		const fd = new FormData();
		fd.set('name', signName);
		if (doc?.customer_type === 'ENT' && scan?.files?.[0]) fd.set('file', scan.files[0]);
		if (agree) fd.set('agree', '1');
		busy = true;
		const res = await postMultipart(`/user/docs/${id}/sign`, fd);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) load(true);
	}
	const sel = (k: string, opts: string[]) => opts;
</script>

<div class="pg-c-doc" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 420px"></section>
	{:else if d && doc}
		{#if doc.revision_note && doc.status === 'DRAFT'}<WzBanner tone="danger" title={t('Correction requested')}>{doc.revision_note}</WzBanner>{/if}
		<div class="g gmain">
			<div class="stack">
				<div class="paper">
					<div class="paper__top"><img class="paper__logo wz-logo-light" src="/static/brand/wisezone-light.png" alt="Wise Zone" /><img class="paper__logo wz-logo-dark" src="/static/brand/wisezone-dark.png" alt="Wise Zone" /><p class="code">{t(DOC_TITLE[doc.doc_kind] ?? doc.doc_kind)}</p></div>
					{#if d.items.length && (doc.doc_kind === 'FAB' || doc.doc_kind === 'PKS')}
						<div class="wz-table-wrap"><table class="wz-table wz-table--stack">
							<thead><tr><th>{t('Type')}</th><th>{t('Description')}</th><th class="num">{t('Qty')}</th><th class="num">{t('Amount')}</th></tr></thead>
							<tbody>{#each d.items as it, i (i)}<tr><td data-label={t('Type')}>{t(KIND[it.line_kind] ?? it.line_kind)}</td><td data-label={t('Description')}>{it.description}</td><td data-label={t('Qty')} class="num">{Number(it.quantity).toLocaleString('id-ID')}</td><td data-label={t('Amount')} class="num"><Rp v={it.amount} /></td></tr>{/each}</tbody>
						</table></div>
					{/if}
					<dl class="kv">{#each kv as [k, x] (k)}<dt>{k}</dt><dd>{x}</dd>{/each}</dl>
					<div class="f2">
						<div class="sig">PT Arta Teletama Teknologi · {doc.approved_at ? t('approved') : t('awaiting approval')}</div>
						<div class="sig">{doc.customer_name} · {doc.signed_at ? `${t('signed by')} ${doc.signed_name ?? ''}` : t('sign here')}</div>
					</div>
				</div>
			</div>
			<div class="stack">
				{#if editing}
					<section class="wz-card">
						<CardHead title={t('Fill In the Form')} sub={t('Used for the work order schedule and the installation invoice')} />
						<div class="stack">
							<label class="wz-field"><span class="wz-label">{t('Installation Address')}</span><textarea class="wz-input" rows="3" maxlength="400" bind:value={f.install_address}></textarea></label>
							<div class="wz-field">
								<span class="wz-label">{t('Coordinates')}</span>
								<MapPicker bind:value={f.site_coords} />
								<p class="cap" style="margin: 6px 0 0">{t('Click the map or drag the pin to the installation point.')} <span class="code">{f.site_coords || '—'}</span></p>
							</div>
							<div class="f2">
								<label class="wz-field"><span class="wz-label">{t('Site Contact (Name)')}</span><input class="wz-input" maxlength="120" bind:value={f.site_pic} /></label>
								<label class="wz-field"><span class="wz-label">{t('Site Contact Phone')}</span><input class="wz-input" type="tel" maxlength="32" bind:value={f.site_phone} /></label>
							</div>
							<div class="f2">
								<label class="wz-field"><span class="wz-label">{doc.service_line === 'CLOUD' ? t('Preferred Activation Date') : t('Requested Installation Date')}</span><input class="wz-input" type="date" bind:value={f.install_date} /></label>
								<label class="wz-field"><span class="wz-label">{t('Time')} ({t('Optional')})</span><input class="wz-input" type="time" bind:value={f.install_time} /></label>
							</div>
							{#if otc > 0 && doc.service_line === 'NETWORK'}
								<div class="wz-field">
									<span class="wz-label">{t('OTC Payment')}</span>
									<div style="display: flex; flex-direction: column; gap: 8px" role="radiogroup">
										{#each [['FULL', t('Paid in full'), `${idr(otc)} ${t('billed before installation')}`], ['STAGED', t('Instalments 50 · 30 · 20'), `DP ${idr(Math.round(otc / 2))} · ${t('30% after SAC · 20% after SHC')}`]] as [val, b, c] (val)}
											<label style="display: flex; gap: 10px; align-items: center; padding: 10px 12px; border-radius: 12px; border: 1px solid {(f.otc_terms || 'FULL') === val ? 'var(--primary)' : 'var(--line)'}; background: {(f.otc_terms || 'FULL') === val ? 'var(--primary-soft)' : 'transparent'}">
												<input type="radio" name="otc" value={val} bind:group={f.otc_terms} style="margin: 0; flex: none" />
												<span style="min-width: 0"><b style="display: block; font-size: 13.5px">{b}</b><span class="cap">{c}</span></span>
											</label>
										{/each}
									</div>
								</div>
							{/if}
						</div>
					</section>
					{#if network}
						<section class="wz-card">
							<CardHead title={t('Technical Requirements')} sub={t('Filled in by you; our team sets the rest according to the package')} />
							<div class="stack">
								<div class="f2">
									{#if d.variant === 'NETWORK'}
										<label class="wz-field"><span class="wz-label">{t('IP Mode')}</span><select class="wz-input" bind:value={f.tech_ip_mode}>{#each sel('ip', ['Routing', 'Bridge']) as o (o)}<option>{o}</option>{/each}</select></label>
										<label class="wz-field"><span class="wz-label">IPv6</span><select class="wz-input" bind:value={f.tech_ipv6}>{#each ['Tidak', 'Ya'] as o (o)}<option value={o}>{o === 'Ya' ? t('Yes') : t('No')}</option>{/each}</select></label>
									{/if}
									<label class="wz-field"><span class="wz-label">Jumbo Frame</span><select class="wz-input" bind:value={f.tech_jumbo}>{#each ['Tidak', 'Ya'] as o (o)}<option value={o}>{o === 'Ya' ? t('Yes') : t('No')}</option>{/each}</select></label>
									<label class="wz-field"><span class="wz-label">MTU</span><input class="wz-input" inputmode="numeric" maxlength="5" bind:value={f.tech_mtu} placeholder="1500" /></label>
								</div>
								{#if d.variant === 'NETWORK'}
									<label class="wz-field"><span class="wz-label">Reverse DNS (PTR)</span><textarea class="wz-input" rows="3" maxlength="600" bind:value={f.tech_rdns} placeholder="103.255.255.254 mail.example.co.id"></textarea><p class="wz-hint">{t('One per line: IP address, space, host name. At most 5.')}</p></label>
									<div class="f2">
										{#each [['site_name', 'Location Name'], ['site_building', 'Building / Floor / Room'], ['site_device', 'Device Placement'], ['site_backup', 'Backup Contact'], ['site_bm', 'Building Management'], ['site_hours', 'Site Access Hours']] as [k, l] (k)}
											<label class="wz-field"><span class="wz-label">{t(l)}</span><input class="wz-input" maxlength="160" bind:value={f[k]} /></label>
										{/each}
									</div>
									<label class="wz-field"><span class="wz-label">{t('Building Requirements')}</span><input class="wz-input" maxlength="200" bind:value={f.site_rules} /></label>
								{:else}
									<div class="f2">
										<label class="wz-field"><span class="wz-label">ASN</span><input class="wz-input" maxlength="20" bind:value={f.bgp_asn} placeholder="AS64500" /></label>
										<label class="wz-field"><span class="wz-label">AS-SET</span><input class="wz-input" maxlength="80" bind:value={f.bgp_asset} /></label>
									</div>
									<label class="wz-field"><span class="wz-label">{t('Prefix Address')}</span><textarea class="wz-input" rows="2" maxlength="600" bind:value={f.bgp_prefix}></textarea></label>
									<div class="f2">
										<label class="wz-field"><span class="wz-label">{t('Downstream ASN')}</span><input class="wz-input" maxlength="200" bind:value={f.bgp_down_asn} /></label>
										<label class="wz-field"><span class="wz-label">{t('Downstream Prefixes')}</span><input class="wz-input" maxlength="600" bind:value={f.bgp_down_prefix} /></label>
									</div>
									<p class="wz-hint">{t('ASN, AS-SET and every prefix (downstream included) must be registered to their owner at an RIR/NIR with valid route objects and RPKI.')}</p>
								{/if}
							</div>
						</section>
					{/if}
					<div class="row-end">
						<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => save(false)}><Icon name="device-floppy" class="wz-icon" />{t('Save')}</button>
						<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => save(true)}><Icon name="send" class="wz-icon" />{t('Send')}</button>
					</div>
				{:else if doc.status === 'APPROVED'}
					<section class="wz-card">
						<CardHead title={t('Signature')} />
						<form class="stack" onsubmit={sign}>
							<label class="wz-field"><span class="wz-label">{t('Name of the Signer')}</span><input class="wz-input" bind:value={signName} minlength="2" maxlength="120" required /></label>
							{#if doc.customer_type === 'ENT'}
								<label class="wz-field"><span class="wz-label">{t('Signed & Stamped Document')}</span>
									<div class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 10px 12px; background: var(--surface-2); flex-wrap: nowrap">
										<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => scan?.click()}><Icon name="paperclip" class="wz-icon" />{t('Choose File')}</button>
										<span class="cap" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{scanName || t('No file yet')}</span>
									</div>
									<input bind:this={scan} type="file" accept=".pdf,.jpg,.jpeg,.png" hidden onchange={() => (scanName = scan?.files?.[0]?.name ?? '')} />
									<p class="wz-hint">{t('Download the PDF, sign it, stamp it with the company seal, then upload the scan.')}</p>
								</label>
							{:else}
								<label class="check"><input type="checkbox" bind:checked={agree} required /><span>{t('I agree to this document and sign it electronically.')}</span></label>
							{/if}
							<button class="wz-btn wz-btn--primary" type="submit" disabled={busy || (doc.customer_type === 'ENT' && !scanName)}><Icon name="signature" class="wz-icon" />{t('Sign')}</button>
							<a class="wz-btn wz-btn--outline" href="{base}/user/tickets/new?category=GENERAL">{t('Request a Revision')}</a>
						</form>
					</section>
				{:else}
					<section class="wz-card">
						<CardHead title={t('Status')} />
						<p class="muted" style="margin: 0">
							{#if doc.status === 'SIGNED'}{t('Signed')} {datetime(doc.signed_at)}{doc.signed_name ? ` · ${doc.signed_name}` : ''}
							{:else if doc.status === 'PENDING_APPROVAL'}{t('Sent. Our team is checking the form; you will be asked to sign once it is approved.')}
							{:else}{t('This document is not ready yet.')}{/if}
						</p>
					</section>
				{/if}
			</div>
		</div>
	{/if}
</div>
