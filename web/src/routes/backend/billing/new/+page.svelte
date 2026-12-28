<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Dokumen Baru (board kanvas billing-new)
	 * Banner info perhitungan → kartu bersekat: 1 Pelanggan (jenis, pelanggan/prospek, lini, jatuh tempo), 2 Item (tambah dari
	 *   katalog, baris item), 3 Catatan (perubahan layanan, kurir kami, catatan) → ringkasan total → Ajukan Persetujuan.
	 */
	import '$lib/pages/billing-new.css';
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { t } from '$lib/i18n.svelte';
	import { idr } from '$lib/format';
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

	type Rec = { value: string; label: string; prospect: boolean; customer_type: string };
	type Prod = { code: string; name: string; service_line: string; unit_price: number; setup_fee: number; charge_type: string; category: string };
	type Data = { recipients: Rec[]; catalog: Prod[]; selected: string | null; doc_type: string; can_invoice: boolean; change_services: { id: string; label: string }[]; change_service_id: string | null; inquiry: string | null; inquiry_info: [string, string] | null; coverage: { id: string; recipient: string; label: string; extra_fee: number }[] };
	const pd = new PageData<Data>(() => `/backend/billing/new${page.url.search}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => setHead(t('New Bill'), t('Invoice or price quotation'), { back: '/app/backend/billing' }));
	let f = $state({ doc_type: 'QUO', recipient: '', service_line: 'CLOUD', due_date: '', change_service_id: '', notes: '', install_days: '', work_months: '' });
	let courier = $state(false);
	let lines = $state<DocLine[]>([{ kind: 'OTHER', desc: '', qty: '1', price: '' }]);
	let lineTouched = false;
	let init = false;
	$effect(() => { if (d && !init) { init = true; f.doc_type = d.doc_type; f.recipient = d.selected ?? ''; f.change_service_id = d.change_service_id ?? ''; } });
	const ent = $derived(d?.recipients.find((r) => r.value === f.recipient)?.customer_type === 'ENT');
	// Penawaran Wise Network: pilih hasil cek coverage; biaya tambahannya jadi baris sekali bayar.
	const needsCoverage = $derived(f.doc_type === 'QUO' && f.service_line === 'NETWORK' && !f.change_service_id);
	const checks = $derived((d?.coverage ?? []).filter((c) => c.recipient === f.recipient));
	const EXTRA = 'Biaya tambahan instalasi (hasil cek coverage)';
	let coverageId = $state('');
	$effect(() => {
		const list = needsCoverage ? checks : [];
		if (!list.some((c) => c.id === coverageId)) coverageId = list[0]?.id ?? '';
	});
	$effect(() => {
		const fee = checks.find((c) => c.id === coverageId)?.extra_fee ?? 0;
		untrack(() => {
			const rest = lines.filter((l) => l.desc !== EXTRA);
			if (!fee) { if (rest.length !== lines.length) lines = rest.length ? rest : [{ kind: 'OTHER', desc: '', qty: '1', price: '' }]; return; }
			lines = [...rest, { kind: 'OTC', desc: EXTRA, qty: '1', price: String(fee) }];
		});
	});
	const kso = $derived(isKso(f.service_line, f.doc_type, lines));
	const LINES: [string, string][] = [['CLOUD', 'Wise Cloud'], ['NETWORK', 'Wise Network'], ['MANAGED', 'Wise Managed']];
	const kindOf = (p: Prod) => (p.charge_type === 'MONTHLY' ? 'MRC' : p.category.toLowerCase().includes('perangkat') ? 'PERANGKAT' : p.charge_type === 'PER_ACTION' || p.service_line === 'MANAGED' ? 'JASA' : 'OTC');
	function addFromCatalog(e: Event) {
		const el = e.currentTarget as HTMLSelectElement;
		const p = d?.catalog.find((x) => x.code === el.value);
		el.value = '';
		if (!p) return;
		const put = (kind: string, desc: string, price: number) => {
			const i = lines.findIndex((l) => !l.desc.trim() && !l.price);
			const l = { kind, desc, qty: '1', price: String(price) };
			if (i >= 0) lines[i] = l; else lines = [...lines, l];
		};
		put(kindOf(p), p.name, p.unit_price);
		if (p.setup_fee > 0) put('OTC', `Setup / instalasi — ${p.name}`, p.setup_fee);
		if (!lineTouched) f.service_line = p.service_line;
	}
	let busy = $state(false);
	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/backend/billing', { ...f, coverage_id: needsCoverage && coverageId ? coverageId : undefined, own_courier: courier ? '1' : undefined, inquiry_id: d?.inquiry ?? undefined, kind: lines.map((l) => l.kind), desc: lines.map((l) => l.desc), qty: lines.map((l) => l.qty), price: lines.map((l) => l.price) });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok && res.redirect) follow(res.redirect);
	}
	const per = (c: string) => (c === 'MONTHLY' ? t('/ mo') : c === 'PER_ACTION' ? t('/ action') : '');
</script>

<div class="pg-billing-new" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 560px"></section>
	{:else if d}
		<WzBanner tone="info" icon="info-circle">{t('Totals are recomputed on the server: enterprise with tax invoice (DPP 11/12 · PPN 12%), personal without tax invoice.')}</WzBanner>
		<form class="wz-card sectioned" onsubmit={submit}>
			{#if d.inquiry_info}<WzBanner tone="info" title={t('Service inquiry')}>{d.inquiry_info[1]}</WzBanner>{/if}
			<p class="wz-sec"><span class="wz-sec__num">1</span>{t('Customer')}</p>
			<div class="f2">
				<label class="wz-field"><span class="wz-label">{t('Type')}</span><select class="wz-input" bind:value={f.doc_type}>{#if d.can_invoice}<option value="INV">{t('Invoice')}</option>{/if}<option value="QUO">{t('Quotation')}</option></select></label>
				<label class="wz-field"><span class="wz-label">{t('Customer or Prospect')}</span><select class="wz-input" bind:value={f.recipient} required><option value="">{t('Choose a customer or prospect…')}</option>
					<optgroup label={t('Customers (verified)')}>{#each d.recipients.filter((r) => !r.prospect) as r (r.value)}<option value={r.value}>{r.label}</option>{/each}</optgroup>
					<optgroup label={t('Prospects (quotation only)')}>{#each d.recipients.filter((r) => r.prospect) as r (r.value)}<option value={r.value}>{r.label}</option>{/each}</optgroup>
				</select></label>
				<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" bind:value={f.service_line} oninput={() => (lineTouched = true)}><option value="">{t('Merged (company logo)')}</option>{#each LINES as [v, l] (v)}<option value={v}>{l}</option>{/each}</select><p class="wz-hint">{t('Sets the logo and the default payment term.')}</p></label>
				{#if f.doc_type === 'INV'}<label class="wz-field"><span class="wz-label">{t('Due Date')}</span><input data-empty={f.due_date ? undefined : ''} class="wz-input" type="date" bind:value={f.due_date} /><p class="wz-hint">{t('Empty: Cloud 7, Network 14, Managed 21, merged 7 days.')}</p></label>
				{:else}<label class="wz-field"><span class="wz-label">{t('Valid Until')}</span><input class="wz-input" value={t('14 days from the issue date')} readonly /></label>{/if}
			</div>
			{#if needsCoverage && f.recipient}
				{#if checks.length}
					<label class="wz-field"><span class="wz-label">{t('Coverage Check')}</span><select class="wz-input" bind:value={coverageId} required>{#each checks as c (c.id)}<option value={c.id}>{c.label}{c.extra_fee ? ` · + ${idr(c.extra_fee)}` : ''}</option>{/each}</select></label>
				{:else}
					<WzBanner tone="warning" title={t('No covered location yet')}>{t('Do the coverage check on the prospect or customer page first.')}</WzBanner>
				{/if}
			{/if}
			<p class="wz-sec"><span class="wz-sec__num">2</span>{t('Items')}</p>
			<label class="wz-field"><span class="wz-label">{t('Add from Catalogue')}</span><select class="wz-input" onchange={addFromCatalog}><option value="">{t('Choose a product to add as a line…')}</option>
				{#each LINES as [v, l] (v)}<optgroup label={l}>{#each d.catalog.filter((p) => p.service_line === v) as p (p.code)}<option value={p.code}>{p.code} · {p.name} · {idr(p.unit_price)}{per(p.charge_type)}</option>{/each}</optgroup>{/each}
			</select></label>
			<DocLines bind:lines {ent} {kso} />
			<p class="wz-sec"><span class="wz-sec__num">3</span>{t('Notes')}</p>
			{#if f.doc_type === 'QUO'}
				<label class="wz-field"><span class="wz-label">{t('Change of an Existing Service (Quotation Only, Optional)')}</span><select class="wz-input" bind:value={f.change_service_id}><option value="">—</option>{#each d.change_services as s (s.id)}<option value={s.id}>{s.label}</option>{/each}</select><p class="wz-hint">{t('When accepted the change applies to the service: the first monthly line is the new service (an upgrade from today, a downgrade from the 1st of next month), other lines are one-time fees.')}</p></label>
				<div class="f2">
					<label class="wz-field"><span class="wz-label">{t('Installation Time (working days)')}</span><input placeholder="14" class="wz-input" inputmode="numeric" maxlength="3" bind:value={f.install_days} /><p class="wz-hint">{t('Printed on the subscription form. The customer picks the date when accepting.')}</p></label>
					<label class="wz-field"><span class="wz-label">{t('Project Duration (months)')}</span><input placeholder="3" class="wz-input" inputmode="numeric" maxlength="2" bind:value={f.work_months} /><p class="wz-hint">{t('Projects only. Empty: at most 3 months.')}</p></label>
				</div>
				<label class="check"><input type="checkbox" bind:checked={courier} /> {t('Goods delivered by our courier to Jabodetabek / Jawa Barat (customer may choose DP 70% + 30% on delivery; Wise Managed quotations only)')}</label>
			{/if}
			<label class="wz-field"><span class="wz-label">{t('Notes (Optional)')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="3" maxlength="2000" bind:value={f.notes}></textarea></label>
			<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Submit for Approval')}</button></div>
		</form>
	{/if}
</div>
