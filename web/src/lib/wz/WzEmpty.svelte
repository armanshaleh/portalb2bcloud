<script lang="ts">
	/** Tampilan kosong kanvas: ikon, judul, teks, satu aksi. */
	import type { Snippet } from 'svelte';
	import Icon from '$lib/components/Icon.svelte';
	let { icon = 'file-text', title, text = '', children }: { icon?: string; title: string; text?: string; children?: Snippet } = $props();
</script>

<div class="wz-empty">
	<span class="wz-empty__icon"><Icon name={icon} class="wz-icon" /></span>
	<p class="wz-empty__title">{title}</p>
	{#if text}<p class="wz-empty__text">{text}</p>{/if}
	{#if children}<div style="margin-top: 12px">{@render children()}</div>{/if}
</div>
