<script lang="ts">
	/*
	 * KONTRAK LAYOUT — S&K Penawaran untuk C Level (board kanvas settings-sk tanpa tab Pengaturan)
	 * Satu kartu berisi komponen QuoteTerms (daftar template | editor); tablet/HP daftar jadi dua select.
	 */
	import '$lib/pages/settings-sk.css';
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';
	import QuoteTerms, { type Tpl } from '$lib/wz/QuoteTerms.svelte';
	const pd = new PageData<{ quote_terms: Tpl[] }>(() => '/backend/quote-terms');
	onMount(() => pd.load());
	$effect(() => setHead(t('Quotation Terms'), t('Terms & conditions printed on quotations')));
</script>

<svelte:head><title>{t('Quotation Terms')} · Wise Zone</title></svelte:head>

<div class="pg-settings-sk" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !pd.data}
		<section class="wz-card wz-skel" style="height: 520px"></section>
	{:else if pd.data}
		<section class="wz-card"><QuoteTerms templates={pd.data.quote_terms} back="/backend/quote-terms" onchanged={() => pd.load(true)} /></section>
	{/if}
</div>
