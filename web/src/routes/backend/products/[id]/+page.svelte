<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tambah / Ubah Produk (board kanvas product-edit)
	 * Header: kembali · nama produk · "SKU · lini · kategori". g.g2: Informasi Produk (SKU + Nama, Deskripsi, Kategori per lini)
	 *   | Harga & Tampilan (Harga + Satuan, Biaya Setup, Tampil di Portal Publik/Privat, Aktif, Simpan). HP satu kolom.
	 */
	import '$lib/pages/product-edit.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { follow } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import MoneyInput from '$lib/wz/MoneyInput.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Prod = { id: string; code: string; name: string; category_id: string; charge_type: string; unit_price: number; setup_fee: number; is_active: boolean; is_public: boolean; description: string | null };
	type Cat = { id: string; name: string; service_line: string };
	type Data = { product: Prod | null; categories: Cat[]; title: string; subtitle: string; location: string | null; power_amp: number | null; excess_product_id: string | null; uom: string | null; others: [string, string, string][] };
	const id = $derived(page.data.id as string);
	const isNew = $derived(id === 'new');
	const pd = new PageData<Data>(() => `/backend/products/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => { if (d) setHead(d.product ? d.product.name : t(d.title), d.product ? d.subtitle : t(d.subtitle), { back: `${base}/backend/products`, badges: d.product ? [{ tone: d.product.is_active ? 'success' : 'neutral', text: d.product.is_active ? 'Active' : 'Inactive' }, { tone: 'neutral', text: d.product.is_public ? 'Public' : 'Private' }] : [] }); });
	let f = $state<Record<string, string>>({});
	let active = $state(true);
	let init = '';
	$effect(() => {
		if (!d || init === id) return;
		init = id;
		const p = d.product;
		f = { code: p?.code ?? '', name: p?.name ?? '', description: p?.description ?? '', category_id: p?.category_id ?? '', unit_price: p ? String(p.unit_price) : '', charge_type: p?.charge_type ?? 'MONTHLY', setup_fee: p?.setup_fee ? String(p.setup_fee) : '', visibility: !p || p.is_public ? 'PUBLIC' : 'PRIVATE', location: d.location ?? '', power_amp: d.power_amp ? String(d.power_amp) : '', excess_product_id: d.excess_product_id ?? '', uom: d.uom ?? '' };
		active = p?.is_active ?? true;
	});
	let busy = $state(false);
	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const body: Record<string, string> = { ...f, code: f.code.toUpperCase() };
		if (!isNew && active) body.is_active = '1';
		const res = await postForm(isNew ? '/backend/products' : `/backend/products/${id}`, body);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { if (isNew && res.redirect) follow(res.redirect); else pd.load(true); }
	}
	const cloud = $derived(d?.categories.find((c) => c.id === f.category_id)?.service_line === 'CLOUD');
	const LINES: [string, string][] = [['CLOUD', 'Wise Cloud'], ['NETWORK', 'Wise Network'], ['MANAGED', 'Wise Managed']];
</script>

<div class="pg-product-edit" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g2"><section class="wz-card wz-skel" style="height: 380px"></section><section class="wz-card wz-skel" style="height: 380px"></section></div>
	{:else if d}
		<form class="g g2" onsubmit={save}>
			<section class="wz-card">
				<CardHead title={t('Product Information')} />
				<div class="stack">
					<div class="f2">
						<label class="wz-field"><span class="wz-label">SKU</span><input placeholder="CLC" class="wz-input" bind:value={f.code} maxlength={d.product && d.product.code.length > 5 ? 10 : 5} required style="text-transform: uppercase" /><p class="wz-hint">{t('Max 5 characters, capital letters and digits, must be unique.')}</p></label>
						<label class="wz-field"><span class="wz-label">{t('Product Name')}</span><input placeholder="Colocation 1U" class="wz-input" bind:value={f.name} maxlength="150" required /></label>
					</div>
					<label class="wz-field"><span class="wz-label">{t('Description')}</span><textarea placeholder={t('Example: 1U rack space with 1A power')} class="wz-input" rows="3" maxlength="500" bind:value={f.description}></textarea><p class="wz-hint">{t('Shown under the product name on the price quotation and, one point per line, on the subscription form.')}</p></label>
					<label class="wz-field"><span class="wz-label">{t('Service Location')}</span><input placeholder={t('Example: data center name and city')} class="wz-input" maxlength="200" bind:value={f.location} /><p class="wz-hint">{t('Printed on the subscription form. Leave empty if it depends on the customer.')}</p></label>
					{#if cloud}
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Included Power (A)')}</span><input placeholder="10" class="wz-input" inputmode="numeric" maxlength="3" bind:value={f.power_amp} /><p class="wz-hint">{t('Colocation only: per rack, or per device for unit space.')}</p></label>
							<label class="wz-field"><span class="wz-label">{t('Extra Power Rate')}</span><select class="wz-input" bind:value={f.excess_product_id}><option value="">—</option>{#each d.others as [oid, code, oname] (oid)}<option value={oid}>{code} · {oname}</option>{/each}</select><p class="wz-hint">{t('Colocation only: the product that prices each extra 1 A.')}</p></label>
						</div>
					{/if}
					<label class="wz-field"><span class="wz-label">{t('Category')}</span>
						<select class="wz-input" bind:value={f.category_id} required>
							<option value="">{t('Choose a category…')}</option>
							{#each LINES as [line, name] (line)}<optgroup label={name}>{#each d.categories.filter((c) => c.service_line === line) as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</optgroup>{/each}
						</select><p class="wz-hint">{t('The category decides the service line.')}</p></label>
				</div>
			</section>
			<section class="wz-card">
				<CardHead title={t('Price & Visibility')} />
				<div class="stack">
					<div class="f2">
						<label class="wz-field"><span class="wz-label">{t('Price')}</span><MoneyInput placeholder="1.000.000" bind:value={f.unit_price} /></label>
						<label class="wz-field"><span class="wz-label">{t('Unit')}</span><select class="wz-input" bind:value={f.charge_type}>{#each [['MONTHLY', '/ month'], ['PER_ACTION', '/ action'], ['ONE_TIME', '/ unit']] as [v, l] (v)}<option value={v}>{t(l)}</option>{/each}</select></label>
					</div>
					<label class="wz-field"><span class="wz-label">{t('Quantity Unit')}</span><input placeholder="unit / rack / U / Mbps / Gbps / pcs" class="wz-input" maxlength="12" bind:value={f.uom} /><p class="wz-hint">{t('Printed next to the quantity on the price quotation and the subscription form.')}</p></label>
					<label class="wz-field"><span class="wz-label">{t('Setup Fee')}</span><MoneyInput placeholder="500.000" bind:value={f.setup_fee} /><p class="wz-hint">{t('Leave empty if there is no setup fee.')}</p></label>
					<div class="wz-field"><span class="wz-label">{t('Shown in Portal')}</span><div role="radiogroup" class="stack-s">
						<label class="row" style="flex-wrap: nowrap; align-items: flex-start; gap: 10px"><input type="radio" value="PUBLIC" bind:group={f.visibility} /><span><b>{t('Public')}</b><br /><span class="cap">{t('Shown in the customer portal catalogue and can be ordered directly.')}</span></span></label>
						<label class="row" style="flex-wrap: nowrap; align-items: flex-start; gap: 10px"><input type="radio" value="PRIVATE" bind:group={f.visibility} /><span><b>{t('Private')}</b><br /><span class="cap">{t('Staff only: used in price quotations and private prices, not shown in the portal.')}</span></span></label>
					</div></div>
					{#if !isNew}<label class="row" style="gap: 8px"><input type="checkbox" bind:checked={active} /> {t('Active (inactive products cannot be used in new orders or quotations)')}</label>{/if}
					<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
				</div>
			</section>
		</form>
	{/if}
</div>
