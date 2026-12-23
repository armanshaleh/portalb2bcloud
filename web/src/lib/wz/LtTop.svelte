<script lang="ts">
	/** Baris atas daftar kanvas (`lt-top`): tab di kiri (HP/tablet sempit jadi select `lt-sel`) + tombol di kanan. */
	import type { Snippet } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	type Item = { key: string; label: string; count?: number | null };
	let { items, value = $bindable(), wide = true, onchange, children }: { items: Item[]; value: string; wide?: boolean; onchange?: (k: string) => void; children?: Snippet } = $props();
	function pick(k: string) { value = k; onchange?.(k); }
</script>

<div class="lt-top" class:lt-wide={wide}>
	<div class="wz-tabs"><div class="wz-tabs__track" role="tablist">
		{#each items as it (it.key)}<button class="wz-tab" role="tab" type="button" aria-selected={value === it.key} onclick={() => pick(it.key)}>{it.label}{#if it.count != null}&nbsp;<span class="wz-tab__count">{it.count}</span>{/if}</button>{/each}
	</div></div>
	<select class="wz-input lt-sel" aria-label={t('Filter')} value={value} onchange={(e) => pick((e.currentTarget as HTMLSelectElement).value)}>
		{#each items as it (it.key)}<option value={it.key}>{it.label}{#if it.count != null}{' ('}{it.count}){/if}</option>{/each}
	</select>
	{#if children}{@render children()}{/if}
</div>
