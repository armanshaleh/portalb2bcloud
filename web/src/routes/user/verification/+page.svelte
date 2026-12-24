<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Verifikasi Lanjutan (board kanvas c-verify / c-verify-sent)
	 * Banner atas: info (belum dikirim) / sukses "Dokumen terkirim" (diperiksa) / sukses disetujui.
	 * g.gside — kiri kartu form: Akta Pendirian (f2 No + Tanggal, Notaris, file), Akta Perubahan Terakhir (+ "Tidak ada akta
	 *   perubahan"), SK Kemenkumham (f2), NIB; file terunggah tampil `.rg-file` (nama · ukuran · Terunggah · Ganti),
	 *   belum ada → dropzone putus-putus. Terkunci (hanya baca) saat diperiksa / sudah disetujui.
	 * Kanan: Status Dokumen (lencana per dokumen) + Yang Anda Dapatkan. Tablet/HP satu kolom.
	 */
	import '$lib/pages/c-verify.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { filesize, datetime } from '$lib/format';
	import { postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type V = { company_name: string | null; customer_code: string; akta_pendirian_no: string | null; akta_pendirian_date: string | null; akta_pendirian_notary: string | null; no_akta_perubahan: boolean; akta_perubahan_no: string | null; akta_perubahan_date: string | null; akta_perubahan_notary: string | null; kemenkumham_sk: string | null; kemenkumham_sk_date: string | null; nib_number: string | null };
	type Doc = { doc_type: string; original_name: string; file_size: number; status: string; review_note: string | null; created_at: string };
	type Data = { data: V; docs: Doc[]; level: string | null; pending: boolean; sent_at: string | null };
	const pd = new PageData<Data>(() => '/user/verification');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => setHead(t('Advanced Verification'), t('Complete the documents to order Wise Cloud & Wise Network'), { back: `${base}/account` }));
	const ro = $derived(!!d && (d.pending || d.level === 'ADVANCED'));
	const doc = (k: string) => d?.docs.find((x) => x.doc_type === k);
	const NAMES: [string, string][] = [['AKTA', 'Deed of Establishment'], ['AKTA_PERUBAHAN', 'Latest Deed of Amendment'], ['SK_KEMENKUMHAM', 'Kemenkumham SK'], ['NIB', 'NIB']];

	let f = $state<Record<string, string>>({});
	let noAmend = $state(false);
	let picked = $state<Record<string, string>>({});
	let init = false;
	$effect(() => {
		if (!d || init) return;
		init = true;
		const v = d.data as unknown as Record<string, unknown>;
		for (const k of ['akta_pendirian_no', 'akta_pendirian_date', 'akta_pendirian_notary', 'akta_perubahan_no', 'akta_perubahan_date', 'akta_perubahan_notary', 'kemenkumham_sk', 'kemenkumham_sk_date', 'nib_number']) f[k] = (v[k] as string | null) ?? '';
		noAmend = d.data.no_akta_perubahan;
	});
	let busy = $state(false);
	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postMultipart('/user/verification', new FormData(e.currentTarget as HTMLFormElement, e.submitter));
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { picked = {}; pd.load(true); }
	}
</script>

{#snippet field(label: string, name: string, type = 'text', max = 120, ph = '')}
	<label class="wz-field"><span class="wz-label">{t(label)}</span><input class="wz-input" {name} {type} maxlength={max} placeholder={ph} readonly={ro} data-empty={type !== 'date' || f[name] ? undefined : ''} bind:value={f[name]} /></label>
{/snippet}
{#snippet filebox(label: string, key: string)}
	{@const x = doc(key)}
	<div class="wz-field"><span class="wz-label">{t(label)}</span>
		{#if x && !picked[key]}
			<div class="rg-file"><Icon name="file-text" class="wz-icon" /><span class="n">{x.original_name} · {filesize(x.file_size)}</span><span class="rg-ok"><Icon name="circle-check" class="wz-icon" /> {t('Uploaded')}</span>
				{#if !ro}<label class="wz-btn wz-btn--ghost wz-btn--sm">{t('Replace')}<input type="file" name={key} accept={['KTP', 'KTP_DIRECTOR', 'NPWP'].includes(key) ? '.png,.jpg,.jpeg' : '.pdf'} hidden onchange={(e) => (picked[key] = (e.currentTarget as HTMLInputElement).files?.[0]?.name ?? '')} /></label>{/if}
			</div>
		{:else if !ro}
			<label class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 10px 12px; background: var(--surface-2); flex-wrap: nowrap; cursor: pointer">
				<span class="wz-btn wz-btn--outline wz-btn--sm"><Icon name="upload" class="wz-icon" />{t('Choose File')}</span>
				<span class="cap" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0">{picked[key] || t('No file yet')}</span>
				<input type="file" name={key} accept={['KTP', 'KTP_DIRECTOR', 'NPWP'].includes(key) ? '.png,.jpg,.jpeg' : '.pdf'} hidden onchange={(e) => (picked[key] = (e.currentTarget as HTMLInputElement).files?.[0]?.name ?? '')} />
			</label>
			<p class="wz-hint">{t('PDF/JPG/PNG, max 10 MB')}</p>
		{:else}
			<p class="cap">{t('Not uploaded')}</p>
		{/if}
	</div>
{/snippet}

<div class="pg-c-verify" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gside"><section class="wz-card wz-skel" style="height: 520px"></section><section class="wz-card wz-skel" style="height: 300px"></section></div>
	{:else if d}
		{#if d.level === 'ADVANCED'}
			<WzBanner tone="success" icon="circle-check" title={t('Advanced Verification approved')}>{t('You can now order Wise Cloud and Wise Network.')}</WzBanner>
		{:else if d.pending}
			<WzBanner tone="success" icon="circle-check" title={t('Documents sent')}>{t('Our team reviews your documents within 1 business day. You will receive an email once Advanced Verification is approved.')}</WzBanner>
		{:else}
			<WzBanner tone="info" icon="info-circle">{t('Deed, Kemenkumham SK and NIB details are printed on the Wise Cloud and Wise Network Subscription Form. PDF/JPG/PNG, max 10 MB per file.')}</WzBanner>
		{/if}
		<div class="g gside">
			<section class="wz-card">
				<CardHead title={t('Advanced Verification Documents')} sub={d.pending && d.sent_at ? `${t('Sent')} ${datetime(d.sent_at)} · ${t('cannot be changed during review')}` : `${d.data.company_name ?? ''} · ${d.data.customer_code}`} />
				<form class="stack" onsubmit={submit}>
					<p class="rg-doc">{t('Deed of Establishment')}</p>
					<div class="f2">{@render field('Deed No.', 'akta_pendirian_no', 'text', 40, '01,-')}{@render field('Deed Date', 'akta_pendirian_date', 'date')}</div>
					{@render field('Notary Name', 'akta_pendirian_notary', 'text', 120, 'John Doe, S.H., M.Kn.')}
					{@render filebox('Deed of Establishment File', 'AKTA')}
					<div class="rg-sub" style="border-top: 0; padding-top: 0; margin: 6px 0 -6px"><span style="font-size: 13px; font-weight: 600">{t('Latest Deed of Amendment')}</span><label class="check"><input type="checkbox" name="no_akta_perubahan" value="1" bind:checked={noAmend} disabled={ro} /><span>{t('No deed of amendment')}</span></label></div>
					{#if !noAmend}
						<div class="f2">{@render field('Deed No.', 'akta_perubahan_no', 'text', 40, '02,-')}{@render field('Deed Date', 'akta_perubahan_date', 'date')}</div>
						{@render field('Notary Name', 'akta_perubahan_notary', 'text', 120, 'Jane Doe, S.H., M.Kn.')}
						{@render filebox('Latest Deed of Amendment File', 'AKTA_PERUBAHAN')}
					{/if}
					<p class="rg-doc">{t('Kemenkumham SK')}</p>
					<div class="f2">{@render field('SK No.', 'kemenkumham_sk', 'text', 64, 'AHU-0000000.AH.01.01.Tahun 2026')}{@render field('SK Date', 'kemenkumham_sk_date', 'date')}</div>
					{@render filebox('Kemenkumham SK File', 'SK_KEMENKUMHAM')}
					<p class="rg-doc">NIB</p>
					{@render field('NIB Number', 'nib_number', 'text', 32, '1234567890123')}
					{@render filebox('NIB File', 'NIB')}
					{#if !ro}<div class="row-end"><button class="wz-btn wz-btn--outline" type="submit" name="draft" value="1" formnovalidate disabled={busy}>{t('Save Draft')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Send for Verification')}</button></div>{/if}
				</form>
			</section>
			<div class="stack">
				<section class="wz-card r-center">
					<CardHead title={t('Document Status')}>{#if d.level === 'ADVANCED'}<Badge tone="success" text={t('Approved')} />{:else if d.pending}<Badge tone="warning" text={t('Awaiting Review')} />{:else}<Badge tone="neutral" text={t('Not sent')} />{/if}</CardHead>
					<ul class="wz-list">
						{#each NAMES as [key, label] (key)}
							{@const x = doc(key)}
							{@const skip = key === 'AKTA_PERUBAHAN' && d.data.no_akta_perubahan}
							<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{t(label)}</p><p class="wz-lrow__meta">{#if x}{t('Uploaded')}{#if x.status === 'REJECTED' && x.review_note}{' · '}{x.review_note}{/if}{:else if skip}{t('No deed of amendment')}{:else}{t('Not uploaded')}{/if}</p></div>
								<div class="wz-lrow__end">{#if x}{#if x.status === 'VERIFIED'}<Badge tone="success" text={t('Verified')} />{:else if x.status === 'REJECTED'}<Badge tone="danger" text={t('Rejected')} />{:else if d.pending}<Badge tone="warning" text={t('Under Review')} />{:else}<Badge tone="info" text={t('Ready')} />{/if}{:else if skip}<Badge text="—" />{:else}<Badge text={t('Missing')} />{/if}</div></div></li>
						{/each}
					</ul>
				</section>
				<section class="wz-card">
					<CardHead title={t('What You Get')} />
					<div class="lv-lines" style="margin-top: 0"><div class="on"><Icon name="circle-check" class="wz-icon" />{t('Wise Cloud ordering')}</div><div class="on"><Icon name="circle-check" class="wz-icon" />{t('Wise Network ordering')}</div></div>
					<p class="cap" style="margin-top: 10px">{t('Unlocked once Advanced Verification is approved. Review takes at most 1 business day.')}</p>
				</section>
			</div>
		</div>
	{/if}
</div>
