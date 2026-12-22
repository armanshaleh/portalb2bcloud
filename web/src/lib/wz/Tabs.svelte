<script lang="ts">
	/**
	 * Tab saring kanvas. `fit` (lebar px, mis. 450): di bawah lebar itu tab berubah jadi dropdown (container query
	 * `.wz-tabsx.tw-N`, CLAUDE.md: HP selalu dropdown). Tanpa `fit`: tab biasa.
	 */
	import { t } from '$lib/i18n.svelte';
	type Item = { key: string; label: string; count?: number | null };
	let { items, value = $bindable(), fit = 0, onchange }: { items: Item[]; value: string; fit?: number; onchange?: (k: string) => void } = $props();
	function pick(k: string) {
		value = k;
		onchange?.(k);
	}
</script>

{#snippet track()}
	<div class="wz-tabs">
		<div class="wz-tabs__track" role="tablist">
			{#each items as it (it.key)}
				<button class="wz-tab" role="tab" type="button" aria-selected={value === it.key} onclick={() => pick(it.key)}>
					{it.label}{#if it.count != null}&nbsp;<span class="wz-tab__count">{it.count}</span>{/if}
				</button>
			{/each}
		</div>
	</div>
{/snippet}

{#if fit}
	<div class="wz-tabsx tw-{fit}">
		{@render track()}
		<select class="wz-input tsel" aria-label={t('Filter')} value={value} onchange={(e) => pick((e.currentTarget as HTMLSelectElement).value)}>
			{#each items as it (it.key)}<option value={it.key}>{it.label}{it.count != null ? ` (${it.count})` : ''}</option>{/each}
		</select>
	</div>
{:else}
	{@render track()}
{/if}
