<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Produk & Harga (board kanvas products)
	 * g.gmain: kiri Katalog (Tambah Produk, daftar kode · nama, harga / satuan + lencana aktif); kanan stack: Kategori per lini
	 *   (tambah/ubah/hapus untuk C Level/Administrator/Direktur, S&K template), Harga Khusus Pelanggan, Kalkulator Pro-Rata.
	 */
	import { page } from '$app/state';
	import { keepTab, tabFrom } from '$lib/tabs';
	import '$lib/pages/products.css';
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { idr } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import LtTop from '$lib/wz/LtTop.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import MoneyInput from '$lib/wz/MoneyInput.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Prod = { id: string; code: string; name: string; service_line: string; category: string; is_public: boolean; is_active: boolean; setup_fee: number; unit_price: number; charge_type: string };
	type Cat = { id: string; name: string; service_line: string; products: number; sk_template: string; sk_template_id: string | null; sk_name: string | null; location_need: string };
	type Price = { id: string; product_name: string; customer_code: string; setup_fee: number; unit_price: number };
	type Cust = { id: string; customer_code: string; name: string };
	type Data = { products: Prod[]; categories: Cat[]; prices: Price[]; customers: Cust[]; prorata: number | null; can_edit_terms: boolean; sk_choices: [string, string, string][] };
	let calc = $state({ monthly: '', date: '' });
	const pd = new PageData<Data>(() => `/backend/products${calc.monthly && calc.date ? `?monthly=${calc.monthly}&date=${calc.date}` : ''}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const PER: Record<string, string> = { MONTHLY: '/ month', PER_ACTION: '/ action', ONE_TIME: '/ unit' };
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	let line = $state(tabFrom(page.url, ['all', 'CLOUD', 'NETWORK', 'MANAGED'], 'all'));
	const lines = $derived([{ key: 'all', label: t('All'), count: d?.products.length }, ...Object.entries({ CLOUD: 'Cloud', NETWORK: 'Network', MANAGED: 'Managed' }).map(([key, label]) => ({ key, label, count: d?.products.filter((p) => p.service_line === key).length }))]);
	const shown = $derived((d?.products ?? []).filter((p) => line === 'all' || p.service_line === line));
	let busy = $state(false);
	async function act(url: string, body: Record<string, string>, after?: () => void) {
		busy = true;
		const res = await postForm(url, body);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { after?.(); pd.load(true); }
	}
	let addOpen = $state(false);
	// Kebutuhan lokasi: menentukan isian di Pesanan Baru dan Permintaan Layanan.
	const NEEDS: [string, string][] = [['FIBER', 'Point B + coordinates (fibre to site)'], ['BACKHAUL', 'Point A + B + coordinates (backhaul)'], ['BANDWIDTH', 'Point A + B (internet bandwidth)'], ['TRANSIT', 'Point A + B (global transit)'], ['OPTIONAL', 'Optional location'], ['NONE', 'No location']];
	const needLabel = (v: string) => t(NEEDS.find((n) => n[0] === v)?.[1] ?? v);
	let nc = $state({ service_line: 'NETWORK', sk_template: 'GENERAL', name: '', location_need: '' });
	let editId = $state('');
	let ec = $state({ name: '', sk_template: 'GENERAL', location_need: 'NONE' });
	function startEdit(c: Cat) { editId = c.id; ec = { name: c.name, sk_template: c.sk_template_id ?? c.sk_template, location_need: c.location_need }; }
	let delCat = $state<Cat | null>(null);
	let delCatOpen = $state(false);
	let pr = $state({ customer_id: '', product_id: '', unit_price: '', setup_fee: '' });
	let delPrice = $state<Price | null>(null);
	let delPriceOpen = $state(false);
</script>

<div class="pg-products" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 480px"></section><section class="wz-card wz-skel" style="height: 480px"></section></div>
	{:else if d}
		<div class="g gmain">
			<section class="wz-card">
				<LtTop bind:value={line} onchange={keepTab} items={lines}>
					<a class="wz-btn wz-btn--primary wz-btn--sm" href="/app/backend/products/new" style="color: var(--primary-ink)"><Icon name="plus" class="wz-icon" />{t('Product')}</a>
				</LtTop>
				{#if shown.length}
					<ul class="wz-list">
						{#each shown as p (p.id)}
							<li><a class="wz-lrow" href="/app/backend/products/{p.id}"><div style="min-width: 0"><p class="wz-lrow__title">{p.code} · {p.name}</p><p class="wz-lrow__meta">{LINE[p.service_line] ?? p.service_line} · {p.category} · {t(p.is_public ? 'public' : 'private')}{#if p.setup_fee}{' · '}{t('setup')} <span class="rp">{idr(p.setup_fee)}</span>{/if}</p></div>
								<div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(p.unit_price)}</span> {t(PER[p.charge_type] ?? '')}</span><Badge tone={p.is_active ? 'success' : 'neutral'} text={t(p.is_active ? 'Active' : 'Inactive')} /></div></a></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="package" title={t('No products yet')} />
				{/if}
			</section>
			<div class="stack">
				<section class="wz-card kat-card">
					<CardHead title={t('Categories')} sub={t('Product grouping per service line.')}>{#if d.can_edit_terms}<button type="button" class="wz-btn wz-btn--outline wz-btn--sm" aria-expanded={addOpen} onclick={() => (addOpen = !addOpen)}><Icon name="plus" class="wz-icon" />{t('Category')}</button>{/if}</CardHead>
					{#if d.can_edit_terms && addOpen}
						<form class="stack" onsubmit={(e) => { e.preventDefault(); act('/backend/categories', nc, () => { nc.name = ''; addOpen = false; }); }}>
							<div class="f2">
								<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" bind:value={nc.service_line}><option value="CLOUD">Wise Cloud</option><option value="NETWORK">Wise Network</option><option value="MANAGED">Wise Managed</option></select></label>
								<label class="wz-field"><span class="wz-label">{t('S&K Template')}</span><select class="wz-input" bind:value={nc.sk_template}><option value="GENERAL">General</option>{#if nc.service_line === 'NETWORK'}<option value="TRANSIT">Transit</option><option value="KSO">KSO</option>{/if}</select></label>
							</div>
							<label class="wz-field"><span class="wz-label">{t('Category Name')}</span><input class="wz-input" bind:value={nc.name} minlength="2" maxlength="60" placeholder={t('e.g. IP Transit')} required /></label>
							<label class="wz-field"><span class="wz-label">{t('Location requirement')}</span><select class="wz-input" bind:value={nc.location_need}><option value="">{t('Default for the service line')}</option>{#each NEEDS as [v, l] (v)}<option value={v}>{t(l)}</option>{/each}</select></label>
							<div class="row-end"><button class="wz-btn wz-btn--primary wz-btn--sm" type="submit" disabled={busy}><Icon name="plus" class="wz-icon" />{t('Category')}</button></div>
						</form>
					{/if}
					<div class="kat-list">
						{#each ['CLOUD', 'NETWORK', 'MANAGED'] as line (line)}
							{@const cats = d.categories.filter((c) => c.service_line === line)}
							<div class="kat-group"><p class="wz-label kat-lini">{LINE[line]}</p><div class="kat-box">
								{#each cats as c (c.id)}
									{#if editId === c.id}
										<form class="kat-row" style="flex-wrap: wrap; padding: 10px 12px 10px 16px" onsubmit={(e) => { e.preventDefault(); act(`/backend/categories/${c.id}`, ec, () => (editId = '')); }}>
											<input placeholder="IP Transit" class="wz-input" bind:value={ec.name} minlength="2" maxlength="60" required aria-label={t('Category Name')} style="flex: 1 1 160px" />
											<select class="wz-input" bind:value={ec.sk_template} aria-label={t('S&K Template')} style="flex: 0 1 160px">
												{#each line === 'NETWORK' ? [['GENERAL', 'General'], ['TRANSIT', 'Transit'], ['KSO', 'Internet Partnership']] : [['GENERAL', 'General']] as [v, l] (v)}<option value={v}>{l}</option>{/each}
												{#each d.sk_choices.filter((x) => x[0] === line) as [, tid, tn] (tid)}<option value={tid}>{tn}</option>{/each}
											</select>
											<select class="wz-input" bind:value={ec.location_need} aria-label={t('Location requirement')} style="flex: 1 1 200px">{#each NEEDS as [v, l] (v)}<option value={v}>{t(l)}</option>{/each}</select>
											<div class="kat-acts" style="display: flex; gap: 8px; margin-left: auto"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (editId = '')}>{t('Cancel')}</button><button class="wz-btn wz-btn--primary wz-btn--sm" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
										</form>
									{:else}
										<div class="kat-row"><span class="kat-name">{c.name}<small class="kat-sk">S&amp;K {c.sk_name ?? c.sk_template.charAt(0) + c.sk_template.slice(1).toLowerCase()} · {needLabel(c.location_need).replace(/ \(.*\)$/, '')}</small></span><span class="kat-pill">{c.products} {t('products')}</span>
											{#if d.can_edit_terms}
												{#if c.products === 0}<button class="wz-iconbtn" type="button" aria-label={t('Remove')} style="color: var(--danger); width: 28px; height: 28px" onclick={() => { delCat = c; delCatOpen = true; }}><Icon name="trash" class="wz-icon" /></button>{/if}
												<button class="wz-iconbtn" type="button" aria-label={t('Edit category')} style="width: 28px; height: 28px" onclick={() => startEdit(c)}><Icon name="pencil" class="wz-icon" /></button>
											{/if}
										</div>
									{/if}
								{:else}
									<div class="kat-row"><span class="cap">{t('No categories yet.')}</span></div>
								{/each}
							</div></div>
						{/each}
					</div>
				</section>
				<section class="wz-card">
					<CardHead title={t('Private Customer Prices')} />
					<form class="stack" onsubmit={(e) => { e.preventDefault(); act('/backend/prices', pr, () => (pr = { customer_id: '', product_id: '', unit_price: '', setup_fee: '' })); }}>
						<label class="wz-field"><span class="wz-label">{t('Customer')}</span><select class="wz-input" bind:value={pr.customer_id} required><option value="">{t('Choose a customer…')}</option>{#each d.customers as c (c.id)}<option value={c.id}>{c.customer_code} · {c.name}</option>{/each}</select></label>
						<label class="wz-field"><span class="wz-label">{t('Product')}</span><select class="wz-input" bind:value={pr.product_id} required><option value="">{t('Choose a product…')}</option>{#each d.products as p (p.id)}<option value={p.id}>{p.code} · {p.name}</option>{/each}</select></label>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Private Price / Month')}</span><MoneyInput placeholder="900.000" bind:value={pr.unit_price} required /></label>
							<label class="wz-field"><span class="wz-label">{t('Setup Fee')}</span><MoneyInput placeholder="500.000" bind:value={pr.setup_fee} /></label>
						</div>
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save Price')}</button></div>
					</form>
					{#if d.prices.length}
						<ul class="wz-list">
							{#each d.prices as p (p.id)}
								<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{p.product_name}</p><p class="wz-lrow__meta"><span class="code">{p.customer_code}</span> · {t('setup')} {idr(p.setup_fee)}</p></div>
									<div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(p.unit_price)}</span></span><button class="wz-iconbtn" type="button" aria-label={t('Remove')} style="color: var(--danger)" onclick={() => { delPrice = p; delPriceOpen = true; }}><Icon name="trash" class="wz-icon" /></button></div></div></li>
							{/each}
						</ul>
					{/if}
				</section>
				<section class="wz-card">
					<CardHead title={t('Pro-Rata Calculator')} />
					<form class="stack" onsubmit={(e) => { e.preventDefault(); pd.load(true); }}>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Monthly Price')}</span><MoneyInput placeholder="1.500.000" bind:value={calc.monthly} /></label>
							<label class="wz-field"><span class="wz-label">{t('Activation Date')}</span><input data-empty={calc.date ? undefined : ''} class="wz-input" type="date" bind:value={calc.date} /></label>
						</div>
						<div class="row-end"><button class="wz-btn wz-btn--outline wz-btn--sm" type="submit"><Icon name="refresh" class="wz-icon" />{t('Calculate')}</button></div>
					</form>
					{#if d.prorata != null}
						<div class="between"><span class="muted">{t('First-month charge')}</span><b><span class="rp">{idr(d.prorata)}</span></b></div>
						<p class="cap">{t('Counted from the activation date to the end of the month.')}</p>
					{/if}
				</section>
			</div>
		</div>
	{/if}
</div>

<WzDialog bind:open={delCatOpen} danger title={t('Remove this category?')} desc={delCat?.name ?? ''} yes={t('Remove')} busy={busy} onconfirm={() => delCat && act(`/backend/categories/${delCat.id}/delete`, {}, () => (delCatOpen = false))} />
<WzDialog bind:open={delPriceOpen} danger title={t('Remove this private price?')} desc={delPrice ? `${delPrice.product_name} · ${delPrice.customer_code}` : ''} yes={t('Remove')} busy={busy} onconfirm={() => delPrice && act(`/backend/prices/${delPrice.id}/delete`, {}, () => (delPriceOpen = false))} />
