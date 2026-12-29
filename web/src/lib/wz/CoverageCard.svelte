<script lang="ts">
	/** Cek coverage Wise Network: daftar hasil + formulir isian (sales). Dipakai di Detail Prospek dan Detail Pelanggan. */
	import { t } from '$lib/i18n.svelte';
	import { idr, date } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import MapPicker from '$lib/wz/MapPicker.svelte';

	export type Check = { id: string; address: string; coords: string; service: string; capacity: string; result: string; extra_fee: number; pop: string; point_b?: string; media: string; lead_days: number | null; note: string; created_at: string; checked_by: string | null };
	let { checks = [], prospectId = '', customerId = '', canAdd = false, suggest = null, points = [], onsaved }: { checks?: Check[]; prospectId?: string; customerId?: string; canAdd?: boolean; suggest?: [string, string, string, string, string] | null; points?: string[]; onsaved?: () => void } = $props();

	const SERVICE: Record<string, string> = { GENERAL: 'Fibre optic internet', BACKHAUL: 'Fibre optic backhaul', BANDWIDTH: 'Internet bandwidth', TRANSIT: 'Global transit & content', PARTNERSHIP: 'Internet Partnership' };
	const RESULT: Record<string, [string, string]> = { COVERED: ['success', 'Covered'], COVERED_EXTRA: ['warning', 'Covered with extra fee'], NOT_COVERED: ['danger', 'Not Covered'] };
	const blank = () => ({ address: '', coords: '', service: 'GENERAL', capacity: '', result: 'COVERED', extra_fee: '', pop: '', point_b: '', interconnect: '', media: '', lead_days: '', note: '' });
	let open = $state(false);
	let busy = $state(false);
	let f = $state(blank());
	const atPoint = $derived(f.service === 'BANDWIDTH' || f.service === 'TRANSIT');
	// Alamat dan titik dari permintaan layanan pelanggan, supaya sales tidak mengisi ulang.
	function start() {
		if (suggest) f = { ...f, address: f.address || suggest[0], coords: f.coords || suggest[1], point_b: f.point_b || suggest[2], service: { BACKHAUL: 'BACKHAUL', BANDWIDTH: 'BANDWIDTH', TRANSIT: 'TRANSIT' }[suggest[4]] ?? f.service, interconnect: suggest[3] || (suggest[0].startsWith('Titik interkoneksi ') ? suggest[0].slice(19) : '') };
		open = true;
	}
	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/backend/sales/coverage', { ...f, prospect_id: prospectId || undefined, customer_id: customerId || undefined });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { open = false; f = blank(); onsaved?.(); }
	}
</script>

<section class="wz-card">
	<CardHead title={t('Coverage Check')} sub={t('Required before a Wise Network quotation')}>{#if canAdd && !open}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={start}><Icon name="plus" class="wz-icon" />{t('Check')}</button>{/if}</CardHead>
	{#if open}
		<form class="stack" onsubmit={save}>
			<div class="f2">
				<label class="wz-field"><span class="wz-label">{t('Service type')}</span><select class="wz-input" bind:value={f.service}>{#each Object.entries(SERVICE) as [v, l] (v)}<option value={v}>{t(l)}</option>{/each}</select></label>
				<label class="wz-field"><span class="wz-label">{t('Capacity')}</span><input class="wz-input" maxlength="80" bind:value={f.capacity} placeholder="100 Mbps" /></label>
			</div>
			{#if atPoint}
				<label class="wz-field"><span class="wz-label">{t('Point A (interconnection point)')}</span><select class="wz-input" required bind:value={f.interconnect}><option value="" disabled>{t('Choose…')}</option>{#each points as p (p)}<option value={p}>{p}</option>{/each}</select>{#if !points.length}<span class="wz-hint">{t('No interconnection point is set up yet. Add it in Settings.')}</span>{/if}</label>
				<label class="wz-field"><span class="wz-label">{t('Point B (customer device)')}</span><input class="wz-input" maxlength="160" required={f.result !== 'NOT_COVERED'} bind:value={f.point_b} placeholder="APJII E7" /></label>
			{:else}
				{#if f.service === 'BACKHAUL'}
					<label class="wz-field"><span class="wz-label">{t('Point A (interconnection point)')}</span><select class="wz-input" required bind:value={f.interconnect}><option value="" disabled>{t('Choose…')}</option>{#each points as p (p)}<option value={p}>{p}</option>{/each}</select>{#if !points.length}<span class="wz-hint">{t('No interconnection point is set up yet. Add it in Settings.')}</span>{/if}</label>
				{/if}
				<label class="wz-field"><span class="wz-label">{t(f.service === 'BACKHAUL' ? 'Point B (customer location)' : 'Installation Address')}</span><textarea class="wz-input" rows="2" maxlength="400" required bind:value={f.address} placeholder={t('Jl. Contoh No. 1, South Jakarta')}></textarea></label>
				<div class="wz-field">
					<span class="wz-label">{t('Coordinates')} ({t('Optional')})</span>
					<MapPicker bind:value={f.coords} />
					<p class="cap" style="margin: 6px 0 0">{t('Click the map or drag the pin to the installation point.')} <span class="code">{f.coords || '—'}</span></p>
				</div>
			{/if}
			<label class="wz-field"><span class="wz-label">{t('Result')}</span><select class="wz-input" bind:value={f.result}>{#each Object.entries(RESULT) as [v, r] (v)}<option value={v}>{t(r[1])}</option>{/each}</select></label>
			{#if f.result === 'COVERED_EXTRA'}
				<label class="wz-field"><span class="wz-label">{t('Additional Fee (Rp)')}</span><input class="wz-input" inputmode="numeric" required bind:value={f.extra_fee} placeholder="1500000" /><p class="wz-hint">{t('Added to the installation fee on the quotation.')}</p></label>
			{/if}
			{#if f.result !== 'NOT_COVERED'}
				<div class="g g3">
					{#if !atPoint && f.service !== 'BACKHAUL'}<label class="wz-field"><span class="wz-label">{t('POP / Line')}</span><input class="wz-input" maxlength="120" bind:value={f.pop} placeholder="POP Cibubur" /></label>{/if}
					<label class="wz-field"><span class="wz-label">{t('Media')}</span><input class="wz-input" maxlength="80" bind:value={f.media} placeholder={t('Fibre optic')} /></label>
					<label class="wz-field"><span class="wz-label">{t('Install Time (Days)')}</span><input class="wz-input" type="number" min="1" max="365" bind:value={f.lead_days} placeholder="14" /></label>
				</div>
			{/if}
			<label class="wz-field"><span class="wz-label">{t(f.result === 'NOT_COVERED' ? 'Reason' : 'Notes (Optional)')}</span><textarea class="wz-input" rows="2" maxlength="1000" required={f.result === 'NOT_COVERED'} bind:value={f.note} placeholder={t('Example: short note for the team')}></textarea></label>
			<div class="row-end"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (open = false)}>{t('Cancel')}</button><button class="wz-btn wz-btn--primary wz-btn--sm" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
		</form>
	{/if}
	{#if checks.length}
		<ul class="wz-list">
			{#each checks as c (c.id)}
				<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{c.address}</p><p class="wz-lrow__meta">{[t(SERVICE[c.service] ?? c.service), c.capacity, c.pop, c.point_b, c.media, c.lead_days ? `${c.lead_days} ${t('days')}` : '', c.extra_fee ? `+ ${idr(c.extra_fee)}` : '', c.note, c.checked_by, date(c.created_at)].filter(Boolean).join(' · ')}</p></div><div class="wz-lrow__end"><Badge tone={RESULT[c.result]?.[0] as never} text={t(RESULT[c.result]?.[1] ?? c.result)} /></div></div></li>
			{/each}
		</ul>
	{:else if !open}
		<WzEmpty icon="target" title={t('Not checked yet.')} />
	{/if}
</section>
