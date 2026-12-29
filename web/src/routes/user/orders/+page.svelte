<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pesan Layanan (board kanvas c-orders / c-orders-basic / c-inquiry)
	 * Tab Katalog / Permintaan Layanan (+jumlah; HP jadi select).
	 * Katalog: g.gside — kiri kartu "Pesanan Baru" (Layanan, f2 Jumlah + Siklus, Catatan, cap harga final, Kirim lebar penuh);
	 *   kanan "Pesanan Saya" (wz-list: produk × jumlah, "siklus · tanggal · SPH/catatan", lencana status).
	 *   Level Dasar: banner peringatan di atas grid + kartu kanan "Level Verifikasi" (lini aktif/terkunci, tombol Lengkapi).
	 * Permintaan Layanan: kiri form (Lini Layanan, Kebutuhan, Lokasi, Target Aktif, Lampiran dropzone) ; kanan "Permintaan Saya".
	 * Tablet/HP: satu kolom, form di atas.
	 */
	import '$lib/pages/c-orders-basic.css';
	import MapPicker from '$lib/wz/MapPicker.svelte';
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

	type Product = { id: string; name: string; unit_price: number; setup_fee: number; service_line: string | null };
	type Order = { product_name: string; quantity: number; billing_cycle: string; created_at: string; notes: string | null; review_note: string | null; doc_number: string | null; status: string };
	type Inq = { service_line: string; need: string; location: string; target: string; status: string; review_note: string | null; doc_number: string | null; attachment_name: string | null; created_at: string };
	type Data = { products: Product[]; orders: Order[]; inquiries: Inq[]; verified: boolean; interconnect_points: string[]; level: string | null; needs_advanced: boolean };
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

	let form = $state({ product_id: '', quantity: '1', billing_cycle: 'MONTHLY', notes: '' });
	let busy = $state(false);
	async function order(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/user/orders', form);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { form = { product_id: '', quantity: '1', billing_cycle: 'MONTHLY', notes: '' }; pd.load(true); }
	}
	let fileName = $state('');
	// Network: alamat + titik koordinat wajib. Managed: alamat opsional. Cloud: tanpa lokasi.
	let line = $state('NETWORK');
	let coords = $state('');
	const NET_TYPE: Record<string, string> = { FIBER: 'Fibre optic internet', BACKHAUL: 'Fibre optic backhaul', BANDWIDTH: 'Internet bandwidth', TRANSIT: 'Global transit & content' };
	let netType = $state('FIBER');
	let picker = $state<MapPicker>();
	async function inquiry(e: SubmitEvent) {
		e.preventDefault();
		const el = e.currentTarget as HTMLFormElement;
		busy = true;
		const res = await postMultipart('/user/inquiries', new FormData(el));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { el.reset(); fileName = ''; line = 'NETWORK'; netType = 'FIBER'; coords = ''; pd.load(true); }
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
					<form class="stack" onsubmit={order}>
						<label class="wz-field"><span class="wz-label">{t('Service')}</span>
							<select class="wz-input" bind:value={form.product_id} required>
								<option value="">{t('Choose a service…')}</option>
								{#each open as p (p.id)}<option value={p.id}>{p.name} · {idr(p.unit_price)}{t('/mo')}{#if p.setup_fee} + setup {idr(p.setup_fee)}{/if}</option>{/each}
								{#each lockedLines as l (l)}<option disabled>— {LINE[l]} ({t('needs Advanced Verification')}) —</option>{/each}
							</select>
						</label>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Quantity')}</span><input placeholder="1" class="wz-input" type="number" min="1" max="1000" bind:value={form.quantity} required /></label>
							<label class="wz-field"><span class="wz-label">{t('Billing Cycle')}</span><select class="wz-input" bind:value={form.billing_cycle}>{#each Object.entries(CYCLE) as [k, v] (k)}<option value={k}>{t(v)}</option>{/each}</select></label>
						</div>
						<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea class="wz-input" rows="3" maxlength="1000" bind:value={form.notes} placeholder={t('Example: install a patch cord in rack A-12')}></textarea></label>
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
										<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{o.product_name} × {o.quantity}</p><p class="wz-lrow__meta">{t(CYCLE[o.billing_cycle] ?? o.billing_cycle)} · {date(o.created_at)}{#if o.doc_number}{' · '}{t('Quotation')} <span class="code">{o.doc_number}</span>{:else if o.review_note || o.notes}{' · '}{o.review_note || o.notes}{/if}</p></div><div class="wz-lrow__end"><Badge tone={s[0]} text={t(s[1])} /></div></div></li>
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
					<form class="stack" onsubmit={inquiry}>
						<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" name="service_line" bind:value={line}>{#each Object.entries(LINE) as [k, v] (k)}<option value={k}>{v}</option>{/each}</select></label>
						<label class="wz-field"><span class="wz-label">{t('Requirement')}</span><textarea class="wz-input" name="need" rows="3" maxlength="2000" required placeholder={t('Example: dedicated internet 100 Mbps, 2 public IPs')}></textarea></label>
						{#if line === 'NETWORK'}
							<label class="wz-field"><span class="wz-label">{t('Service type')}</span><select class="wz-input" name="net_type" bind:value={netType}>{#each Object.entries(NET_TYPE) as [k, v] (k)}<option value={k}>{t(v)}</option>{/each}</select></label>
						{/if}
						{#if line === 'NETWORK' && (netType === 'BANDWIDTH' || netType === 'TRANSIT')}
							<label class="wz-field"><span class="wz-label">{t('Service location')}</span><select class="wz-input" name="interconnect" required>{#each d?.interconnect_points ?? [] as p (p)}<option value={p}>{p}</option>{/each}</select></label>
							<label class="wz-field"><span class="wz-label">{t('Point B (your device)')}</span><input class="wz-input" name="point_b" required maxlength="160" placeholder="APJII E7" /></label>
						{:else if line === 'NETWORK'}
							{#if netType === 'BACKHAUL'}
								<label class="wz-field"><span class="wz-label">{t('Point A (interconnection point)')}</span><select class="wz-input" name="interconnect" required>{#each d?.interconnect_points ?? [] as p (p)}<option value={p}>{p}</option>{/each}</select></label>
							{/if}
							<label class="wz-field"><span class="wz-label">{t('Point B (customer location)')}</span><input class="wz-input" name="location" maxlength="300" required placeholder={t('Jl. Contoh No. 1, South Jakarta')} /></label>
							<div class="wz-field">
								<span class="wz-label">{t('Location coordinates')}</span>
								{#key d?.inquiries.length}<MapPicker bind:this={picker} bind:value={coords} />{/key}
								<input class="wz-input" name="coords" style="margin-top: 8px" maxlength="60" required aria-label={t('Location coordinates')} placeholder="-6.208815, 106.829437" bind:value={coords} onchange={() => picker?.moveTo(coords)} />
								<p class="cap" style="margin: 6px 0 0">{t('Click the map, drag the pin, or paste coordinates from Google Maps.')}</p>
							</div>
						{:else if line === 'MANAGED'}
							<label class="wz-field"><span class="wz-label">{t('Location (Optional)')}</span><input class="wz-input" name="location" maxlength="300" placeholder={t('Address or building (optional)')} /></label>
						{/if}
						<label class="wz-field"><span class="wz-label">{t('Target Active')}</span><input data-empty class="wz-input" name="target" type="date" /></label>
						<div class="wz-field"><span class="wz-label">{t('Attachment (Optional)')}</span>
							<label class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 10px 12px; background: var(--surface-2); flex-wrap: nowrap; cursor: pointer">
								<span class="wz-btn wz-btn--outline wz-btn--sm"><Icon name="upload" class="wz-icon" />{t('Choose File')}</span>
								<span class="cap" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0">{fileName || t('No file yet')}</span>
								<input type="file" name="attachment" accept=".pdf,.jpg,.jpeg,.png" hidden onchange={(e) => (fileName = (e.currentTarget as HTMLInputElement).files?.[0]?.name ?? '')} />
							</label>
							<p class="wz-hint">{t('PDF/JPG max 10 MB · floor plans, specifications, etc.')}</p>
						</div>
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
