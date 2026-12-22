<script lang="ts">
	/** Baris item dokumen tagihan (kanvas billing-new): jenis, deskripsi, jumlah, harga + ringkasan total (pratinjau; server menghitung ulang). */
	import { t } from '$lib/i18n.svelte';
	import { idr } from '$lib/format';
	import Icon from '$lib/components/Icon.svelte';
	import MoneyInput from './MoneyInput.svelte';
	import type { DocLine } from '$lib/docline';
	let { lines = $bindable(), ent, kso = false }: { lines: DocLine[]; ent: boolean; kso?: boolean } = $props();
	const KINDS: [string, string][] = [['MRC', 'MRC (monthly)'], ['OTC', 'OTC (installation)'], ['JASA', 'Service fee'], ['PERANGKAT', 'Device price'], ['OTHER', 'Other']];
	const sub = $derived(lines.reduce((s, l) => s + Math.round((parseFloat(l.qty.replace(',', '.')) || 0) * (Number(l.price) || 0)), 0));
	const tax = $derived(ent && !kso);
	const vat = $derived(tax ? Math.round(Math.round((sub * 11) / 12) * 0.12) : 0);
</script>

<span class="wz-label">{t('Line Items')}</span>
<div class="stack-s">
	{#each lines as l, i (i)}
		<div class="doc-line">
			<select class="wz-input" bind:value={l.kind} aria-label={t('Line type')}>{#each KINDS as [v, lb] (v)}<option value={v}>{t(lb)}</option>{/each}</select>
			<input class="wz-input dl-desc" bind:value={l.desc} placeholder={t('Description')} maxlength="300" aria-label={t('Description')} />
			<input class="wz-input" bind:value={l.qty} inputmode="decimal" placeholder={t('Qty')} aria-label={t('Qty')} />
			<MoneyInput bind:value={l.price} placeholder={t('Unit Price')} />
			<button class="wz-iconbtn" type="button" title={t('Remove line')} aria-label={t('Remove line')} disabled={lines.length === 1} onclick={() => (lines = lines.filter((_, j) => j !== i))}><Icon name="trash" class="wz-icon" /></button>
		</div>
	{/each}
</div>
<div><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => (lines = [...lines, { kind: 'OTHER', desc: '', qty: '1', price: '' }])}><Icon name="plus" class="wz-icon" />{t('Add Line')}</button></div>
<dl class="wz-totals" style="margin-left: auto">
	<dt>{t('Subtotal')}</dt><dd><span class="rp">{idr(sub)}</span></dd>
	{#if tax}<dt>{t('DPP 11/12 · PPN 12%')}</dt><dd><span class="rp">{idr(vat)}</span></dd>{/if}
	<dt class="grand">{t('Total')}</dt><dd class="grand"><span class="rp">{idr(sub + vat)}</span></dd>
</dl>

<style>
	.doc-line { display: grid; grid-template-columns: 170px minmax(0, 4fr) 80px minmax(0, 2fr) auto; gap: 8px; align-items: center; }
	@media (max-width: 767px) { .doc-line { grid-template-columns: 1fr 1fr; border: 1px solid var(--line); border-radius: 12px; padding: 10px; } .doc-line .dl-desc { grid-column: 1 / -1; } }
</style>
