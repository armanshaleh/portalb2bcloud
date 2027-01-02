<script lang="ts">
	/*
	 * KONTRAK LAYOUT - Detail SPK (board kanvas spk-view)
	 * Header: kembali, nomor SPK + lencana, "pelanggan", Unduh PDF. g.gmain: SPK (kv) | Lokasi Instalasi (alamat, koordinat,
	 *   kontak). g.g2: Perangkat/Material | Checklist. Progres (Berangkat / Tiba / Selesai, min. 3 foto). g.g2: Foto & Berkas
	 *   (grid foto, unggah) | Laporan Kerja. Zona Batalkan SPK (NOC).
	 */
	import '$lib/pages/spk-view.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';
	import ColoWo from '$lib/wz/ColoWo.svelte';

	type Wo = Record<string, any> & { id: string; wo_number: string; status: string; executor: string; photo_count: number; customer_name: string; customer_code: string };
	type F = { id: string; kind: string; original_name: string; uploaded_by_name: string | null; created_at: string ; item: string | null };
	type Data = { wo: Wo; files: F[]; can_work: boolean; min_photos: number; materials: { name: string; qty: string | number; sn: string | null }[]; checklist: string[]; coords: string | null; colo: any };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/wo/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const wo = $derived(d?.wo);
	const ST: Record<string, [string, string]> = { ASSIGNED: ['warning', 'Scheduled'], ON_THE_WAY: ['info', 'On the Way'], ON_SITE: ['info', 'On Site'], DONE: ['success', 'Done'], CANCELLED: ['neutral', 'Cancelled'] };
	$effect(() => {
		if (!wo) return;
		const b = ST[wo.status] ?? ['neutral', wo.status];
		setHead(wo.wo_number, `${wo.customer_name}, ${wo.customer_code}`, { back: `${base}/backend/wo`, mobileTitle: 'Work Order', badges: [{ tone: b[0], text: b[1] }], acts: [{ href: `/files/spk/${wo.id}/pdf`, icon: 'download', label: t('Download PDF') }, ...(d?.colo && wo.status === 'DONE' ? [{ href: `/files/spk/${wo.id}/pdf?v=issued`, icon: 'download', label: t('Issued version') }] : [])] });
	});
	const caps = $derived(session.me?.caps ?? {});
	let busy = $state(false);
	async function status(action: string) {
		busy = true;
		const res = await postForm(`/backend/wo/${id}/status`, { action });
		busy = false;
		dlg = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	async function upload(e: SubmitEvent) {
		e.preventDefault();
		const el = e.currentTarget as HTMLFormElement;
		const ph = (el.querySelector('input[name=photos]') as HTMLInputElement).files;
		if (ph && ph.length > 10) { toast(t('Photos (Up to 10 at Once)'), 'error'); return; }
		busy = true;
		const res = await postMultipart(`/backend/wo/${id}/files`, new FormData(el));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { el.reset(); pd.load(true); }
	}
	let rep = $state({ report_notes: '', device_sn: '', device_ip: '' });
	let init = '';
	$effect(() => { if (wo && init !== wo.id) { init = wo.id; rep = { report_notes: wo.report_notes ?? '', device_sn: wo.device_sn ?? '', device_ip: wo.device_ip ?? '' }; } });
	async function saveReport(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm(`/backend/wo/${id}/report`, rep);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	async function cancel() {
		busy = true;
		const res = await postForm(`/backend/wo/${id}/cancel`, {});
		busy = false;
		dlg = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	let dlg = $state('');
	// WO Colocation: foto, laporan dan tombol selesai hanya di tab Checklist.
	let coloTab = $state('devices');
	let open = $state(false);
	$effect(() => { open = !!dlg; });
	const photos = $derived((d?.files ?? []).filter((f) => f.kind === 'PHOTO'));
	// Foto yang sudah menempel di butir checklist tidak ditampilkan lagi di kartu Foto & file.
	const loose = $derived(d?.colo ? photos.filter((f) => !d.colo.checklist.includes(f.item ?? '')) : photos);
	const notReady = $derived(
		d?.colo ? d.colo.checklist.some((c: string) => !d.colo.checked.includes(c) || !photos.some((f) => f.item === c)) : (d?.wo.photo_count ?? 0) < (d?.min_photos ?? 0)
	);
	const reports = $derived((d?.files ?? []).filter((f) => f.kind === 'REPORT'));
</script>

<div class="pg-spk-view" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 320px"></section><section class="wz-card wz-skel" style="height: 320px"></section></div>
	{:else if d && wo}
		<div class={d.colo ? 'stack' : 'g gmain'}>
			<section class="wz-card">
				{#if !d.colo}<CardHead title={t('Work Order')} sub={wo.wo_number} />{/if}
				<dl class="kv">
					{#if !d.colo}<dt>{t('Customer')}</dt><dd>{wo.customer_name}, {wo.customer_code}</dd>{/if}
					{#if wo.ba_number}<dt>{t('Reference')}</dt><dd>{#if caps.noc || caps.approve}<a class="code" href="/app/backend/docs/{wo.ba_id}">{wo.ba_number}</a>{:else}{wo.ba_number}{/if}</dd>{/if}
					<dt>{t('Schedule')}</dt><dd>{wo.scheduled_at ? datetime(wo.scheduled_at) : '-'}</dd>
					{#if !d.colo}<dt>{t('Done by')}</dt><dd>{#if wo.executor === 'VENDOR'}{t('Vendor')}: {wo.vendor_name}{#if wo.vendor_pic}{', '}{wo.vendor_pic}{/if}{#if wo.vendor_phone}{', '}{wo.vendor_phone}{/if}{:else}{wo.assignees || '-'}{/if}</dd>{/if}
					{#if wo.instructions}<dt>{t('Instructions')}</dt><dd style="white-space: pre-line">{wo.instructions}</dd>{/if}
					{#if !d.colo && wo.started_at}<dt>{t('On the Way')}</dt><dd>{datetime(wo.started_at)}</dd>{/if}
					{#if !d.colo && wo.arrived_at}<dt>{t('On Site')}</dt><dd>{datetime(wo.arrived_at)}</dd>{/if}
					{#if !d.colo && wo.completed_at}<dt>{t('Completed')}</dt><dd>{datetime(wo.completed_at)}</dd>{/if}
				</dl>
			</section>
			{#if !d.colo}
			<section class="wz-card">
				<CardHead title={t('Installation Site')} />
				<dl class="kv">
					<dt>{t('Address')}</dt><dd style="white-space: pre-line">{wo.site_address || '-'}</dd>
					{#if d.coords}<dt>{t('Coordinates')}</dt><dd><a href="https://www.google.com/maps?q={d.coords.replace(/\s/g, '')}" target="_blank" rel="noopener">{d.coords}, {t('Open in Maps')}</a></dd>{/if}
					<dt>{t('Site Contact')}</dt><dd>{wo.site_pic || '-'}</dd>
					<dt>{t('Mobile No.')}</dt><dd>{#if wo.site_phone}<a href="tel:{wo.site_phone}">{wo.site_phone}</a>{:else}-{/if}</dd>
				</dl>
			</section>
			{/if}
		</div>
		{#if d.colo}
			<ColoWo {id} bind:tab={coloTab} colo={d.colo} {photos} site={{ pic: wo.site_pic, phone: wo.site_phone }} canEdit={d.can_work} onsaved={() => pd.load(true)} />
		{:else if d.materials.length || d.checklist.length}
			<div class="g g2">
				{#if d.materials.length}
					<section class="wz-card">
						<CardHead title={t('Devices / Materials')} sub="{d.materials.length} {t('items')}" />
						<div class="wz-table-wrap"><table class="wz-table"><thead><tr><th>{t('Item')}</th><th class="num">{t('Qty')}</th><th>SN</th></tr></thead>
							<tbody>{#each d.materials as m, i (i)}<tr><td>{m.name}</td><td class="num">{m.qty}</td><td class="code">{m.sn || '-'}</td></tr>{/each}</tbody></table></div>
					</section>
				{/if}
				{#if d.checklist.length}
					<section class="wz-card">
						<CardHead title={t('Work Checklist')} />
						<ul class="stack-s" style="margin: 0; padding: 0; list-style: none">{#each d.checklist as c, i (i)}<li class="row" style="flex-wrap: nowrap; align-items: flex-start; gap: 10px"><span style="color: {wo.status === 'DONE' ? 'var(--success)' : 'var(--ink-3)'}"><Icon name="circle-check" class="wz-icon" /></span><span>{c}</span></li>{/each}</ul>
					</section>
				{/if}
			</div>
		{/if}
		{#if d.can_work && (!d.colo || coloTab === 'check' || (wo.executor === 'TEKNISI' && wo.status !== 'ON_SITE'))}
			<section class="wz-card">
				<CardHead title={t('Progress')} />
				<div class="row">
					{#if wo.executor === 'TEKNISI' && wo.status === 'ASSIGNED'}<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => status('start')}><Icon name="send" class="wz-icon" />{t("I'm on my way")}</button>
					{:else if wo.executor === 'TEKNISI' && wo.status === 'ON_THE_WAY'}<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => status('arrive')}><Icon name="map-pin" class="wz-icon" />{t('Arrived on Site')}</button>{/if}
					{#if wo.executor === 'VENDOR' || wo.status === 'ON_SITE'}<button class="wz-btn wz-btn--primary" type="button" disabled={notReady} onclick={() => (dlg = 'done')}><Icon name="circle-check" class="wz-icon" />{t('Mark as Done')}</button>{/if}
				</div>
				{#if d.colo}{#if notReady}<p class="wz-hint">{t('Every checklist item needs a photo and a tick before the work order can be closed.')}</p>{/if}
				{:else if notReady}<p class="wz-hint">{t('At least 3 photos are needed before the work order can be closed.')} ({wo.photo_count}/{d.min_photos})</p>{/if}
			</section>
		{/if}
		{#if !d.colo || coloTab === 'check'}
		<div class={d.colo ? 'stack' : 'g g2'}>
			<!-- WO Colocation teknisi: foto cukup lewat Daftar Periksa. -->
			{#if !d.colo || wo.executor === 'VENDOR'}
			<section class="wz-card">
				<CardHead title={t('Photos & Files')} sub="{loose.length} {t('photos')}" />
				{#if loose.length}<div class="photo-grid">{#each loose as f (f.id)}<a href="/files/spk/{wo.id}/f/{f.id}" target="_blank" rel="noopener"><img src="/files/spk/{wo.id}/f/{f.id}" alt={f.original_name} loading="lazy" /></a>{/each}</div>{/if}
				{#if reports.length}<ul class="wz-list">{#each reports as f (f.id)}<li><a class="wz-lrow" href="/files/spk/{wo.id}/f/{f.id}" target="_blank" rel="noopener"><div style="min-width: 0"><p class="wz-lrow__title fn-t" title={f.original_name}>{f.original_name}</p><p class="wz-lrow__meta">{t('Report')}, {f.uploaded_by_name ?? ''}, {datetime(f.created_at)}</p></div></a></li>{/each}</ul>{/if}
				{#if !d.files.length}<p class="muted">{t('No photos yet.')}</p>{/if}
				{#if d.can_work}
					<form class="stack" onsubmit={upload}>
						<label class="wz-field"><span class="wz-label">{t('Photos (Up to 10 at Once)')}</span><input type="file" name="photos" accept=".jpg,.jpeg,.png" multiple /></label>
						<label class="wz-field"><span class="wz-label">{t('Report File (Optional)')}</span><input type="file" name="report" accept=".pdf,.jpg,.jpeg,.png" /></label>
						<div class="row-end"><button class="wz-btn wz-btn--outline" type="submit" disabled={busy}><Icon name="upload" class="wz-icon" />{t('Upload')}</button></div>
					</form>
				{/if}
			</section>
			{/if}
			<section class="wz-card">
				<CardHead title={t('Work Report')} />
				{#if d.can_work}
					<form class="stack" onsubmit={saveReport}>
						<label class="wz-field"><span class="wz-label">{t('Notes')}</span><textarea placeholder={t('Example: installation done, link is up')} class="wz-input" rows="4" maxlength="4000" bind:value={rep.report_notes}></textarea></label>
						{#if !d.colo}
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Device Serial Number')}</span><input placeholder="SN123456789" class="wz-input" bind:value={rep.device_sn} maxlength="200" /></label>
							<label class="wz-field"><span class="wz-label">{t('Device IP')}</span><input placeholder="103.0.2.10" class="wz-input" bind:value={rep.device_ip} maxlength="200" /></label>
						</div>
						{/if}
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save Report')}</button></div>
					</form>
				{:else}
					<dl class="kv">
						<dt>{t('Notes')}</dt><dd style="white-space: pre-line">{wo.report_notes || '-'}</dd>
						<dt>{t('Device Serial Number')}</dt><dd>{wo.device_sn || '-'}</dd>
						<dt>{t('Device IP')}</dt><dd>{wo.device_ip || '-'}</dd>
					</dl>
				{/if}
			</section>
		</div>
		{/if}
		{#if caps.noc_manage && !['DONE', 'CANCELLED'].includes(wo.status)}
			<div class="wz-danger"><span class="wz-danger__label">{t('Work no longer needed?')}</span><button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => (dlg = 'cancel')}>{t('Cancel Work Order')}</button></div>
		{/if}
	{/if}
</div>

{#if dlg === 'done'}
	<WzDialog bind:open onclose={() => (dlg = '')} icon="circle-check" title={t('Mark this work order as done?')} yes={t('Mark as Done')} busy={busy} onconfirm={() => status('done')} />
{:else if dlg === 'cancel'}
	<WzDialog bind:open onclose={() => (dlg = '')} danger title={t('Cancel this work order?')} yes={t('Cancel Work Order')} busy={busy} onconfirm={cancel} />
{/if}
