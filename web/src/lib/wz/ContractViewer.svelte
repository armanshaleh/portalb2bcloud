<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Penampil kontrak rahasia (staf & pelanggan)
	 * Header: kembali ke daftar · judul kontrak · "jenis · masa berlaku"; banner peringatan watermark; lalu bingkai dokumen
	 * (PDF iframe / gambar) setinggi 75dvh dengan watermark identitas di atasnya (pointer-events none, tanpa tombol unduh).
	 * Judul panjang membungkus di header; bingkai selebar kartu di semua ukuran.
	 */
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';
	type C = { id: string; title: string; contract_type: string; mime_type: string; start_date: string | null; end_date: string | null; customer_name: string; customer_code: string };
	let { id, area }: { id: string; area: 'user' | 'backend' } = $props();
	const pd = new PageData<{ contract: C; stamp: string }>(() => `/${area}/contracts/${id}`);
	onMount(() => pd.load());
	const c = $derived(pd.data?.contract);
	$effect(() => {
		if (!c) return;
		setHead(c.title, [c.contract_type, `${date(c.start_date)} – ${date(c.end_date)}`, area === 'backend' ? c.customer_name : ''].filter(Boolean).join(' · '), { back: `${base}/${area}/contracts`, mobileTitle: 'Contract' });
	});
</script>

<svelte:head><title>{c?.title ?? t('Contract')} · Wise Zone</title></svelte:head>

{#if pd.failed}
	<LoadError retry={() => pd.load()} />
{:else if pd.loading && !c}
	<section class="wz-card wz-skel" style="height: 520px"></section>
{:else if c && pd.data}
	<WzBanner tone="warning" icon="alert-triangle">{t('This document is watermarked with your identity. Please do not share it.')}</WzBanner>
	<div class="cv">
		{#if c.mime_type === 'application/pdf'}
			<iframe title={c.title} src="/files/contract/{c.id}#toolbar=0&navpanes=0"></iframe>
		{:else}
			<img src="/files/contract/{c.id}" alt={c.title} draggable="false" />
		{/if}
		<div class="cv__wm" aria-hidden="true">{#each Array(16) as _, i (i)}<p>{pd.data.stamp} &nbsp;&nbsp; {pd.data.stamp} &nbsp;&nbsp; {pd.data.stamp}</p>{/each}</div>
	</div>
{/if}

<style>
	.cv { position: relative; border-radius: 16px; overflow: hidden; border: 1px solid var(--line); background: #fff; user-select: none; -webkit-user-select: none; }
	.cv iframe, .cv img { display: block; width: 100%; height: 75dvh; border: 0; object-fit: contain; }
	.cv__wm { position: absolute; inset: -20%; pointer-events: none; display: flex; flex-direction: column; justify-content: space-around; transform: rotate(-24deg); opacity: 0.14; color: #b00; font-weight: 700; font-size: 13px; white-space: nowrap; overflow: hidden; }
	.cv__wm p { margin: 0; }
</style>
