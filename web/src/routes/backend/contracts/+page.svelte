<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Dokumen Lain (board kanvas contracts)
	 * g.gmain: kiri tab dokumen layanan (ke /docs) + "Dokumen Lain" aktif → daftar (judul, "kode · pelanggan · mulai – akhir",
	 *   jenis, hapus); kanan Unggah Dokumen (pelanggan, judul, jenis/mulai/akhir, file).
	 */
	import '$lib/pages/contracts.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type C = { id: string; title: string; customer_code: string; customer_name: string; start_date: string | null; end_date: string | null; contract_type: string };
	type Data = { rows: C[]; customers: { id: string; customer_code: string; name: string }[] };
	const pd = new PageData<Data>(() => '/backend/contracts');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const caps = $derived(session.me?.caps ?? {});
	let tab = $state('OTHER');
	const docTabs = $derived(caps.sales || caps.approve || caps.noc ? [['ALL', 'All'], ['DRAFT', 'To Complete'], ['PENDING_APPROVAL', 'Pending Approval'], ['APPROVED', 'Awaiting Signature'], ['SIGNED', 'Signed']] : []);
	let busy = $state(false);
	async function upload(e: SubmitEvent) {
		e.preventDefault();
		const el = e.currentTarget as HTMLFormElement;
		busy = true;
		const res = await postMultipart('/backend/contracts', new FormData(el));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { el.reset(); pd.load(true); }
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
		<div class="g gmain">
			<section class="wz-card">
				<Tabs fit={750} bind:value={tab} onchange={(k) => { if (k !== 'OTHER') goto(`${base}/backend/docs?status=${k}`); }} items={[...docTabs.map(([k, l]) => ({ key: k, label: t(l) })), { key: 'OTHER', label: t('Other Documents'), count: d.rows.length }]} />
				{#if d.rows.length}
					<ul class="wz-list">
						{#each d.rows as c (c.id)}
							<li><div class="wz-lrow"><a href="/backend/contracts/{c.id}" data-sveltekit-reload style="min-width: 0"><p class="wz-lrow__title">{c.title}</p><p class="wz-lrow__meta">{c.customer_code} · {c.customer_name} · {date(c.start_date)} – {date(c.end_date)}</p></a>
								<div class="wz-lrow__end"><span class="wz-badge wz-badge--neutral">{c.contract_type}</span><button class="wz-iconbtn" type="button" aria-label={t('Delete')} style="color: var(--danger)" onclick={() => { del = c; delOpen = true; }}><Icon name="trash" class="wz-icon" /></button></div></div></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="file-text" title={t('No documents uploaded yet')} text={t('Upload signed agreements such as an MSA, SLA or NDA.')} />
				{/if}
			</section>
			<section class="wz-card">
				<CardHead title={t('Upload Document')} sub={t('Signed agreements and other files (MSA, SLA, NDA, addendum). The customer can view them.')} />
				<form class="stack" onsubmit={upload}>
					<label class="wz-field"><span class="wz-label">{t('Customer')}</span><select class="wz-input" name="customer_id" required><option value="">{t('Choose a customer…')}</option>{#each d.customers as c (c.id)}<option value={c.id}>{c.customer_code} · {c.name}</option>{/each}</select></label>
					<label class="wz-field"><span class="wz-label">{t('Title')}</span><input class="wz-input" name="title" minlength="2" maxlength="200" required /></label>
					<div class="f2">
						<label class="wz-field"><span class="wz-label">{t('Type')}</span><select class="wz-input" name="contract_type">{#each ['MSA', 'SLA', 'NDA', 'ADDENDUM', 'OTHER'] as it (it)}<option value={it}>{it === 'OTHER' ? t('OTHERS') : it}</option>{/each}</select></label>
						<label class="wz-field"><span class="wz-label">{t('Start')}</span><input class="wz-input" type="date" name="start_date" /></label>
						<label class="wz-field"><span class="wz-label">{t('End')}</span><input class="wz-input" type="date" name="end_date" /></label>
					</div>
					<label class="wz-field"><span class="wz-label">{t('File')}</span><input type="file" name="file" accept=".jpg,.jpeg,.png,.pdf" required /><p class="wz-hint">{t('Photo max 3 MB · PDF max 10 MB')}</p></label>
					<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="upload" class="wz-icon" />{t('Upload')}</button></div>
				</form>
			</section>
		</div>
	{/if}
</div>

<WzDialog bind:open={delOpen} danger title={t('Delete this contract and its file?')} desc={del?.title ?? ''} yes={t('Delete')} busy={busy} onconfirm={remove} />
