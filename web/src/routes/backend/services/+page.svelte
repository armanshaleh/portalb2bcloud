<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Layanan Aktif staf (board kanvas services)
	 * [Perlu Ditangguhkan: tugas NOC 3 bulan belum bayar] → g.gmain: kiri Layanan (tab status, cari kode/pelanggan/rak/IP/VLAN,
	 *   daftar + harga + lencana); kanan Tambah Layanan (pelanggan terverifikasi, produk, lini, nama, siklus/harga/setup/VLAN/
	 *   rak/U, IP, catatan, aktifkan sekarang).
	 */
	import { slug, tabFrom } from '$lib/tabs';
	import '$lib/pages/services.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { follow } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import MoneyInput from '$lib/wz/MoneyInput.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type S = { id: string; service_name: string; service_code: string; service_line: string | null; customer_code: string; customer_name: string; billing_cycle: string; rack: string | null; u_position: string | null; ip_addresses: string | null; vlan: string | null; unit_price: number; status: string };
	type Task = { id: string; customer_id: string; customer_name: string; customer_code: string; detail: string; active_services: number; created_at: string };
	type Data = { shown: S[]; filters: [string, number][]; customers: { id: string; customer_code: string; name: string }[]; products: { id: string; code: string; name: string; unit_price: number }[]; preselect: string | null; tasks: Task[] };
	const sp = page.url.searchParams;
	let status = $state(tabFrom(page.url, ['ALL', 'PENDING_ACTIVATION', 'ACTIVE', 'SUSPENDED', 'TERMINATED'], 'ALL'));
	let q = $state(sp.get('q') ?? '');
	const pd = new PageData<Data>(() => `/backend/services?status=${status}&q=${encodeURIComponent(q)}${sp.get('customer') ? `&customer=${sp.get('customer')}` : ''}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const LABELS: Record<string, string> = { ALL: 'All', PENDING_ACTIVATION: 'Pending Activation', ACTIVE: 'Active', SUSPENDED: 'Suspended', TERMINATED: 'Terminated' };
	const CYC: Record<string, string> = { MONTHLY: 'monthly', QUARTERLY: 'quarterly', ANNUALLY: 'annually' };
	const LINE: Record<string, string> = { NETWORK: 'Wise Network', CLOUD: 'Wise Cloud', MANAGED: 'Wise Managed' };
	const tone = (s: string) => (s === 'ACTIVE' ? 'success' : s === 'SUSPENDED' ? 'danger' : s === 'TERMINATED' ? 'neutral' : 'warning');
	function reload() { goto(`?tab=${slug(status)}${q ? `&q=${encodeURIComponent(q)}` : ''}`, { replaceState: true, keepFocus: true, noScroll: true }); pd.load(true); }
	let timer: ReturnType<typeof setTimeout>;
	const blank = () => ({ customer_id: '', product_id: '', service_line: '', service_name: '', billing_cycle: 'MONTHLY', unit_price: '', setup_fee: '', vlan: '', rack: '', u_position: '', ip_addresses: '', notes: '' });
	let f = $state<Record<string, string>>(blank());
	let activate = $state(false);
	let init = false;
	$effect(() => { if (d && !init) { init = true; if (d.preselect) f.customer_id = d.preselect; } });
	let busy = $state(false);
	async function add(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/backend/services', { ...f, activate: activate ? '1' : undefined });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { f = blank(); activate = false; if (res.redirect && res.redirect.includes('/services/')) follow(res.redirect); else pd.load(true); }
	}
	let task = $state<Task | null>(null);
	let taskOpen = $state(false);
	async function taskAct(id: string, action: string) {
		busy = true;
		const res = await postForm(`/backend/services/tasks/${id}`, { action });
		busy = false;
		taskOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	const empty = $derived(!!q || status !== 'ALL');
	let more = $state(false);
</script>

<div class="pg-services" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 420px"></section><section class="wz-card wz-skel" style="height: 420px"></section></div>
	{:else if d}
		{#if d.tasks.length}
			<section class="wz-card">
				<CardHead title={t('Needs Suspending')} sub={t('Three months unpaid and no payment promise. Switch the services off on the devices, then confirm here.')} />
				<ul class="wz-list">
					{#each d.tasks as tk (tk.id)}
						<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title"><a href="/app/backend/customers/{tk.customer_id}">{tk.customer_name}</a></p><p class="wz-lrow__meta"><span class="code">{tk.customer_code}</span> · {tk.detail} · {tk.active_services} {t('active services')} · {date(tk.created_at)}</p></div>
							<div class="wz-lrow__end"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" disabled={busy} onclick={() => taskAct(tk.id, 'dismiss')}>{t('Dismiss')}</button><button class="wz-btn wz-btn--primary wz-btn--sm" type="button" onclick={() => { task = tk; taskOpen = true; }}>{t('Suspended')}</button></div></div></li>
					{/each}
				</ul>
			</section>
		{/if}
		<div class="g gmain">
			<section class="wz-card">
				<Tabs fit={630} bind:value={status} onchange={reload} items={d.filters.map(([k, n]) => ({ key: k, label: t(LABELS[k] ?? k), count: n }))} />
				<input class="wz-input" type="search" bind:value={q} oninput={() => { clearTimeout(timer); timer = setTimeout(reload, 300); }} placeholder={t('Code, customer, rack, IP, VLAN…')} aria-label={t('Search')} />
				{#if d.shown.length}
					<ul class="wz-list">
						{#each d.shown as s (s.id)}
							<li><a class="wz-lrow" href="/app/backend/services/{s.id}"><div style="min-width: 0"><p class="wz-lrow__title">{s.service_name}</p>
								<p class="wz-lrow__meta"><span class="code">{s.service_code}</span>{#if s.service_line}{' · '}{LINE[s.service_line]}{/if} · {s.customer_code} · {s.customer_name} · {t(CYC[s.billing_cycle] ?? s.billing_cycle)}{#if s.rack}{' · '}{t('rack')} {s.rack}{#if s.u_position} U{s.u_position}{/if}{/if}{#if s.ip_addresses}{' · '}{s.ip_addresses}{/if}{#if s.vlan}{' · '}VLAN {s.vlan}{/if}</p></div>
								<div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(s.unit_price)}</span></span><Badge tone={tone(s.status)} text={t(LABELS[s.status] ?? s.status)} /></div></a></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="server-2" title={t(empty ? 'No services match this filter' : 'No services yet')} text={t(empty ? 'Try another tab or search.' : 'Add a service for a verified customer.')} />
				{/if}
			</section>
			<section class="wz-card">
				<CardHead title={t('Add Service')} sub={t("Leave the price empty to use the customer's special price or the catalogue price.")} />
				<form class="stack" onsubmit={add}>
					<label class="wz-field"><span class="wz-label">{t('Customer (Verified)')}</span><select class="wz-input" bind:value={f.customer_id} required><option value="">{t('Choose a customer…')}</option>{#each d.customers as c (c.id)}<option value={c.id}>{c.customer_code} · {c.name}</option>{/each}</select></label>
					<label class="wz-field"><span class="wz-label">{t('Product')}</span><select class="wz-input" bind:value={f.product_id}><option value="">{t('— Custom service —')}</option>{#each d.products as p (p.id)}<option value={p.id}>{p.code} · {p.name} ({idr(p.unit_price)}{t('/mo)')}</option>{/each}</select></label>
					<div class="f2">
						<label class="wz-field"><span class="wz-label">{t('Cycle')}</span><select class="wz-input" bind:value={f.billing_cycle}><option value="MONTHLY">{t('Monthly')}</option><option value="QUARTERLY">{t('Quarterly')}</option><option value="ANNUALLY">{t('Annually')}</option></select></label>
						<label class="wz-field"><span class="wz-label">{t('Price / Month')}</span><MoneyInput bind:value={f.unit_price} placeholder={t('Empty = catalogue price')} /></label>
					</div>
					{#if more}
						<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" bind:value={f.service_line}><option value="">{t('Follows the product')}</option><option value="CLOUD">Wise Cloud</option><option value="NETWORK">Wise Network</option><option value="MANAGED">Wise Managed</option></select></label>
						<label class="wz-field"><span class="wz-label">{t('Service Name')}</span><input class="wz-input" bind:value={f.service_name} maxlength="160" placeholder={t('Defaults to the product name')} /></label>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Setup Fee')}</span><MoneyInput placeholder="500.000" bind:value={f.setup_fee} /></label>
							<label class="wz-field"><span class="wz-label">VLAN</span><input placeholder="100" class="wz-input" bind:value={f.vlan} maxlength="60" /></label>
							<label class="wz-field"><span class="wz-label">{t('Rack')}</span><input class="wz-input" bind:value={f.rack} maxlength="60" placeholder="DC1-R05" /></label>
							<label class="wz-field"><span class="wz-label">{t('U Position')}</span><input class="wz-input" bind:value={f.u_position} maxlength="60" placeholder="12-13" /></label>
						</div>
						<label class="wz-field"><span class="wz-label">{t('IP Addresses')}</span><input class="wz-input" bind:value={f.ip_addresses} maxlength="500" placeholder="103.x.x.10/29" /></label>
						<label class="wz-field"><span class="wz-label">{t('Notes (Internal)')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="2" maxlength="2000" bind:value={f.notes}></textarea></label>
						<label class="check"><input type="checkbox" bind:checked={activate} /> {t('Activate now')}</label>
					{/if}
					<div class="row" style="justify-content: space-between; flex-wrap: wrap; gap: 8px">
						<button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" aria-expanded={more} onclick={() => (more = !more)}><Icon name={more ? 'chevron-up' : 'chevron-down'} class="wz-icon" />{t(more ? 'Hide Details' : 'More Details (Optional)')}</button>
						<button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="plus" class="wz-icon" />{t('Service')}</button>
					</div>

				</form>
			</section>
		</div>
	{/if}
</div>

<WzDialog bind:open={taskOpen} danger title={t('Mark all active services of this customer as suspended?')} desc={task?.customer_name ?? ''} yes={t('Suspended')} busy={busy} onconfirm={() => task && taskAct(task.id, 'done')} />
