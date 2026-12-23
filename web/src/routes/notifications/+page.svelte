<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Notifikasi (board kanvas c-notif / notif; dipakai pelanggan & staf)
	 * Satu kartu: `.nt-bar` (tab Semua / Belum Dibaca + jumlah; HP jadi select) + tombol ghost "Tandai Semua Dibaca"
	 *   (HP: "Tandai Dibaca") → daftar `.wz-notif` (titik belum dibaca, judul, isi dengan nominal `.rp`, waktu kanan).
	 * Klik membuka /notifications/{id} (server menandai dibaca lalu mengarahkan ke tautannya).
	 */
	import '$lib/pages/c-notif.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type N = { id: string; title_text: string; body_text: string | null; read_at: string | null; created_at: string };
	type Data = { all: N[]; unread_only: boolean; unread_total: number; total: number };
	let tab = $state(page.url.searchParams.get('tab') === 'unread' ? 'unread' : 'all');
	const pd = new PageData<Data>(() => (tab === 'unread' ? '/notifications?tab=unread' : '/notifications'));
	onMount(() => pd.load());
	function switchTab(k: string) {
		goto(k === 'unread' ? '?tab=unread' : '?', { replaceState: true, keepFocus: true, noScroll: true });
		pd.load();
	}
	const d = $derived(pd.data);
	$effect(() => {
		if (!d) return;
		const home = session.me?.home ?? '/';
		setHead(t('Notifications'), d.unread_total ? `${d.unread_total} ${t('unread')}` : t('Latest 200 updates'), { back: home, mobileTitle: '' });
	});
	let busy = $state(false);
	async function readAll() {
		busy = true;
		const res = await postForm('/notifications/read-all', {});
		busy = false;
		if (res.message) toast(res.message, res.ok ? 'success' : 'error');
		pd.load(true);
	}
	/** Splits a body into text and "Rp …" amounts so amounts get the `.rp` style. */
	const parts = (s: string) => s.split(/(Rp\s?[\d.,]+)/);
</script>

<div class="pg-c-notif" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else}
		<section class="wz-card">
			<div class="nt-bar">
				<Tabs fit={220} bind:value={tab} onchange={switchTab} items={[{ key: 'all', label: t('All'), count: d?.total }, { key: 'unread', label: t('Unread'), count: d?.unread_total }]} />
				{#if d?.unread_total}
					<button class="wz-btn wz-btn--ghost wz-btn--sm nt-mark" type="button" disabled={busy} onclick={readAll}><Icon name="check" class="wz-icon" /><span class="l">{t('Mark All Read')}</span><span class="s">{t('Mark Read')}</span></button>
				{/if}
			</div>
			{#if pd.loading && !d}
				<div class="wz-skel" style="height: 240px; border-radius: 16px"></div>
			{:else if d && d.all.length}
				<div>
					{#each d.all as n (n.id)}
						<a class="wz-notif" class:wz-notif--unread={!n.read_at} href="/notifications/{n.id}">
							<span class="wz-notif__dot"></span>
							<div style="min-width: 0">
								<p class="wz-notif__t">{n.title_text}</p>
								{#if n.body_text}<p class="wz-notif__b">{#each parts(n.body_text) as p, i (i)}{#if i % 2}<span class="rp">{p}</span>{:else}{p}{/if}{/each}</p>{/if}
							</div>
							<span class="wz-notif__time">{datetime(n.created_at)}</span>
						</a>
					{/each}
				</div>
			{:else if d}
				<WzEmpty icon="bell" title={t(tab === 'unread' ? "You're all caught up" : 'No notifications yet')} text={t('New updates about your documents and tickets appear here.')} />
			{/if}
		</section>
	{/if}
</div>
