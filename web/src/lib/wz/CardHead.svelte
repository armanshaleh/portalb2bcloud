<script lang="ts">
	/** Kepala kartu kanvas: judul + keterangan (kiri), aksi (kanan). */
	import type { Snippet } from 'svelte';
	let { title, sub = '', children }: { title: string; sub?: string; children?: Snippet } = $props();
</script>

<div class="wz-card__head">
	<div style="min-width: 0">
		<h2 class="wz-card__title">{title}</h2>
		{#if sub}<p class="wz-card__sub">{sub}</p>{/if}
	</div>
	{#if children}<div class="row">{@render children()}</div>{/if}
</div>
