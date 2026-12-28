<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Revisi Dokumen Tagihan (board kanvas billing-new, mode ubah)
	 * Header: kembali ke dokumen · "Revisi NOMOR" · "jenis · pelanggan". Banner catatan revisi (bila ada) → kartu: jenis &
	 *   pelanggan (hanya baca), lini, jatuh tempo, baris item, kurir (SPH), catatan → total → Simpan Revisi & Ajukan Ulang.
	 */
	import '$lib/pages/billing-new.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { follow } from '$lib/staff';
	import { isKso, type DocLine } from '$lib/docline';
	import Icon from '$lib/components/Icon.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import DocLines from '$lib/wz/DocLines.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Doc = { install_days: number | null; work_months: number | null; id: string; doc_number: string | null; doc_type: string; customer_type: string; customer_code: string | null; customer_name: string; service_line: string | null; due_date: string | null; status: string; revision_note: string | null; dp70_allowed: boolean; notes: string | null };
	type Item = { line_kind: string; description: string; quantity: string | number; unit_price: number };
	type Data = { doc: Doc; items: Item[]; label: string; title: string; subtitle: string };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/billing/${id}/edit`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => { if (d) setHead(`${t('Revise')} ${d.doc.doc_number ?? ''}`, `${t(d.label)} · ${d.doc.customer_name}`, { back: `/backend/billing/${id}` }); });
	let f = $state({ service_line: '', due_date: '', notes: '', install_days: '', work_months: '' });
	let courier = $state(false);
	let lines = $state<DocLine[]>([]);
	let init = '';
	$effect(() => {
		if (!d || init === d.doc.id) return;
		init = d.doc.id;
		f = { service_line: d.doc.service_line ?? '', due_date: d.doc.due_date ?? '', notes: d.doc.notes ?? '', install_days: d.doc.install_days ? String(d.doc.install_days) : '', work_months: d.doc.work_months ? String(d.doc.work_months) : '' };
		courier = d.doc.dp70_allowed;
		lines = d.items.length ? d.items.map((i) => ({ kind: i.line_kind, desc: i.description, qty: String(i.quantity), price: String(i.unit_price) })) : [{ kind: 'OTHER', desc: '', qty: '1', price: '' }];
	});
	const kso = $derived(!!d && isKso(f.service_line, d.doc.doc_type, lines));
	const LINES: [string, string][] = [['CLOUD', 'Wise Cloud'], ['NETWORK', 'Wise Network'], ['MANAGED', 'Wise Managed']];
	let busy = $state(false);
	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm(`/backend/billing/${id}/edit`, { ...f, own_courier: courier ? '1' : undefined, kind: lines.map((l) => l.kind), desc: lines.map((l) => l.desc), qty: lines.map((l) => l.qty), price: lines.map((l) => l.price) });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) follow(res.redirect ?? `/backend/billing/${id}`);
	}
</script>

<div class="pg-billing-new" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 480px"></section>
	{:else if d}
		<p class="cap">{t('Saving recomputes the totals and sends the document back for approval. The number stays the same.')}</p>
		{#if d.doc.status === 'REJECTED' && d.doc.revision_note}<WzBanner tone="danger" title={t('Revision requested:')}>{d.doc.revision_note}</WzBanner>{/if}
		<form class="wz-card" onsubmit={submit}>
			<div class="f2">
				<label class="wz-field"><span class="wz-label">{t('Type')}</span><input class="wz-input" value={t(d.label)} readonly /></label>
				<label class="wz-field"><span class="wz-label">{t('Customer')}</span><input class="wz-input" value="{d.doc.customer_code ?? t('Prospect')} · {d.doc.customer_name}" readonly /></label>
				<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" bind:value={f.service_line}><option value="">{t('Merged (company logo)')}</option>{#each LINES as [v, l] (v)}<option value={v}>{l}</option>{/each}</select></label>
				{#if d.doc.doc_type === 'INV'}<label class="wz-field"><span class="wz-label">{t('Due Date')}</span><input data-empty={f.due_date ? undefined : ''} class="wz-input" type="date" bind:value={f.due_date} /><p class="wz-hint">{t("Empty: the service line's payment term.")}</p></label>
				{:else}<label class="wz-field"><span class="wz-label">{t('Valid Until')}</span><input class="wz-input" value={t('14 days from the issue date')} readonly /></label>{/if}
			</div>
			<DocLines bind:lines ent={d.doc.customer_type === 'ENT'} {kso} />
			{#if d.doc.doc_type === 'QUO'}
				<div class="f2">
					<label class="wz-field"><span class="wz-label">{t('Installation Time (working days)')}</span><input placeholder="14" class="wz-input" inputmode="numeric" maxlength="3" bind:value={f.install_days} /><p class="wz-hint">{t('Printed on the subscription form. The customer picks the date when accepting.')}</p></label>
					<label class="wz-field"><span class="wz-label">{t('Project Duration (months)')}</span><input placeholder="3" class="wz-input" inputmode="numeric" maxlength="2" bind:value={f.work_months} /><p class="wz-hint">{t('Projects only. Empty: at most 3 months.')}</p></label>
				</div>
			{/if}
			{#if d.doc.doc_type === 'QUO'}<label class="check"><input type="checkbox" bind:checked={courier} /> {t('Goods delivered by our courier to Jabodetabek / Jawa Barat (customer may choose DP 70% + 30% on delivery; Wise Managed quotations only)')}</label>{/if}
			<label class="wz-field"><span class="wz-label">{t('Notes (Optional)')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="3" maxlength="2000" bind:value={f.notes}></textarea></label>
			<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Save Revision & Resubmit')}</button></div>
		</form>
	{/if}
</div>
