<script lang="ts">
	/**
	 * Peta pilih titik koordinat (kanvas c-doc): Leaflet lokal (/static/vendor/leaflet) + ubin OpenStreetMap, pin bisa digeser,
	 * klik peta memasang pin, tombol "Lokasi Saya" (kanan bawah) memakai lokasi perangkat. `value` = "lat, lng" (6 desimal).
	 */
	import { onMount } from 'svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/i18n.svelte';
	let { value = $bindable(), readonly = false, height = 180 }: { value?: string | null; readonly?: boolean; height?: number } = $props();
	let el: HTMLDivElement | undefined = $state();
	let hint = $state('');
	// eslint-disable-next-line @typescript-eslint/no-explicit-any
	let L: any, map: any, marker: any;
	const parse = (v: string | null | undefined) => {
		const m = String(v || '').split(/[,;]/).map((x) => parseFloat(x.trim()));
		return m.length === 2 && m.every(isFinite) && Math.abs(m[0]) <= 90 && Math.abs(m[1]) <= 180 ? (m as [number, number]) : null;
	};
	function load(): Promise<void> {
		// eslint-disable-next-line @typescript-eslint/no-explicit-any
		if ((window as any).L) return Promise.resolve();
		if (!document.querySelector('link[data-leaflet]')) {
			const css = document.createElement('link');
			css.rel = 'stylesheet'; css.href = '/static/vendor/leaflet/leaflet.css'; css.dataset.leaflet = '1';
			document.head.appendChild(css);
		}
		return new Promise((ok, fail) => {
			const s = document.createElement('script');
			s.src = '/static/vendor/leaflet/leaflet.js'; s.onload = () => ok(); s.onerror = fail;
			document.head.appendChild(s);
		});
	}
	function set(ll: [number, number], pan: boolean) {
		if (!marker) {
			marker = L.marker(ll, { draggable: !readonly }).addTo(map);
			marker.on('dragend', () => { const p = marker.getLatLng(); set([p.lat, p.lng], false); });
		} else marker.setLatLng(ll);
		value = `${ll[0].toFixed(6)}, ${ll[1].toFixed(6)}`;
		if (pan) map.setView(ll, Math.max(map.getZoom(), 16));
	}
	onMount(() => {
		load().then(() => {
			// eslint-disable-next-line @typescript-eslint/no-explicit-any
			L = (window as any).L;
			L.Icon.Default.imagePath = '/static/vendor/leaflet/images/';
			const start = parse(value);
			map = L.map(el, { scrollWheelZoom: false }).setView(start || [-6.2, 106.82], start ? 16 : 10);
			L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', { maxZoom: 19, attribution: '© OpenStreetMap' }).addTo(map);
			if (start) set(start, false);
			if (!readonly) map.on('click', (e: { latlng: { lat: number; lng: number } }) => set([e.latlng.lat, e.latlng.lng], false));
		}).catch(() => (hint = t('The map could not be loaded. Type the coordinates instead.')));
		return () => map?.remove();
	});
	function locate() {
		if (!navigator.geolocation) return;
		navigator.geolocation.getCurrentPosition(
			(p) => set([p.coords.latitude, p.coords.longitude], true),
			() => (hint = t('Your location could not be read. Place the pin on the map instead.')),
			{ enableHighAccuracy: true, timeout: 10000 }
		);
	}
	export function moveTo(v: string) { const p = parse(v); if (p && map) set(p, true); }
</script>

<div role="application" aria-label={t('Map: click to place the pin')} style="position: relative; height: {height}px; border-radius: 12px; overflow: hidden; background: #e8eef3; border: 1px solid var(--line)">
	<div bind:this={el} style="position: absolute; inset: 0; z-index: 0"></div>
	{#if !readonly}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" style="position: absolute; right: 8px; bottom: 8px; background: var(--surface); z-index: 500" onclick={locate}><Icon name="map-pin" class="wz-icon" />{t('My Location')}</button>{/if}
</div>
{#if hint}<p class="cap" style="margin: 6px 0 0; color: var(--danger)">{hint}</p>{/if}
