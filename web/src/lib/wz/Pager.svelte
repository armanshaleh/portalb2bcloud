<script lang="ts">
	/** Pager kanvas: "1–25 dari 41" kiri, navigasi kanan; `per` = pilihan baris per halaman (lt-per) bila `perOnly`. */
	import { t } from '$lib/i18n.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import type { PagerData as P } from '$lib/pager';
	let { p, onpage, onper, perOnly = false }: { p: P; onpage?: (n: number) => void; onper?: (n: number) => void; perOnly?: boolean } = $props();
</script>

{#if perOnly}
	<label class="lt-per">{t('Per Page')}<select class="wz-input" aria-label={t('Rows per page')} value={p.per} onchange={(e) => onper?.(Number((e.currentTarget as HTMLSelectElement).value))}>{#each p.per_choices as n (n)}<option value={n}>{n}</option>{/each}</select></label>
{:else}
	<div class="wz-pager"><span>{p.first}–{p.last} {t('of')} {p.total}</span>
		<div class="wz-pager__nav">
			<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" aria-label={t('Previous page')} disabled={p.page <= 1} onclick={() => onpage?.(p.page - 1)}><Icon name="chevron-left" class="wz-icon" /></button>
			<span>{t('Pg')} {p.page} {t('of')} {p.pages}</span>
			<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" aria-label={t('Next page')} disabled={p.page >= p.pages} onclick={() => onpage?.(p.page + 1)}><Icon name="chevron-right" class="wz-icon" /></button>
		</div></div>
{/if}
