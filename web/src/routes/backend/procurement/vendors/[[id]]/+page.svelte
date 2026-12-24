<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Vendor (board kanvas vendors)
	 * Header: kembali ke Pengadaan Vendor. g.gmain: kiri daftar vendor (nama, "kode · PIC · email · telepon · net N hari",
	 *   PKP/Non-PKP/Diarsipkan); kanan form Tambah Vendor / ubah vendor terpilih (+ Arsipkan/Pulihkan).
	 */
	import '$lib/pages/vendors.css';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type V = { id: string; name: string; vendor_code: string; pic_name: string | null; email: string | null; phone: string | null; npwp: string | null; payment_terms_days: number; bank_name: string | null; bank_account_name: string | null; bank_account_no: string | null; address: string | null; is_pkp: boolean; notes: string | null; archived_at: string | null; doc_language: string; vendor_type: string };
	type Data = { vendors: V[]; edit: V | null };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => (id ? `/backend/procurement/vendors/${id}` : '/backend/procurement/vendors'));
	$effect(() => { void id; pd.load(); });
	const d = $derived(pd.data);
	$effect(() => setHead(t(d?.edit ? d.edit.name : 'Vendors'), t(d?.edit ? 'Vendor' : 'Procurement'), { back: d?.edit ? `${base}/backend/procurement/vendors` : '/backend/procurement' }));
	const KEYS = ['name', 'pic_name', 'email', 'phone', 'npwp', 'payment_terms_days', 'bank_name', 'bank_account_name', 'bank_account_no', 'address', 'notes', 'doc_language', 'vendor_type'] as const;
	let f = $state<Record<string, string>>({});
	let pkp = $state(true);
	let init = '-';
	$effect(() => {
		if (!d || init === (d.edit?.id ?? '')) return;
		init = d.edit?.id ?? '';
		const e = d.edit as unknown as Record<string, unknown> | null;
		f = Object.fromEntries(KEYS.map((k) => [k, e ? String(e[k] ?? '') : k === 'payment_terms_days' ? '30' : k === 'doc_language' ? 'id' : k === 'vendor_type' ? (kind === 'SERVICE' ? 'SERVICE' : 'GOODS') : '']));
		pkp = d.edit ? d.edit.is_pkp : true;
	});
	// Daftar vendor dipisah: barang dan jasa.
	let kind = $state('GOODS');
	$effect(() => { if (d?.edit) kind = d.edit.vendor_type; });
	const shown = $derived((d?.vendors ?? []).filter((v) => v.vendor_type === kind));
	const count = (k: string) => (d?.vendors ?? []).filter((v) => v.vendor_type === k).length;
	function pickKind(k: string) { kind = k; if (!d?.edit) f.vendor_type = k; }
	let busy = $state(false);
	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm(d?.edit ? `/backend/procurement/vendors/${d.edit.id}` : '/backend/procurement/vendors', { ...f, is_pkp: pkp ? '1' : undefined });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { if (!d?.edit) { init = '-'; } pd.load(true); }
	}
	async function archive() {
		if (!d?.edit) return;
		busy = true;
		const res = await postForm(`/backend/procurement/vendors/${d.edit.id}/archive`, {});
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	const fields: [string, string, string, number][] = [['PIC / Attn', 'pic_name', 'text', 120], ['Email', 'email', 'email', 200], ['Phone', 'phone', 'tel', 32], ['NPWP', 'npwp', 'text', 40], ['Payment Terms (Days)', 'payment_terms_days', 'number', 3], ['Bank', 'bank_name', 'text', 80], ['Account Name', 'bank_account_name', 'text', 120], ['Account Number', 'bank_account_no', 'text', 40]];
	const EX: Record<string, string> = { pic_name: 'John Doe', email: 'finance@example.com', phone: '+62 21-0000-0000', npwp: '0000000000000000', payment_terms_days: '30', bank_name: 'Bank Contoh', bank_account_name: 'PT Contoh Vendor', bank_account_no: '000-000-0000' };
</script>

<div class="pg-vendors" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 420px"></section><section class="wz-card wz-skel" style="height: 420px"></section></div>
	{:else if d}
		<div class="g gmain">
			<section class="wz-card">
				<CardHead title={t('Vendors')} sub="{shown.length} {t('vendors')}">{#if d.edit}<a class="wz-btn wz-btn--outline wz-btn--sm" href="{base}/backend/procurement/vendors"><Icon name="plus" class="wz-icon" />{t('Vendor')}</a>{/if}</CardHead>
				<div style="margin-bottom: 8px"><Tabs value={kind} onchange={pickKind} items={[{ key: 'GOODS', label: t('Goods'), count: count('GOODS') }, { key: 'SERVICE', label: t('Services'), count: count('SERVICE') }]} /></div>
				{#if shown.length}
					<ul class="wz-list">
						{#each shown as v (v.id)}
							<li><a class="wz-lrow" href="{base}/backend/procurement/vendors/{v.id}" aria-current={d.edit?.id === v.id ? 'true' : undefined}><div style="min-width: 0"><p class="wz-lrow__title">{v.name}</p><p class="wz-lrow__meta">{v.vendor_code}{#if v.pic_name}{' · '}{v.pic_name}{/if}{#if v.email}{' · '}{v.email}{/if}{#if v.phone}{' · '}{v.phone}{/if} · net {v.payment_terms_days} {t('days')}</p></div>
								<div class="wz-lrow__end">{#if v.archived_at}<Badge text={t('Archived')} />{:else}<Badge tone={v.is_pkp ? 'info' : 'neutral'} text={v.is_pkp ? 'PKP' : 'Non-PKP'} />{/if}</div></a></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="truck-delivery" title={t('No vendors yet')} text={t('Add the suppliers you buy from to raise purchase orders.')} />
				{/if}
			</section>
			<section class="wz-card">
				<CardHead title={d.edit ? d.edit.name : t('Add Vendor')} />
				<form class="stack" onsubmit={save}>
					<label class="wz-field"><span class="wz-label">{t('Vendor Name')}</span><input class="wz-input" bind:value={f.name} maxlength="160" required placeholder="PT Contoh Vendor" /></label>
					<label class="wz-field"><span class="wz-label">{t('Vendor Type')}</span><select class="wz-input" bind:value={f.vendor_type}><option value="GOODS">{t('Goods')}</option><option value="SERVICE">{t('Services')}</option></select><p class="wz-hint">{t('A purchase order holds goods or services only, following the vendor type.')}</p></label>
					<div class="f2">
						{#each fields as [lbl, k, type, max] (k)}
							<label class="wz-field"><span class="wz-label">{t(lbl)}</span>{#if type === 'number'}<input class="wz-input" placeholder={EX[k]} type="number" min="0" max="180" bind:value={f[k]} />{:else}<input class="wz-input" placeholder={EX[k]} {type} maxlength={max} data-kind={k} bind:value={f[k]} />{/if}</label>
						{/each}
					</div>
					<label class="wz-field"><span class="wz-label">{t('Address')}</span><textarea placeholder={t('Jl. Contoh No. 1, South Jakarta')} class="wz-input" rows="2" maxlength="400" bind:value={f.address}></textarea></label>
					<label class="wz-field"><span class="wz-label">{t('PDF Language')}</span><select class="wz-input" bind:value={f.doc_language}><option value="id">Bahasa Indonesia</option><option value="en">English</option></select></label>
					<label class="row" style="gap: 8px"><input type="checkbox" bind:checked={pkp} /> {t('PKP (charges PPN)')}</label>
					<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="2" maxlength="1000" bind:value={f.notes}></textarea></label>
					<div class="row-end">{#if d.edit}<button class="wz-btn wz-btn--ghost" type="button" disabled={busy} onclick={archive}>{t(d.edit.archived_at ? 'Restore' : 'Archive')}</button>{/if}<button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name={d.edit ? 'check' : 'plus'} class="wz-icon" />{t(d.edit ? 'Save' : 'Vendor')}</button></div>
				</form>
			</section>
		</div>
	{/if}
</div>
