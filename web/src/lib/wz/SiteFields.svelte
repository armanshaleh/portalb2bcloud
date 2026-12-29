<script lang="ts">
	// Isian lokasi, target aktif, dan lampiran; dipakai Pesanan Baru dan Permintaan Layanan.
	// `need` berasal dari kategori: FIBER, BACKHAUL, BANDWIDTH, TRANSIT, OPTIONAL, atau NONE.
	import MapPicker from '$lib/wz/MapPicker.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/i18n.svelte';

	let { need = 'NONE', points = [] }: { need?: string; points?: string[] } = $props();
	const atPoint = $derived(need === 'BANDWIDTH' || need === 'TRANSIT');
	let coords = $state('');
	let fileName = $state('');
	let picker = $state<MapPicker>();
</script>

{#if atPoint || need === 'BACKHAUL'}
	<label class="wz-field"><span class="wz-label">{t('Point A (interconnection point)')}</span>
		<select class="wz-input" name="interconnect" required>{#each points as p (p)}<option value={p}>{p}</option>{/each}</select>
		{#if !points.length}<p class="wz-hint">{t('No interconnection point is set up yet. Please contact sales.')}</p>{/if}
	</label>
{/if}
{#if atPoint}
	<label class="wz-field"><span class="wz-label">{t('Point B (your device)')}</span><input class="wz-input" name="point_b" required maxlength="160" placeholder="APJII E7" /></label>
{:else if need === 'FIBER' || need === 'BACKHAUL'}
	<label class="wz-field"><span class="wz-label">{t('Point B (customer location)')}</span><input class="wz-input" name="location" maxlength="300" required placeholder={t('Jl. Contoh No. 1, South Jakarta')} /></label>
	<div class="wz-field">
		<span class="wz-label">{t('Location coordinates')}</span>
		<MapPicker bind:this={picker} bind:value={coords} />
		<input class="wz-input" name="coords" style="margin-top: 8px" maxlength="60" required aria-label={t('Location coordinates')} placeholder="-6.208815, 106.829437" bind:value={coords} onchange={() => picker?.moveTo(coords)} />
		<p class="cap" style="margin: 6px 0 0">{t('Click the map, drag the pin, or paste coordinates from Google Maps.')}</p>
	</div>
{:else if need === 'OPTIONAL'}
	<label class="wz-field"><span class="wz-label">{t('Location (Optional)')}</span><input class="wz-input" name="location" maxlength="300" placeholder={t('Address or building (optional)')} /></label>
{/if}
<label class="wz-field"><span class="wz-label">{t('Target Active')}</span><input data-empty class="wz-input" name="target" type="date" /></label>
<div class="wz-field"><span class="wz-label">{t('Attachment (Optional)')}</span>
	<label class="row" style="border: 1px dashed var(--line-strong); border-radius: 12px; padding: 10px 12px; background: var(--surface-2); flex-wrap: nowrap; cursor: pointer">
		<span class="wz-btn wz-btn--outline wz-btn--sm"><Icon name="upload" class="wz-icon" />{t('Choose File')}</span>
		<span class="cap" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0">{fileName || t('No file yet')}</span>
		<input type="file" name="attachment" accept=".pdf,.jpg,.jpeg,.png" hidden onchange={(e) => (fileName = (e.currentTarget as HTMLInputElement).files?.[0]?.name ?? '')} />
	</label>
	<p class="wz-hint">{t('PDF/JPG max 10 MB · floor plans, specifications, etc.')}</p>
</div>
