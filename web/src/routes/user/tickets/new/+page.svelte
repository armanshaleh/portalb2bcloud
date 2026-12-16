<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Tiket baru
	 * Mobile (<768): satu kartu form, field 1 kolom (44px); tombol Kirim lebar penuh di bagian bawah kartu.
	 * Tablet (768–1023): kartu di tengah (max-w-3xl mx-auto); field detail kategori 2 kolom; gap-5.
	 * Desktop (≥1024): sama seperti tablet di dalam max-w-7xl; tombol Kirim rata kanan.
	 * Overlap diantisipasi: nama layanan panjang di select (w-full min-w-0), nama file lampiran (truncate).
	 */
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { postMultipart } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { TICKET_CATEGORY } from '$lib/status';
	import { inputCls, textareaCls, labelCls } from '$lib/ui';
	import Card from '$lib/components/Card.svelte';
	import Banner from '$lib/components/Banner.svelte';
	import Button from '$lib/components/Button.svelte';
	import Icon from '$lib/components/Icon.svelte';

	type Data = { fields: [string, [string, string][]][]; services: [string, string, string][]; verified: boolean };
	const pd = new PageData<Data>(() => '/user/tickets/new');
	onMount(() => pd.load());

	let category = $state('GENERAL');
	let busy = $state(false);
	let error = $state('');
	const allowed = $derived(pd.data?.verified === false ? ['GENERAL', 'BILLING', 'REACTIVATION'] : Object.keys(TICKET_CATEGORY));
	const extra = $derived(pd.data?.fields.find(([c]) => c === category)?.[1] ?? []);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = '';
		busy = true;
		const res = await postMultipart('/user/tickets', new FormData(e.currentTarget as HTMLFormElement));
		busy = false;
		if (res.ok) {
			toast(res.message ?? t('Ticket submitted.'), 'success');
			location.href = res.redirect || `${base}/user/tickets`;
		} else error = res.message ?? t('Something went wrong. Try again.');
	}
</script>

<div class="mx-auto flex w-full max-w-3xl flex-col gap-4">
	<a href="{base}/user/tickets" class="inline-flex min-h-11 w-fit items-center gap-2 rounded-xl px-2 text-[13px] font-semibold text-ink-2 hover:bg-hover hover:text-ink md:min-h-9"><Icon name="arrow-left" />{t('Back')}</a>
	<Card>
		{#if pd.data && !pd.data.verified}<Banner tone="warning">{t('Until your account is verified you can open General, Billing and Re-activation tickets.')}</Banner>{/if}
		<form class="flex flex-col gap-4" onsubmit={submit}>
			<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Category')}</span>
				<select name="category" bind:value={category} class={inputCls}>
					{#each allowed as c (c)}<option value={c}>{t(TICKET_CATEGORY[c])}</option>{/each}
				</select></label>
			{#if pd.data?.services.length}
				<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Related Service')} <span class="font-normal text-ink-3">{t('(optional)')}</span></span>
					<select name="service_id" class={inputCls}>
						<option value="">{t('Not about a specific service')}</option>
						{#each pd.data.services as [id, code, name] (id)}<option value={id}>{code} · {name}</option>{/each}
					</select></label>
			{/if}
			<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Subject')}</span>
				<input name="subject" minlength="3" maxlength="200" required class={inputCls} placeholder={t('Link down on rack A-12')} /></label>
			{#if extra.length}
				<fieldset class="grid grid-cols-1 gap-4 rounded-2xl border border-line bg-surface-2 p-4 md:grid-cols-2">
					<legend class="px-1 text-[12px] font-semibold text-ink-3">{t(TICKET_CATEGORY[category])}</legend>
					{#each extra as [k, lbl] (k)}
						<label class="flex min-w-0 flex-col gap-1.5 {['visitors', 'identity_numbers', 'withdrawal_details'].includes(k) ? 'md:col-span-2' : ''}"><span class={labelCls}>{t(lbl)}</span>
							{#if ['visitors', 'identity_numbers', 'withdrawal_details'].includes(k)}<textarea name="d_{k}" rows="2" maxlength="1000" class={textareaCls}></textarea>
							{:else if k === 'schedule'}<input type="datetime-local" name="d_{k}" class={inputCls} />
							{:else if k === 'removal_date'}<input type="date" name="d_{k}" class={inputCls} />
							{:else}<input name="d_{k}" maxlength="1000" class={inputCls} />{/if}
						</label>
					{/each}
				</fieldset>
			{/if}
			{#if category === 'GOODS_OUT'}
				<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Authorization Letter *')} <span class="font-normal text-ink-3">{t('(photo max 3 MB · PDF max 10 MB)')}</span></span>
					<input type="file" name="file" accept=".jpg,.jpeg,.png,.pdf" required class="min-h-11 w-full min-w-0 text-[13px] file:mr-3 file:min-h-10 file:rounded-xl file:border file:border-line-strong file:bg-surface file:px-3 file:font-semibold" /></label>
			{/if}
			<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Description')}</span>
				<textarea name="description" rows="4" maxlength="4000" class={textareaCls}></textarea></label>
			{#if error}<p class="rounded-xl border border-danger/40 bg-danger/10 px-3 py-2 text-[13px] text-danger" role="alert">{error}</p>{/if}
			<div class="flex justify-end border-t border-line pt-4">
				<Button type="submit" icon="send" loading={busy} disabled={pd.loading} class="w-full md:w-auto">{t('Submit Ticket')}</Button>
			</div>
		</form>
	</Card>
</div>
