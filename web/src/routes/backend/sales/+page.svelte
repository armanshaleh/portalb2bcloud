<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Prospek & SPH (board kanvas sales)
	 * [Tindak Lanjut jatuh tempo] → g.gmain: kiri Prospek (tab Aktif/Diundang/Terdaftar/Batal/Semua + cari, daftar + lencana);
	 *   kanan stack: Prospek Baru (form) + SPH Berjalan. Tablet/HP satu kolom (tab jadi select di bawah 470px).
	 */
	import { nameOf, tabFrom } from '$lib/tabs';
	import '$lib/pages/sales.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { docStatus, prospectStatus, follow } from '$lib/staff';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type P = { id: string; name: string; customer_type: string; email: string; phone: string; quotes: number; accepted: boolean; created_at: string; status: string ; coverage: string | null };
	type Q = { id: string; doc_number: string | null; customer_name: string; total: number; status: string };
	type F = { id: string; customer_id: string; customer_name: string; due_date: string; note: string | null };
	type Data = { prospects: P[]; counts: { open: number; invited: number; converted: number; lost: number; all: number }; open_quotes: Q[]; followups: F[]; can_assign: boolean; managers: { id: string; name: string }[] };
	// Nama tab di alamat mengikuti labelnya.
	const NAMES_URL = { OPEN: 'active', CONVERTED: 'onboarded', LOST: 'cancelled' };
	let tab = $state(tabFrom(page.url, ['ALL', 'OPEN', 'INVITED', 'CONVERTED', 'LOST'], 'OPEN', NAMES_URL));
	let q = $state(page.url.searchParams.get('q') ?? '');
	const pd = new PageData<Data>(() => `/backend/sales?tab=${tab}&q=${encodeURIComponent(q)}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	function reload() {
		goto(`?tab=${nameOf(tab, NAMES_URL)}${q ? `&q=${encodeURIComponent(q)}` : ''}`, { replaceState: true, keepFocus: true, noScroll: true });
		pd.load(true);
	}
	let timer: ReturnType<typeof setTimeout>;
	const search = () => { clearTimeout(timer); timer = setTimeout(reload, 300); };

	let f = $state({ customer_type: 'ENT', name: '', email: '', phone: '', pic_name: '', notes: '', account_manager: '' });
	let busy = $state(false);
	async function add(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/backend/sales/prospects', f);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { f = { customer_type: 'ENT', name: '', email: '', phone: '', pic_name: '', notes: '', account_manager: '' }; if (res.redirect && res.redirect !== '/backend/sales') follow(res.redirect); else pd.load(true); }
	}
	async function done(id: string) {
		const res = await postForm(`/backend/sales/followups/${id}/done`, {});
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
</script>

<div class="pg-sales" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 420px"></section><section class="wz-card wz-skel" style="height: 420px"></section></div>
	{:else if d}
		{#if d.followups.length}
			<section class="wz-card">
				<CardHead title={t('Follow-Ups')} sub="{d.followups.length} {t('due')}" />
				<ul class="wz-list">
					{#each d.followups as x (x.id)}
						<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title"><a href="/app/backend/customers/{x.customer_id}">{x.customer_name}</a></p><p class="wz-lrow__meta">{t('Ask about a new project')} · {date(x.due_date)}{#if x.note}{' · '}{x.note}{/if}</p></div><div class="wz-lrow__end"><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => done(x.id)}>{t('Done')}</button></div></div></li>
					{/each}
				</ul>
			</section>
		{/if}
		<div class="g gmain">
			<section class="wz-card">
				<Tabs fit={470} bind:value={tab} onchange={reload} items={[{ key: 'ALL', label: t('All'), count: d.counts.all }, { key: 'OPEN', label: t('Active'), count: d.counts.open }, { key: 'INVITED', label: t('Invited'), count: d.counts.invited }, { key: 'CONVERTED', label: t('Onboarded'), count: d.counts.converted }, { key: 'LOST', label: t('Cancelled'), count: d.counts.lost }]} />
				<input class="wz-input" type="search" bind:value={q} oninput={search} placeholder={t('Search name, email or phone')} aria-label={t('Search')} />
				{#if d.prospects.length}
					<ul class="wz-list">
						{#each d.prospects as p (p.id)}
							{@const s = prospectStatus(p.status)}
							<li><a class="wz-lrow" href="/backend/sales/prospects/{p.id}" data-sveltekit-reload><div style="min-width: 0"><p class="wz-lrow__title">{p.name}</p><p class="wz-lrow__meta">{t(p.customer_type === 'ENT' ? 'enterprise' : 'personal')} · {p.email} · {p.phone}{#if p.quotes}{' · '}{p.quotes} {t('quotation(s)')}{/if}{#if p.accepted}{' · '}{t('accepted')}{/if} · {t('added')} {date(p.created_at)}</p></div><div class="wz-lrow__end">{#if p.status === 'OPEN' && p.coverage === 'NOT_COVERED'}<Badge tone="danger" text={t('Not Covered')} />{:else}<Badge tone={s[0]} text={t(s[1])} />{/if}</div></a></li>
						{/each}
					</ul>
				{:else}
					<WzEmpty icon="target" title={t('No prospects here')} text={t('Add a prospect to start a quotation.')} />
				{/if}
			</section>
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('New Prospect')} sub={t('Only what is needed for a quotation. The full data comes later through the invitation.')} />
					<form class="stack" onsubmit={add}>
						<label class="wz-field"><span class="wz-label">{t('Type')}</span><select class="wz-input" bind:value={f.customer_type}><option value="ENT">{t('Enterprise (company)')}</option><option value="IND">{t('Personal')}</option></select></label>
						<label class="wz-field"><span class="wz-label">{t('Company / Full Name')}</span><input class="wz-input" bind:value={f.name} minlength="2" maxlength="200" required placeholder="PT Contoh Jaya" /></label>
						<div class="f2">
							<label class="wz-field"><span class="wz-label">{t('Email')}</span><input class="wz-input" type="email" bind:value={f.email} maxlength="255" required placeholder="nama@perusahaan.co.id" /></label>
							<label class="wz-field"><span class="wz-label">{t('PIC Name')}</span><input class="wz-input" bind:value={f.pic_name} maxlength="120" required={f.customer_type === 'ENT'} placeholder="John Doe" /></label>
							<label class="wz-field"><span class="wz-label">{t('Phone')}</span><input class="wz-input" type="tel" bind:value={f.phone} maxlength="32" required placeholder="+62 812-0000-0000" /></label>
						</div>
						{#if d.can_assign}<label class="wz-field"><span class="wz-label">{t('Account Manager')}</span><select class="wz-input" bind:value={f.account_manager}><option value="">{t('Myself')}</option>{#each d.managers as m (m.id)}<option value={m.id}>{m.name}</option>{/each}</select></label>{/if}
						<label class="wz-field"><span class="wz-label">{t('Notes (Optional)')}</span><textarea placeholder={t('Example: short note for the team')} class="wz-input" rows="2" maxlength="2000" bind:value={f.notes}></textarea></label>
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="plus" class="wz-icon" />{t('Prospect')}</button></div>
					</form>
				</section>
				<section class="wz-card">
					<CardHead title={t('Open Quotations')} />
					{#if d.open_quotes.length}
						<ul class="wz-list">
							{#each d.open_quotes as x (x.id)}
								{@const s = docStatus(x.status)}
								<li><a class="wz-lrow" href="/app/backend/billing/{x.id}"><div style="min-width: 0"><p class="wz-lrow__title code">{x.doc_number ?? t('Draft')}</p><p class="wz-lrow__meta">{t('Price Quotation')} · {x.customer_name}</p></div><div class="wz-lrow__end"><span class="wz-amount"><span class="rp">{idr(x.total)}</span></span><Badge tone={s[0]} text={t(s[1])} /></div></a></li>
							{/each}
						</ul>
					{:else}
						<p class="muted">{t('Nothing waiting.')}</p>
					{/if}
				</section>
			</div>
		</div>
	{/if}
</div>
