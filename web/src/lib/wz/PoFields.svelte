<script lang="ts">
	/** Isian PO (kanvas po-new): 1 Pesanan, 2 Item (baris dinamis), 3 Catatan. `body()` menghasilkan data form untuk POST. */
	import { t } from '$lib/i18n.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import MoneyInput from './MoneyInput.svelte';
	type Opt = { id: string; label: string };
	type Vendor = { id: string; vendor_code: string; name: string; vendor_type: string };
	type Line = { class: string; kind: string; desc: string; qty: string; unit: string; price: string; monthly: string };
	let { vendors, quotes, services, f = $bindable(), lines = $bindable() }: { vendors: Vendor[]; quotes: Opt[]; services: Opt[]; f: Record<string, string>; lines: Line[] } = $props();
	// Satu PO satu jenis: baris mengikuti jenis vendor yang dipilih.
	const vendorKind = $derived(vendors.find((v) => v.id === f.vendor_id)?.vendor_type ?? 'GOODS');
	$effect(() => {
		if (lines.some((l) => l.kind !== vendorKind || (vendorKind === 'GOODS' && l.monthly !== '0'))) lines = lines.map((l) => ({ ...l, kind: vendorKind, monthly: vendorKind === 'GOODS' ? '0' : l.monthly }));
	});
	const newLine = (): Line => ({ class: 'OPEX', kind: vendorKind, desc: '', qty: '1', unit: 'pcs', price: '', monthly: '0' });
</script>

<p class="wz-sec"><span class="wz-sec__num">1</span>{t('Order')}</p>
<div class="g g3">
	<label class="wz-field"><span class="wz-label">{t('Vendor')}</span><select class="wz-input" bind:value={f.vendor_id} required><option value="">{t('Choose a vendor…')}</option>{#each [['GOODS', 'Goods'], ['SERVICE', 'Services']] as [k, l] (k)}<optgroup label={t(l)}>{#each vendors.filter((v) => v.vendor_type === k) as v (v.id)}<option value={v.id}>{v.vendor_code} · {v.name}</option>{/each}</optgroup>{/each}</select><p class="wz-hint"><a href="/app/backend/procurement/vendors">{t('Add a vendor')}</a></p></label>
	<label class="wz-field"><span class="wz-label">Attn</span><input placeholder="John Doe" class="wz-input" bind:value={f.attn} maxlength="120" /></label>
	<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" bind:value={f.service_line}><option value="">—</option><option value="CLOUD">Wise Cloud</option><option value="NETWORK">Wise Network</option><option value="MANAGED">Wise Managed</option></select></label>
	<label class="wz-field"><span class="wz-label">{t('Date Required')}</span><input data-empty={f.delivery_date ? undefined : ''} class="wz-input" type="date" bind:value={f.delivery_date} /></label>
	<label class="wz-field"><span class="wz-label">{t(vendorKind === 'GOODS' ? 'Delivery Location' : 'Installation Location')}</span><input placeholder={t('Jl. Contoh No. 1, South Jakarta')} class="wz-input" bind:value={f.delivery_location} maxlength="300" /></label>
	<label class="wz-field"><span class="wz-label">{t('Subscription Term (Months)')}</span><input class="wz-input" bind:value={f.subscription_months} inputmode="numeric" maxlength="3" placeholder={t('Subscription services only')} /></label>
	{#if vendorKind === 'GOODS'}<label class="wz-field"><span class="wz-label">{t('Payment')}</span><input class="wz-input" bind:value={f.payment_terms} maxlength="200" placeholder={t('e.g. 30 days after receipt')} /></label>{/if}
	<label class="check" style="align-self: end; min-height: 40px"><input type="checkbox" checked={f.with_vat === '1'} onchange={(e) => (f.with_vat = (e.currentTarget as HTMLInputElement).checked ? '1' : '')} /> {t('Vendor charges PPN (PKP)')}</label>
	<label class="wz-field"><span class="wz-label">{t('For Customer Quotation (HPP Margin)')}</span><select class="wz-input" bind:value={f.quotation_id}><option value="">—</option>{#each quotes as q (q.id)}<option value={q.id}>{q.label}</option>{/each}</select></label>
	<label class="wz-field"><span class="wz-label">{t('For Customer Service (OPEX Margin)')}</span><select class="wz-input" bind:value={f.service_id}><option value="">—</option>{#each services as s (s.id)}<option value={s.id}>{s.label}</option>{/each}</select></label>
</div>
<p class="wz-sec"><span class="wz-sec__num">2</span>{t('Items')}</p>
<div class="stack-s">
	{#each lines as l, i (i)}
		<div class="po-line">
			<select class="wz-input" bind:value={l.class} aria-label={t('Cost type')}>{#each ['OPEX', 'CAPEX', 'HPP'] as c (c)}<option value={c}>{c}</option>{/each}</select>
			<select class="wz-input" bind:value={l.kind} disabled aria-label={t('Item Type')}><option value="GOODS">{t('Goods')}</option><option value="SERVICE">{t('Subscription Service')}</option></select>
			<input class="wz-input po-desc" bind:value={l.desc} placeholder={t('Description')} maxlength="300" aria-label={t('Description')} />
			<input placeholder="1" class="wz-input" bind:value={l.qty} inputmode="decimal" aria-label={t('Qty')} />
			<input class="wz-input" bind:value={l.unit} maxlength="20" placeholder="pcs / Mbps / Gbps / U" aria-label={t('Unit')} />
			<MoneyInput bind:value={l.price} placeholder={t('Unit Price')} />
			<select class="wz-input" bind:value={l.monthly} disabled={vendorKind === 'GOODS'} aria-label={t('Repeats')}><option value="0">{t('One-off')}</option><option value="1">{t('Monthly')}</option></select>
			<button class="wz-iconbtn" type="button" title={t('Remove line')} aria-label={t('Remove line')} disabled={lines.length === 1} onclick={() => (lines = lines.filter((_, j) => j !== i))}><Icon name="trash" class="wz-icon" /></button>
		</div>
	{/each}
</div>
<div><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => (lines = [...lines, newLine()])}><Icon name="plus" class="wz-icon" />{t('Line')}</button></div>
<p class="wz-hint">{t('CAPEX: equipment we keep (router, switch, OTB) · OPEX: running costs (rack, bandwidth, dark fiber) · HPP: goods resold to a customer.')}</p>
<p class="wz-hint">{t('Item type: Goods or Subscription Service only (an initial fee such as registration = subscription service, one-off). Unit: pcs for goods, Mbps/Gbps for local loop & IP transit, U for colocation.')}</p>
<p class="wz-sec"><span class="wz-sec__num">3</span>{t('Notes')}</p>
<label class="wz-field"><span class="wz-label">{t('Notes (Optional)')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="3" maxlength="2000" bind:value={f.notes}></textarea></label>

<style>
	.po-line { display: grid; grid-template-columns: 110px 150px minmax(0, 4fr) 70px 90px minmax(0, 2fr) 120px auto; gap: 8px; align-items: center; }
	@media (max-width: 1023px) { .po-line { grid-template-columns: 1fr 1fr; border: 1px solid var(--line); border-radius: 12px; padding: 10px; } .po-line .po-desc { grid-column: 1 / -1; } }
</style>
