<script lang="ts">
	/*
	 * KONTRAK LAYOUT — baris orang (Staff / Customers)
	 * Mobile: kolom kiri = bubble · email · last sign-in; kolom kanan = nama (maks. 2 baris, baris ke-2 sejajar email);
	 *   tombol aksi di baris sendiri, rata kanan, tinggi 44px.
	 * Tablet + Desktop: baris 1 = bubble | nama di ujung kanan; baris 2–3 = email + last sign-in | aksi di kanan bawah.
	 * Overlap dicegah dengan grid 2 kolom (minmax(0,1fr) | auto), min-w-0 + truncate pada teks, flex-wrap pada bubble & aksi.
	 */
	import type { Snippet } from 'svelte';

	let {
		tags,
		name,
		email,
		sub,
		actions,
		muted = false
	}: { tags: Snippet; name: string; email: string; sub: Snippet; actions?: Snippet; muted?: boolean } = $props();
</script>

<li
	class="grid grid-cols-[minmax(0,1fr)_minmax(0,auto)] gap-x-4 rounded-2xl border border-line bg-surface-2 px-4 py-3 text-[13.5px] leading-6 transition-colors hover:border-line-strong
		{muted ? 'opacity-70' : ''}"
>
	<div class="col-start-1 row-start-1 flex min-h-6 min-w-0 flex-wrap items-center gap-1.5">{@render tags()}</div>

	<p
		class="col-start-2 row-start-1 min-w-0 max-w-[46vw] text-right font-semibold break-words text-ink
			max-md:row-span-2 max-md:line-clamp-2 md:max-w-xs md:truncate lg:max-w-sm"
		title={name}
	>
		{name}
	</p>

	<p class="col-start-1 row-start-2 min-w-0 truncate text-ink-2" title={email}>{email}</p>
	<p class="col-start-1 row-start-3 min-w-0 truncate text-[11.5px] leading-5 text-ink-3">{@render sub()}</p>

	{#if actions}
		<div
			class="col-span-2 row-start-4 mt-2 flex flex-wrap items-center justify-end gap-x-5 gap-y-1
				md:col-span-1 md:col-start-2 md:row-span-2 md:row-start-2 md:mt-0 md:self-end"
		>
			{@render actions()}
		</div>
	{/if}
</li>
