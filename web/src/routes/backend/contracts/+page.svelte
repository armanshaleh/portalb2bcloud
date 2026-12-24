<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Dokumen Lain (board kanvas contracts)
	 * Satu kartu selebar penuh: tab dokumen layanan (ke /docs) + "Dokumen Lain" → daftar (judul, "kode · pelanggan · mulai – akhir",
	 *   jenis, hapus). Unggah Dokumen berupa popup dari tombol di kepala kartu.
	 */
	import { nameOf } from '$lib/tabs';
	import '$lib/pages/contracts.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData, peek, prefetch } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type C = { id: string; title: string; customer_code: string; customer_name: string; start_date: string | null; end_date: string | null; contract_type: string };
	type Data = { rows: C[]; customers: { id: string; customer_code: string; name: string }[] };
	const pd = new PageData<Data>(() => '/backend/contracts');
	const DOCS = '/backend/docs?status=ALL&q=';
	type Counts = { counts: Record<string, number> };
	let counts = $state<Record<string, number>>(peek<Counts>(DOCS)?.counts ?? {});
	onMount(async () => {
		pd.load();
		await prefetch(DOCS);
		counts = peek<Counts>(DOCS)?.counts ?? counts;
	});
	const d = $derived(pd.data);
	const caps = $derived(session.me?.caps ?? {});
	let tab = $state('OTHER');
	const docTabs = $derived(caps.sales || caps.approve || caps.noc ? [['ALL', 'All'], ['DRAFT', 'To Complete'], ['PENDING_APPROVAL', 'Pending Approval'], ['APPROVED', 'Awaiting Signature'], ['SIGNED', 'Signed']] : []);
	let busy = $state(false);
	let upOpen = $state(false);
	let fields = $state<HTMLElement>();
	const TYPES = ['MSA', 'SLA', 'NDA', 'ADDENDUM', 'OTHER'];
	const COUNT: Record<string, string> = { ALL: 'all', DRAFT: 'draft', PENDING_APPROVAL: 'pending', APPROVED: 'approved', SIGNED: 'signed' };
	async function upload() {
		const el = fields?.closest('form');
		if (!el) return;
		busy = true;
		const res = await postMultipart('/backend/contracts', new FormData(el));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { el.reset(); upOpen = false; pd.load(true); }
	}
	let del = $state<C | null>(null);
	let delOpen = $state(false);
	async function remove() {
		if (!del) return;
		busy = true;
		const res = await postForm(`/backend/contracts/${del.id}/delete`, {});
		busy = false;
		delOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
</script>

<div class="pg-contracts" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 360px"></section><section class="wz-card wz-skel" style="height: 360px"></section></div>
	{:else if d}
		<section class="wz-card">
			<div class="wz-toolrow">
				<Tabs fit={920} bind:value={tab} onchange={(k) => { if (k !== 'OTHER') goto(`${base}/backend/docs?tab=${nameOf(k, { DRAFT: 'to-complete', APPROVED: 'awaiting-signature' })}`); }} items={[...docTabs.map(([k, l]) => ({ key: k, label: t(l), count: counts[COUNT[k]] })), { key: 'OTHER', label: t('Other Documents'), count: d.rows.length }]} />
				<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" onclick={() => (upOpen = true)}><Icon name="upload" class="wz-icon" />{t('Upload Document')}</button>
			</div>
				{#if d.rows.length}
					<ul class="wz-list">
						{#each d.rows as c (c.id)}
							<li><div class="wz-lrow"><a href="/app/backend/contracts/{c.id}" style="min-width: 0"><p class="wz-lrow__title">{c.title}</p><p class="wz-lrow__meta">{c.customer_code} · {c.customer_name} · {date(c.start_date)} – {date(c.end_date)}</p></a>
								<div class="wz-lrow__end"><span class="wz-badge wz-badge--neutral">{c.contract_type}</span><button class="wz-iconbtn" type="button" aria-label={t('Delete')} style="color: var(--danger)" onclick={() => { del = c; delOpen = true; }}><Icon name="trash" class="wz-icon" /></button></div></div></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="file-text" title={t('No documents uploaded yet')} text={t('Upload signed agreements such as an MSA, SLA or NDA.')} />
				{/if}
		</section>
	{/if}
</div>

{#if d}
	<WzDialog bind:open={upOpen} wide icon="upload" title={t('Upload Document')} desc={t('The customer can view this file.')} yes={t('Upload')} {busy} onconfirm={upload}>
		<div class="stack up-form" bind:this={fields}>
			<label class="wz-field"><span class="wz-label">{t('Customer')}</span><select class="wz-input" name="customer_id" required><option value="">{t('Choose a customer…')}</option>{#each d.customers as c (c.id)}<option value={c.id}>{c.customer_code} · {c.name}</option>{/each}</select></label>
			<fieldset class="up-types"><legend class="wz-label">{t('Type')}</legend>
				{#each TYPES as it, i (it)}<label><input type="radio" name="contract_type" value={it} checked={i === 0} /><span>{it === 'OTHER' ? t('OTHERS') : it === 'ADDENDUM' ? 'Addendum' : it}</span></label>{/each}
			</fieldset>
			<label class="wz-field"><span class="wz-label">{t('Title')}</span><input placeholder={t('Example: master service agreement 2027')} class="wz-input" name="title" minlength="2" maxlength="200" required /></label>
			<div class="up-dates">
				<label class="wz-field"><span class="wz-label">{t('Start')}</span><input data-empty="" class="wz-input" type="date" name="start_date" /></label>
				<label class="wz-field"><span class="wz-label">{t('End')}</span><input data-empty="" class="wz-input" type="date" name="end_date" /></label>
			</div>
			<div class="wz-field"><span class="wz-label">{t('File')}</span><span><input type="file" name="file" accept=".jpg,.jpeg,.png,.pdf" aria-label={t('File')} required /></span><p class="wz-hint">{t('Photo max 2 MB · PDF max 10 MB')}</p></div>
		</div>
	</WzDialog>
{/if}

<WzDialog bind:open={delOpen} danger title={t('Delete this contract and its file?')} desc={del?.title ?? ''} yes={t('Delete')} busy={busy} onconfirm={remove} />
