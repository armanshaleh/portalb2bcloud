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

	export type Check = { id: string; address: string; coords: string; service: string; capacity: string; result: string; extra_fee: number; pop: string; media: string; lead_days: number | null; note: string; created_at: string; checked_by: string | null };
	let { checks = [], prospectId = '', customerId = '', canAdd = false, onsaved }: { checks?: Check[]; prospectId?: string; customerId?: string; canAdd?: boolean; onsaved?: () => void } = $props();

	const SERVICE: Record<string, string> = { GENERAL: 'General', TRANSIT: 'Transit', PARTNERSHIP: 'Internet Partnership' };
	const RESULT: Record<string, [string, string]> = { COVERED: ['success', 'Covered'], COVERED_EXTRA: ['warning', 'Covered with extra fee'], NOT_COVERED: ['danger', 'Not Covered'] };
	const blank = () => ({ address: '', coords: '', service: 'GENERAL', capacity: '', result: 'COVERED', extra_fee: '', pop: '', media: '', lead_days: '', note: '' });
	let open = $state(false);
	let busy = $state(false);
	let f = $state(blank());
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
	<CardHead title={t('Coverage Check')} sub={t('Required before a Wise Network quotation')}>{#if canAdd && !open}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => (open = true)}><Icon name="plus" class="wz-icon" />{t('Check')}</button>{/if}</CardHead>
	{#if open}
		<form class="stack" onsubmit={save}>
			<label class="wz-field"><span class="wz-label">{t('Installation Address')}</span><textarea class="wz-input" rows="2" maxlength="400" required bind:value={f.address} placeholder={t('Jl. Contoh No. 1, South Jakarta')}></textarea></label>
			<div class="wz-field">
				<span class="wz-label">{t('Coordinates')} ({t('Optional')})</span>
				<MapPicker bind:value={f.coords} />
				<p class="cap" style="margin: 6px 0 0">{t('Click the map or drag the pin to the installation point.')} <span class="code">{f.coords || '—'}</span></p>
			</div>
			<div class="f2">
				<label class="wz-field"><span class="wz-label">{t('Service')}</span><select class="wz-input" bind:value={f.service}>{#each Object.entries(SERVICE) as [v, l] (v)}<option value={v}>{l}</option>{/each}</select></label>
				<label class="wz-field"><span class="wz-label">{t('Capacity')}</span><input class="wz-input" maxlength="80" bind:value={f.capacity} placeholder="100 Mbps" /></label>
			</div>
			<label class="wz-field"><span class="wz-label">{t('Result')}</span><select class="wz-input" bind:value={f.result}>{#each Object.entries(RESULT) as [v, r] (v)}<option value={v}>{t(r[1])}</option>{/each}</select></label>
			{#if f.result === 'COVERED_EXTRA'}
				<label class="wz-field"><span class="wz-label">{t('Additional Fee (Rp)')}</span><input class="wz-input" inputmode="numeric" required bind:value={f.extra_fee} placeholder="1500000" /><p class="wz-hint">{t('Added to the installation fee on the quotation.')}</p></label>
			{/if}
			{#if f.result !== 'NOT_COVERED'}
				<div class="g g3">
					<label class="wz-field"><span class="wz-label">{t('POP / Line')}</span><input class="wz-input" maxlength="120" bind:value={f.pop} placeholder="POP Cibubur" /></label>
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
				<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{c.address}</p><p class="wz-lrow__meta">{[SERVICE[c.service], c.capacity, c.pop, c.media, c.lead_days ? `${c.lead_days} ${t('days')}` : '', c.extra_fee ? `+ ${idr(c.extra_fee)}` : '', c.note, c.checked_by, date(c.created_at)].filter(Boolean).join(' · ')}</p></div><div class="wz-lrow__end"><Badge tone={RESULT[c.result]?.[0] as never} text={t(RESULT[c.result]?.[1] ?? c.result)} /></div></div></li>
			{/each}
		</ul>
	{:else if !open}
		<WzEmpty icon="target" title={t('Not checked yet.')} />
	{/if}
</section>
