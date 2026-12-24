<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pengumuman staf (board kanvas ann)
	 * g.gside: kiri Pengumuman Baru (kategori, judul, pesan, lampiran ≤5 PDF/PNG, Simpan Draf / Terbitkan); kanan daftar
	 *   pengumuman (judul, "kategori · terbit/draf · lampiran", Draf, hapus, Tarik/Terbitkan).
	 */
	import '$lib/pages/ann.css';
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type A = { id: string; title: string; category: string; is_published: boolean; created_at: string; files: unknown[] };
	const pd = new PageData<{ rows: A[] }>(() => '/backend/announcements');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const CATS: Record<string, string> = { GENERAL: 'General Info', MAINTENANCE: 'Scheduled Maintenance', NETWORK_UPGRADE: 'Network Upgrade', INCIDENT: 'Emergency Incident' };
	let busy = $state(false);
	let formEl: HTMLFormElement | undefined = $state();
	async function submit(publish: string) {
		if (!formEl || !formEl.reportValidity()) return;
		const files = (formEl.querySelector('input[type=file]') as HTMLInputElement).files;
		if (files && files.length > 5) { toast(t('Max 5 files · PDF max 10 MB, PNG max 2 MB.'), 'error'); return; }
		const fd = new FormData(formEl);
		fd.set('publish', publish);
		busy = true;
		const res = await postMultipart('/backend/announcements', fd);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { formEl.reset(); annNames = ''; pd.load(true); }
	}
	async function act(url: string) {
		busy = true;
		const res = await postForm(url, {});
		busy = false;
		delOpen = false;
		pullOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	let target = $state<A | null>(null);
	let delOpen = $state(false);
	let pullOpen = $state(false);
	let annFiles: HTMLInputElement | undefined = $state();
	let annNames = $state('');
</script>

<div class="pg-ann" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<div class="g gside">
			<section class="wz-card">
				<CardHead title={t('New Announcement')} />
				<form class="stack" bind:this={formEl} onsubmit={(e) => { e.preventDefault(); submit('1'); }}>
					<label class="wz-field"><span class="wz-label">{t('Category')}</span><select class="wz-input" name="category">{#each Object.entries(CATS) as [k, v] (k)}<option value={k}>{t(v)}</option>{/each}</select></label>
					<label class="wz-field"><span class="wz-label">{t('Title')}</span><input placeholder={t('Example: scheduled maintenance')} class="wz-input" name="title" minlength="3" maxlength="150" required /></label>
					<label class="wz-field"><span class="wz-label">{t('Message')}</span><textarea placeholder={t('Example: maintenance on 5 January 2027, 01:00–03:00 WIB')} class="wz-input" name="body" rows="4" minlength="3" maxlength="4000" required></textarea></label>
					<div class="wz-field"><span class="wz-label">{t('Attachments (Optional)')}</span><div class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 8px 10px; background: var(--surface-2); flex-wrap: nowrap"><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => annFiles?.click()}><Icon name="upload" class="wz-icon" />{t('Choose File')}</button><span class="cap" style="min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{annNames || t('No file yet')}</span></div><input bind:this={annFiles} type="file" name="files" accept=".pdf,.png" multiple hidden onchange={() => (annNames = [...(annFiles?.files ?? [])].map((f) => f.name).join(', '))} /><p class="wz-hint">{t('Max 5 files · PDF max 10 MB, PNG max 2 MB.')}</p></div>
					<p class="cap">{t('Published announcements are sent as a notification to every verified customer.')}</p>
					<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => submit('0')}>{t('Save Draft')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="send" class="wz-icon" />{t('Publish')}</button></div>
				</form>
			</section>
			<section class="wz-card">
				<CardHead title={t('Announcements')} sub="{d?.rows.length ?? 0} {t('announcements')}" />
				{#if pd.loading && !d}
					<div class="wz-skel" style="height: 240px; border-radius: 16px"></div>
				{:else if d && d.rows.length}
					<ul class="wz-list">
						{#each d.rows as a (a.id)}
							<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title" style="white-space: normal">{a.title}</p><p class="wz-lrow__meta">{t(CATS[a.category] ?? a.category)} · {#if a.is_published}{t('published')} {datetime(a.created_at)}{:else}{t('draft')}{/if}{#if a.files?.length}{' · '}{a.files.length} {t('attachment')}{/if}</p></div>
								<div class="wz-lrow__end">
									{#if !a.is_published}<span class="wz-badge wz-badge--neutral">{t('Draft')}</span>{/if}
									<button class="wz-iconbtn" type="button" aria-label={t('Delete')} style="color: var(--danger)" onclick={() => { target = a; delOpen = true; }}><Icon name="trash" class="wz-icon" /></button>
									{#if a.is_published}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => { target = a; pullOpen = true; }}>{t('Withdraw')}</button>
									{:else}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" disabled={busy} onclick={() => act(`/backend/announcements/${a.id}/toggle`)}>{t('Publish')}</button>{/if}
								</div></div></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="speakerphone" title={t('No announcements yet')} text={t('Publish maintenance windows and news for your customers.')} />
				{/if}
			</section>
		</div>
	{/if}
</div>

<WzDialog bind:open={delOpen} danger title={t('Delete this announcement?')} desc={target?.title ?? ''} yes={t('Delete')} busy={busy} onconfirm={() => target && act(`/backend/announcements/${target.id}/delete`)} />
<WzDialog bind:open={pullOpen} danger title={t('Withdraw this announcement? Customers no longer see it.')} desc={target?.title ?? ''} yes={t('Withdraw')} busy={busy} onconfirm={() => target && act(`/backend/announcements/${target.id}/toggle`)} />
