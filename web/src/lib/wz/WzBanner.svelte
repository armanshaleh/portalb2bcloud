<script lang="ts">
	/** Banner kanvas: ikon + judul tebal + teks. */
	import type { Snippet } from 'svelte';
	import Icon from '$lib/components/Icon.svelte';
	let { tone = 'info', title = '', icon = '', children }: { tone?: string; title?: string; icon?: string; children?: Snippet } = $props();
	const ic = $derived(icon || (tone === 'success' ? 'circle-check' : tone === 'info' ? 'info-circle' : 'alert-triangle'));
</script>

<div class="wz-banner wz-banner--{tone}" role={tone === 'danger' ? 'alert' : 'status'}>
	<Icon name={ic} class="wz-icon" />
	<div>{#if title}<b>{title}</b>{/if}{#if children}<span class="wz-banner__text">{@render children()}</span>{/if}</div>
</div>
