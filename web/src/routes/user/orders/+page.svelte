<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pesan Layanan (board kanvas c-orders / c-orders-basic / c-inquiry)
	 * Tab Katalog / Permintaan Layanan (+jumlah; HP jadi select).
	 * Katalog: g.gside — kiri kartu "Pesanan Baru" (Layanan, f2 Jumlah + Siklus, isian lokasi sesuai kategori, Target Aktif, Lampiran, Catatan, cap harga final, Kirim lebar penuh);
	 *   kanan "Pesanan Saya" (wz-list: produk × jumlah, "siklus · tanggal · SPH/catatan", lencana status).
	 *   Level Dasar: banner peringatan di atas grid + kartu kanan "Level Verifikasi" (lini aktif/terkunci, tombol Lengkapi).
	 * Permintaan Layanan: kiri form (Lini Layanan, Kebutuhan, Jenis layanan dari kategori, isian lokasi, Target Aktif, Lampiran dropzone) ; kanan "Permintaan Saya".
	 * Tablet/HP: satu kolom, form di atas.
	 */
	import '$lib/pages/c-orders-basic.css';
	import SiteFields from '$lib/wz/SiteFields.svelte';
	import '$lib/pages/c-inquiry.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Product = { id: string; name: string; unit_price: number; setup_fee: number; service_line: string | null; location_need: string | null };
	type Category = { id: string; name: string; service_line: string; location_need: string };
	type Order = { product_name: string; quantity: number; billing_cycle: string; location: string; point_a: string; point_b: string; target: string; created_at: string; notes: string | null; review_note: string | null; doc_number: string | null; status: string };
	type Inq = { service_line: string; need: string; location: string; target: string; status: string; review_note: string | null; doc_number: string | null; attachment_name: string | null; created_at: string };
	type Data = { products: Product[]; orders: Order[]; inquiries: Inq[]; verified: boolean; categories: Category[]; interconnect_points: string[]; level: string | null; needs_advanced: boolean };
	const pd = new PageData<Data>(() => '/user/orders');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	let tab = $state(page.url.searchParams.get('tab') === 'inquiry' ? 'inquiry' : 'catalog');
	$effect(() => setHead(t('Order Service'), t(tab === 'inquiry' ? 'Needs outside the catalogue' : 'Request a new service')));
	const switchTab = (k: string) => goto(k === 'inquiry' ? '?tab=inquiry' : '?', { replaceState: true, keepFocus: true, noScroll: true });

	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	// Isian lama berupa teks bebas ditampilkan apa adanya.
	const targetText = (v: string) => (/^\d{4}-\d{2}-\d{2}$/.test(v) ? date(v) : v);
	const CYCLE: Record<string, string> = { MONTHLY: 'Monthly', QUARTERLY: 'Quarterly', ANNUALLY: 'Annually' };
	const STATUS: Record<string, [string, string]> = { PENDING_APPROVAL: ['warning', 'Pending'], OPEN: ['warning', 'Pending'], APPROVED: ['success', 'Approved'], QUOTED: ['success', 'Quoted'], REJECTED: ['danger', 'Rejected'] };
	const st = (s: string) => STATUS[s] ?? ['neutral', s];
	const locked = (p: Product) => !!d?.needs_advanced && (p.service_line === 'CLOUD' || p.service_line === 'NETWORK');
	const open = $derived((d?.products ?? []).filter((p) => !locked(p)));
	const lockedLines = $derived([...new Set((d?.products ?? []).filter(locked).map((p) => p.service_line as string))]);
	// Pesanan Baru: pilih lini dahulu, baru layanannya.
	const openLines = $derived(Object.keys(LINE).filter((l) => open.some((p) => p.service_line === l)));
	let pickedLine = $state('');
	const orderLine = $derived(openLines.includes(pickedLine) ? pickedLine : (openLines[0] ?? ''));
	const offered = $derived(open.filter((p) => p.service_line === orderLine));

	let busy = $state(false);
	let sent = $state(0); // mengosongkan isian lokasi & lampiran sesudah terkirim
	let product = $state('');
	const productNeed = $derived(open.find((p) => p.id === product)?.location_need ?? 'NONE');
	let line = $state('NETWORK');
	let category = $state('');
	const kinds = $derived((d?.categories ?? []).filter((c) => c.service_line === line));
	const chosen = $derived(kinds.find((c) => c.id === category) ?? kinds[0]);
	const inquiryNeed = $derived(chosen?.location_need ?? (line === 'NETWORK' ? 'FIBER' : line === 'MANAGED' ? 'OPTIONAL' : 'NONE'));
	async function send(e: SubmitEvent, url: string) {
		e.preventDefault();
		const el = e.currentTarget as HTMLFormElement;
		busy = true;
		const res = await postMultipart(url, new FormData(el));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { el.reset(); product = ''; pickedLine = ''; line = 'NETWORK'; category = ''; sent += 1; pd.load(true); }
	}
</script>

<div class={tab === 'inquiry' ? 'pg-c-inquiry' : 'pg-c-orders-basic'} style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<Tabs fit={270} bind:value={tab} onchange={switchTab} items={[{ key: 'catalog', label: t('Catalogue') }, { key: 'inquiry', label: t('Service Inquiry'), count: d?.inquiries.length ?? 0 }]} />
		{#if pd.loading && !d}
			<div class="g gside"><section class="wz-card wz-skel" style="height: 360px"></section><section class="wz-card wz-skel" style="height: 360px"></section></div>
		{:else if d && !d.verified}
			<WzBanner tone="warning" title={t('Ordering opens once your account is verified.')}><a href="{base}/user/dashboard" style="font-weight: 600">{t('Complete verification')}</a></WzBanner>
		{:else if d && tab === 'catalog'}
			{#if d.needs_advanced}
				<WzBanner tone="warning" title={t('Wise Cloud & Wise Network are not available yet')}>{t('Your account is at Basic Verification, so it can only order Wise Managed. Complete Advanced Verification to order Wise Cloud and Wise Network.')} <a href="{base}/user/verification" style="font-weight: 600">{t('Complete now')}</a></WzBanner>
			{/if}
			<div class="g gside">
				<section class="wz-card">
					<CardHead title={t('New Order')} />
					<form class="stack" onsubmit={(e) => send(e, '/user/orders')}>
						<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" value={orderLine} onchange={(e) => { pickedLine = e.currentTarget.value; product = ''; }}>{#each openLines as l (l)}<option value={l}>{LINE[l]}</option>{/each}{#each lockedLines as l (l)}<option disabled>{LINE[l]} ({t('needs Advanced Verification')})</option>{/each}</select></label>
							<label class="wz-field"><span class="wz-label">{t('Service')}</span>
							<select class="wz-input" name="product_id" bind:value={product} required>
								<option value="">{t('Choose a service…')}</option>
								{#each offered as p (p.id)}<option value={p.id}>{p.name} · {idr(p.unit_price)}{t('/mo')}{#if p.setup_fee} + setup {idr(p.setup_fee)}{/if}</option>{/each}
								
							</select>
						</label>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Quantity')}</span><input placeholder="1" class="wz-input" type="number" min="1" max="1000" name="quantity" value="1" required /></label>
							<label class="wz-field"><span class="wz-label">{t('Billing Cycle')}</span><select class="wz-input" name="billing_cycle">{#each Object.entries(CYCLE) as [k, v] (k)}<option value={k}>{t(v)}</option>{/each}</select></label>
						</div>
						{#key sent}<SiteFields need={productNeed} points={d.interconnect_points} />{/key}
						<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea class="wz-input" name="notes" rows="3" maxlength="1000" placeholder={t('Example: install a patch cord in rack A-12')}></textarea></label>
						<p class="cap">{t('Final price, VAT and setup fees are stated in the quotation.')}</p>
						<div class="row-end"><button class="wz-btn wz-btn--primary grow" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Submit Order')}</button></div>
					</form>
				</section>
				<div class="stack">
					{#if d.needs_advanced}
						<section class="wz-card">
							<CardHead title={t('Verification Level')} sub={t('Determines which service lines you can order')}><Badge tone="info" text={t('Basic')} /></CardHead>
							<div class="lv-head"><span class="lv-ic"><Icon name="shield-check" class="wz-icon" /></span><div><b>{t('Basic Verified')}</b><span>{t('Can order Wise Managed.')}</span></div></div>
							<div class="lv-lines">
								<div class="on"><Icon name="circle-check" class="wz-icon" />Wise Managed</div>
								<div class="off"><Icon name="lock" class="wz-icon" />Wise Cloud</div>
								<div class="off"><Icon name="lock" class="wz-icon" />Wise Network</div>
							</div>
							<div class="row-end" style="margin-top: 12px"><a class="wz-btn wz-btn--primary" href="{base}/user/verification" style="color: var(--primary-ink)"><Icon name="shield-check" class="wz-icon" />{t('Complete Advanced Verification')}</a></div>
						</section>
					{/if}
					{#if d.orders.length || !d.needs_advanced}
						<section class="wz-card">
							<CardHead title={t('My Orders')} sub="{d.orders.length} {t('orders')}" />
							{#if d.orders.length}
								<ul class="wz-list">
									{#each d.orders as o, i (i)}
										{@const s = st(o.status)}
										<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{o.product_name} × {o.quantity}</p><p class="wz-lrow__meta">{t(CYCLE[o.billing_cycle] ?? o.billing_cycle)} · {date(o.created_at)}{#if o.location && !o.location.startsWith('Titik interkoneksi ')}{' · '}{o.location}{/if}{#if o.point_a}{' · '}{t('Point A')}: {o.point_a}{/if}{#if o.point_b}{' · '}{t('Point B')}: {o.point_b}{/if}{#if o.target}{' · '}{t('Target Active')} {targetText(o.target)}{/if}{#if o.doc_number}{' · '}{t('Quotation')} <span class="code">{o.doc_number}</span>{:else if o.review_note || o.notes}{' · '}{o.review_note || o.notes}{/if}</p></div><div class="wz-lrow__end"><Badge tone={s[0]} text={t(s[1])} /></div></div></li>
									{/each}
								</ul>
							{:else}
								<WzEmpty icon="shopping-cart" title={t('No orders yet')} text={t('Choose a service on the left to send your first order.')} />
							{/if}
						</section>
					{/if}
				</div>
			</div>
		{:else if d}
			<div class="g gside">
				<section class="wz-card">
					<CardHead title={t('Service Inquiry')} sub={t("Need something that isn't in the catalogue? Tell us here.")} />
					<form class="stack" onsubmit={(e) => send(e, '/user/inquiries')}>
						<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" name="service_line" bind:value={line}>{#each Object.entries(LINE) as [k, v] (k)}<option value={k}>{v}</option>{/each}</select></label>
						<label class="wz-field"><span class="wz-label">{t('Requirement')}</span><textarea class="wz-input" name="need" rows="3" maxlength="2000" required placeholder={t('Example: dedicated internet 100 Mbps, 2 public IPs')}></textarea></label>
						{#if kinds.length}
							<label class="wz-field"><span class="wz-label">{t('Service type')}</span><select class="wz-input" name="category_id" value={chosen?.id} onchange={(e) => (category = e.currentTarget.value)}>{#each kinds as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select></label>
						{/if}
						{#key sent}<SiteFields need={inquiryNeed} points={d.interconnect_points} />{/key}
						<p class="cap">{t('Sales will contact you and send a quotation.')}</p>
						<div class="row-end"><button class="wz-btn wz-btn--primary grow" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Send Inquiry')}</button></div>
					</form>
				</section>
				<section class="wz-card">
					<CardHead title={t('My Inquiries')} sub="{d.inquiries.length} {t('inquiries')}" />
					{#if d.inquiries.length}
						<ul class="wz-list">
							{#each d.inquiries as q, i (i)}
								{@const s = st(q.status)}
								<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{LINE[q.service_line] ?? q.service_line} · {q.need}</p><p class="wz-lrow__meta">{date(q.created_at)}{#if q.doc_number}{' · '}{t('Quotation')} <span class="code">{q.doc_number}</span>{:else}{#if q.location}{' · '}{q.location}{/if}{#if q.target}{' · '}{t('Target Active')} {targetText(q.target)}{/if}{/if}</p></div><div class="wz-lrow__end"><Badge tone={s[0]} text={t(s[1])} /></div></div></li>
							{/each}
						</ul>
					{:else}
						<WzEmpty icon="message-question" title={t('No inquiries yet')} text={t('Requests you send appear here with their status.')} />
					{/if}
				</section>
			</div>
		{/if}
	{/if}
</div>
