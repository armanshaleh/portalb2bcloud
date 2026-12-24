<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tiket Baru (board kanvas c-ticket-new)
	 * Satu kartu "Isi Tiket" di tengah (maks 760px): Kategori, Layanan Terkait (opsional), Subjek, fieldset rincian sesuai
	 *   kategori (Kunjungan DC / Barang Masuk / Barang Keluar; dua kolom f2 di tablet/desktop, satu kolom di HP), Deskripsi,
	 *   tombol Kirim Tiket (lebar penuh di HP). Kategori operasional hanya untuk akun terverifikasi.
	 */
	import '$lib/pages/c-ticket-new.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { CATEGORY } from '$lib/tickets';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Data = { fields: [string, [string, string][]][]; services: [string, string, string][]; preselect: string | null; verified: boolean };
	const pd = new PageData<Data>(() => '/user/tickets/new');
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const ALL = ['GENERAL', 'TECHNICAL', 'VISIT_DC', 'GOODS_IN', 'GOODS_OUT', 'REACTIVATION', 'BILLING'];
	const cats = $derived(d?.verified ? ALL : ['GENERAL', 'BILLING', 'REACTIVATION']);
	let category = $state(page.url.searchParams.get('category') ?? 'GENERAL');
	let service = $state(page.url.searchParams.get('service') ?? '');
	const extra = $derived(d?.fields.find(([c]) => c === category)?.[1] ?? []);
	const EX: Record<string, string> = { visitors: 'John Doe, Jane Doe', identity_numbers: '1234567890123456', device_type: 'Server 1U', brand_model: 'Dell R740', serial_number: 'SN123456789', rack_u: '12-13', withdrawal_details: 'Example: remove 1 server from rack A-12' };
	const wide = (k: string) => ['visitors', 'identity_numbers', 'withdrawal_details'].includes(k);
	let sending = $state(false);
	async function submit(e: SubmitEvent) {
		e.preventDefault();
		sending = true;
		const res = await postMultipart('/user/tickets', new FormData(e.currentTarget as HTMLFormElement));
		sending = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) goto(`${base}/user/tickets`);
	}
</script>

<div class="pg-c-ticket-new" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 420px; max-width: 760px; width: 100%; margin: 0 auto"></section>
	{:else if d}
		<div class="stack" style="max-width: 760px; width: 100%; margin: 0 auto">
			<section class="wz-card">
				<CardHead title={t('Ticket Details')} sub={t('Complete it so our team can handle it right away.')} />
				<form class="stack" onsubmit={submit}>
					<label class="wz-field"><span class="wz-label">{t('Category')}</span><select class="wz-input" name="category" bind:value={category}>{#each cats as c (c)}<option value={c}>{t(CATEGORY[c])}</option>{/each}</select></label>
					{#if d.services.length}
						<label class="wz-field"><span class="wz-label">{t('Related Service (Optional)')}</span><select class="wz-input" name="service_id" bind:value={service}><option value="">—</option>{#each d.services as [sid, code, name] (sid)}<option value={sid}>{code} · {name}</option>{/each}</select></label>
					{/if}
					<label class="wz-field"><span class="wz-label">{t('Subject')}</span><input placeholder={t('Example: internet connection is slow')} class="wz-input" name="subject" minlength="3" maxlength="200" required /></label>
					{#if extra.length}
						<fieldset style="border: 1px solid var(--line); border-radius: 16px; background: var(--surface-2); padding: 16px; margin: 0">
							<legend class="cap" style="font-weight: 600; padding: 0 4px">{t(CATEGORY[category])}</legend>
							<div class="f2">
								{#each extra as [k, lbl] (k)}
									<label class="wz-field" style={wide(k) ? 'grid-column: 1 / -1' : ''}><span class="wz-label">{t(lbl)}</span>
										{#if wide(k)}<textarea class="wz-input" placeholder={t(EX[k] ?? '')} name="d_{k}" rows="2" maxlength="1000"></textarea>
										{:else if k === 'schedule'}<input data-empty="" class="wz-input" type="datetime-local" name="d_{k}" />
										{:else if k === 'removal_date'}<input data-empty="" class="wz-input" type="date" name="d_{k}" />
										{:else}<input class="wz-input" placeholder={t(EX[k] ?? '')} name="d_{k}" maxlength="1000" />{/if}
									</label>
								{/each}
							</div>
							{#if category === 'GOODS_OUT'}
								<label class="wz-field" style="margin-top: 16px"><span class="wz-label">{t('Authorization Letter')}</span><input type="file" name="file" accept=".jpg,.jpeg,.png,.pdf" required /><p class="wz-hint">{t('Photo max 2 MB · PDF max 10 MB')}</p></label>
							{/if}
						</fieldset>
					{/if}
					<label class="wz-field"><span class="wz-label">{t('Description')}</span><textarea placeholder={t('Example: slow since this morning, all users affected')} class="wz-input" name="description" rows="3" maxlength="4000"></textarea></label>
					<div class="row-end"><button class="wz-btn wz-btn--primary grow" type="submit" disabled={sending}><Icon name="send" class="wz-icon" />{t('Send Ticket')}</button></div>
				</form>
			</section>
		</div>
	{/if}
</div>
