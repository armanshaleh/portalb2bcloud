<script lang="ts">
	/*
	 * KONTRAK LAYOUT — baris daftar (invoice, tiket, kontrak, pesanan)
	 * Mobile: judul + meta kiri (min-w-0, truncate/wrap); kanan bertumpuk (angka di atas badge) supaya tidak menabrak judul.
	 * Tablet/Desktop: kanan satu baris (angka · badge); hover jelas bila baris berupa link.
	 */
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	let { href = '', title, meta, end, mono = false }: { href?: string; title: string; meta?: Snippet; end?: Snippet; mono?: boolean } = $props();
</script>

<svelte:element
	this={href ? 'a' : 'div'}
	href={href || undefined}
	data-sveltekit-reload={href && !href.startsWith('/app') ? '' : undefined}
	class="group grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1 rounded-2xl border border-line bg-surface-2 px-4 py-3 transition-colors duration-150
		{href ? 'hover:border-line-strong hover:bg-hover focus-visible:border-primary' : ''}"
>
	<div class="min-w-0">
		<p class="truncate text-[13.5px] font-semibold leading-6 {mono ? 'font-mono text-[13px]' : ''}">{title}</p>
		{#if meta}<p class="text-[12px] leading-5 text-ink-3 break-words">{@render meta()}</p>{/if}
	</div>
	<div class="flex min-w-0 items-center gap-2">
		{#if end}<div class="flex flex-col items-end gap-1 md:flex-row md:items-center md:gap-3">{@render end()}</div>{/if}
		{#if href}<Icon name="chevron-right" class="size-4 shrink-0 text-ink-3 transition-transform duration-150 group-hover:translate-x-0.5 max-md:hidden" />{/if}
	</div>
</svelte:element>
