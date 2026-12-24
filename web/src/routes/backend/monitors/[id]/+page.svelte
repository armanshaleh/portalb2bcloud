<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pengaturan Monitor (board kanvas monitor-edit)
	 * Header: kembali ke Monitor · "Monitor · nama" · tombol Hapus Monitor (ketik nama untuk konfirmasi).
	 * g.g2: Pengaturan (nama, lokasi, kategori + ID Kuma, aktif) | Akses Pelanggan (cari, daftar centang, Simpan Akses).
	 */
	import '$lib/pages/monitor-edit.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type M = { id: string; name: string; location: string | null; category: string; kuma_monitor_id: number | null; is_active: boolean };
	type C = { id: string; customer_code: string; name: string };
	type Data = { m: M; customers: C[]; assigned: string[] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/monitors/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	$effect(() => { if (d) setHead(d.m.name, t('Settings & customer access'), { back: `${base}/backend/monitors`, mobileTitle: 'Monitor Settings', danger: d.m.id ? { icon: 'trash', label: 'Delete Monitor', onclick: () => (delOpen = true) } : null }); });
	let f = $state({ name: '', location: '', category: 'FACILITY', kuma_id: '', is_active: true });
	let picked = $state<string[]>([]);
	let init = '';
	$effect(() => {
		if (!d || init === d.m.id) return;
		init = d.m.id;
		f = { name: d.m.name, location: d.m.location ?? '', category: d.m.category, kuma_id: d.m.kuma_monitor_id != null ? String(d.m.kuma_monitor_id) : '', is_active: d.m.is_active };
		picked = [...d.assigned];
	});
	let q = $state('');
	const shown = $derived((d?.customers ?? []).filter((c) => !q || `${c.customer_code} ${c.name}`.toLowerCase().includes(q.toLowerCase())));
	let busy = $state(false);
	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/backend/monitors', { id, name: f.name, location: f.location, category: f.category, kuma_id: f.kuma_id, is_active: f.is_active ? '1' : undefined });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	async function saveAccess(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm(`/backend/monitors/${id}/access`, { customer_ids: picked });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	let delOpen = $state(false);
	async function del(typed: string) {
		busy = true;
		const res = await postForm(`/backend/monitors/${id}/delete`, { confirm: typed });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) goto(`${base}/backend/monitors`);
	}
</script>

<div class="pg-monitor-edit" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g2"><section class="wz-card wz-skel" style="height: 360px"></section><section class="wz-card wz-skel" style="height: 360px"></section></div>
	{:else if d}
		<div class="g g2">
			<section class="wz-card">
				<CardHead title={t('Settings')} />
				<form class="stack" onsubmit={save}>
					<label class="wz-field"><span class="wz-label">{t('Name')}</span><input placeholder="Core Switch DC-1" class="wz-input" bind:value={f.name} maxlength="120" required /></label>
					<label class="wz-field"><span class="wz-label">{t('Location')}</span><input placeholder="Jakarta" class="wz-input" bind:value={f.location} maxlength="120" /></label>
					<div class="f2">
						<label class="wz-field"><span class="wz-label">{t('Category')}</span><select class="wz-input" bind:value={f.category}>{#each [['FACILITY', 'Facility / global'], ['DEDICATED', 'Dedicated (client)'], ['TRANSIT', 'Transit / peering']] as [v, l] (v)}<option value={v}>{t(l)}</option>{/each}</select></label>
						<label class="wz-field"><span class="wz-label">{t('Uptime Kuma Monitor ID')}</span><input placeholder="12" class="wz-input" bind:value={f.kuma_id} inputmode="numeric" /></label>
					</div>
					<label class="row" style="gap: 8px"><input type="checkbox" bind:checked={f.is_active} /> {t('Active (inactive monitors are hidden from customers)')}</label>
					<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
				</form>
			</section>
			<section class="wz-card">
				<CardHead title={t('Customer Access')} sub={t('Only checked customers see this monitor. Everyone else never sees it.')} />
				<form class="stack" onsubmit={saveAccess}>
					<input class="wz-input" type="search" bind:value={q} placeholder={t('Search customers')} aria-label={t('Search customers')} />
					<div style="max-height: 360px; overflow: auto" class="stack-s wz-scroll">
						{#each shown as c (c.id)}
							<label class="wz-lrow" style="grid-template-columns: auto minmax(0, 1fr) auto; cursor: pointer"><input type="checkbox" value={c.id} bind:group={picked} /><span class="wz-lrow__title">{c.name}</span><span class="cap code">{c.customer_code}</span></label>
						{:else}
							<p class="muted">{t('No customers found.')}</p>
						{/each}
					</div>
					<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save Access')}</button></div>
				</form>
			</section>
		</div>
	{/if}
</div>

<WzDialog bind:open={delOpen} danger title="{t('Delete monitor')} {d?.m.name ?? ''}?" desc={t('Its history and customer access are removed. This cannot be undone.')} code={d?.m.name ?? ''} yes={t('Delete')} busy={busy} onconfirm={del} />
