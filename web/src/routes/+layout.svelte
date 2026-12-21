<script lang="ts">
	/*
	 * KONTRAK LAYOUT — app shell (desain kanvas Wise Zone)
	 * HP (<768) & tablet (768–1023): header polos sticky (z-20) berisi judul + subjudul + tema;
	 *   bottom bar mengambang (kartu bulat, fixed z-20, 12px dari tepi) berisi Ringkasan · Tagihan · Tiket · Notifikasi · Menu;
	 *   <main> punya spacer pb-32 agar konten tidak tertutup; menu lengkap di dialog (z-50). Tepi px-4 (HP) / px-6 (tablet).
	 * Desktop (≥1024): flex [sidebar kartu 248px | kolom]; sidebar kartu mengambang (margin 12px, radius 20, sticky setinggi layar,
	 *   scroll sendiri), bisa diciutkan jadi 68px (ikon saja, disimpan di localStorage `wz-sb`);
	 *   header = kartu mengambang sticky (top 12px, radius 20, min-h 60) berisi judul, subjudul, tema, notifikasi, avatar.
	 * Overlap yang diantisipasi: judul panjang (min-w-0 + truncate), label menu panjang (truncate), menu panjang (scroll sendiri),
	 *   konten di bawah bottom bar (spacer), dialog di atas header (top layer + z-50), lebar halaman (overflow-x-clip).
	 */
	import '../app.css';
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { session, loadSession } from '$lib/session.svelte';
	import { t } from '$lib/i18n.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Dialog from '$lib/components/Dialog.svelte';
	import Toaster from '$lib/components/Toaster.svelte';

	let { children }: { children: Snippet } = $props();
	let menuOpen = $state(false);

	onMount(loadSession);

	const sections = $derived.by(() => {
		const out: { name: string; items: typeof session.me extends null ? never : NonNullable<typeof session.me>['nav'] }[] = [];
		for (const item of session.me?.nav ?? []) {
			const last = out[out.length - 1];
			if (last && last.name === item.section) last.items.push(item);
			else out.push({ name: item.section, items: [item] });
		}
		return out;
	});
	const home = $derived(session.me?.home ?? '/app');
	// Bottom bar: home, the first two sections the user may open, alerts, menu.
	// Bottom bar (HP & tablet): Ringkasan · Tagihan · Tiket, lalu Notifikasi dan Menu — sama seperti kanvas.
	const QUICK: Record<string, string> = {
		'/backend/dashboard': 'Overview', '/backend/billing': 'Billing', '/backend/tickets': 'Tickets',
		'/app/user/dashboard': 'Overview', '/app/user/billing': 'Billing', '/app/user/tickets': 'Tickets'
	};
	const quick = $derived((session.me?.nav ?? []).filter((i) => i.href in QUICK).slice(0, 3).map((i) => ({ ...i, label: t(QUICK[i.href]) })));
	let collapsed = $state(false);
	onMount(() => { try { collapsed = localStorage.getItem('wz-sb') === '1'; } catch { /* private mode */ } });
	function toggleSidebar() {
		collapsed = !collapsed;
		try { localStorage.setItem('wz-sb', collapsed ? '1' : '0'); } catch { /* private mode */ }
	}
	const initials = $derived.by(() => {
		const n = (session.me?.user.name || session.me?.user.email || '?').trim();
		const parts = n.split(/[\s@.]+/).filter(Boolean);
		return ((parts[0]?.[0] ?? '?') + (parts[1]?.[0] ?? '')).toUpperCase();
	});
	// The same page in the current version (for the "back" link).
	const oldHref = $derived(page.url.pathname.replace(/^\/app\/users/, '/backend/users').replace(/^\/app\/user\//, '/user/') + page.url.search);
	const isActive = (href: string) => {
		if (!href.startsWith('/app')) return false;
		const [path, query] = href.split('?');
		if (!page.url.pathname.startsWith(path)) return false;
		if (!query) return true;
		const want = new URLSearchParams(query);
		for (const [k, v] of want) if ((page.url.searchParams.get(k) ?? (k === 'tab' ? 'staff' : '')) !== v) return false;
		return true;
	};

	function toggleTheme() {
		const dark = !document.documentElement.classList.contains('dark');
		document.documentElement.classList.toggle('dark', dark);
		try { localStorage.setItem('wc-theme', dark ? 'dark' : 'light'); } catch { /* private mode */ }
	}
</script>

{#snippet navList(mini = false)}
	<nav aria-label={t('Main navigation')} class="flex flex-col gap-0.5">
		{#each sections as sec, si (sec.name || si)}
			{#if sec.name}<p class="truncate px-3 pt-4 pb-1.5 text-[11px] font-semibold text-ink-3 {mini ? 'text-transparent select-none' : ''}">{sec.name}</p>{:else if si > 0}<div class="h-3"></div>{/if}
			{#each sec.items as item (item.href)}
				<a
					href={item.href}
					title={mini ? item.label : undefined}
					data-sveltekit-reload={item.href.startsWith('/app') ? undefined : ''}
					aria-current={isActive(item.href) ? 'page' : undefined}
					class="flex min-h-11 min-w-0 items-center gap-3 rounded-[14px] px-3 text-[14px] font-medium transition-colors
						{isActive(item.href) ? 'bg-primary-soft font-semibold text-primary-text' : 'text-ink hover:bg-hover'}"
				>
					<Icon name={item.icon} class="size-[18px] shrink-0" />
					<span class="truncate transition-opacity duration-150 {mini ? 'opacity-0' : ''}">{item.label}</span>
				</a>
			{/each}
		{/each}
	</nav>
{/snippet}

<Toaster />

<div class="min-h-dvh overflow-x-clip lg:flex">
	<!-- Desktop: sidebar kartu mengambang, sticky, scroll sendiri, bisa diciutkan. -->
	<aside
		class="hidden shrink-0 lg:sticky lg:top-3 lg:m-3 lg:mr-0 lg:flex lg:h-[calc(100dvh-24px)] lg:flex-col lg:rounded-[20px] lg:border lg:border-line lg:bg-surface lg:px-3 lg:pt-2.5 lg:pb-3 lg:shadow-[0_1px_2px_rgba(15,23,42,.04),0_8px_24px_rgba(15,23,42,.06)] lg:transition-[width] lg:duration-200
			{collapsed ? 'lg:w-[68px]' : 'lg:w-[248px]'}"
	>
		<a href={home} class="mb-3 flex min-h-12 shrink-0 items-center overflow-hidden px-1.5" data-sveltekit-reload={home.startsWith('/app') ? undefined : ''} aria-label={session.me?.brand ?? 'Wise Zone'}>
			{#if collapsed}
				<img src="/static/brand/mark.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} class="h-[30px] w-auto" />
			{:else}
				<img src="/static/brand/wisezone-light.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} width="394" height="120" class="h-[34px] w-auto dark:hidden" />
				<img src="/static/brand/wisezone-dark.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} width="394" height="120" class="hidden h-[34px] w-auto dark:block" />
			{/if}
		</a>
		<div class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">{@render navList(collapsed)}</div>
		<div class="mt-2 flex shrink-0 flex-col gap-0.5 border-t border-line pt-2">
			{#if !collapsed}
				<a href={oldHref} data-sveltekit-reload class="flex min-h-10 min-w-0 items-center gap-3 rounded-[14px] px-3 text-[13px] text-ink-3 hover:bg-hover hover:text-ink">
					<Icon name="history" class="size-[18px] shrink-0" /><span class="truncate">{t('Back to the current version')}</span>
				</a>
			{/if}
			<button type="button" onclick={toggleSidebar} aria-expanded={!collapsed} title={collapsed ? t('Expand') : t('Collapse')}
				class="flex min-h-11 min-w-0 items-center gap-3 rounded-[14px] px-3 text-[14px] font-medium text-ink hover:bg-hover">
				<Icon name="layout-sidebar-left-collapse" class="size-[18px] shrink-0 transition-transform duration-200 {collapsed ? 'rotate-180' : ''}" />
				<span class="truncate {collapsed ? 'opacity-0' : ''}">{t('Collapse')}</span>
			</button>
		</div>
	</aside>

	<div class="flex min-w-0 flex-1 flex-col">
		<!-- HP/tablet: header polos. Desktop: kartu mengambang sticky. -->
		<header class="sticky top-0 z-20 border-b border-line bg-canvas/90 backdrop-blur lg:top-3 lg:mx-8 lg:mt-3 lg:rounded-[20px] lg:border lg:bg-surface lg:shadow-[0_1px_2px_rgba(15,23,42,.04),0_8px_24px_rgba(15,23,42,.06)]">
			<div class="flex min-h-[60px] w-full items-center gap-3 px-4 md:px-6 lg:px-4">
				<div class="min-w-0 flex-1 py-2">
					<h1 class="truncate text-[17px] leading-6 font-bold">{page.data.title ? t(page.data.title) : ''}</h1>
					{#if page.data.subtitle}<p class="truncate text-[13px] leading-5 text-ink-2">{t(page.data.subtitle)}</p>{/if}
				</div>
				<div class="flex shrink-0 items-center gap-1">
					<button class="grid size-10 place-items-center rounded-xl text-ink-2 hover:bg-hover" aria-label={t('Light / Dark')} onclick={toggleTheme}>
						<Icon name="moon" class="size-5 dark:hidden" /><Icon name="sun" class="hidden size-5 dark:block" />
					</button>
					<a href="/notifications" data-sveltekit-reload class="relative hidden size-10 place-items-center rounded-xl text-ink-2 hover:bg-hover lg:grid" aria-label={t('Notifications')}>
						<Icon name="bell" class="size-5" />
						{#if session.me?.unread}<span class="absolute top-0.5 right-0.5 grid min-w-[18px] place-items-center rounded-full bg-danger px-1 text-[10px] leading-[18px] font-bold text-white">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}
					</a>
					<a href="/account" data-sveltekit-reload class="ml-1 hidden size-9 place-items-center rounded-full bg-primary-soft text-[12px] font-bold text-primary-text lg:grid" aria-label={t('My Account')}>{initials}</a>
				</div>
			</div>
		</header>

		<!-- Spacer untuk bottom bar mengambang di HP/tablet. -->
		<main class="w-full flex-1 px-4 pt-4 pb-32 md:px-6 md:pt-5 lg:px-8 lg:pt-4 lg:pb-10">
			<div class="mx-auto w-full max-w-[1400px]">
				{#if session.error === 'unavailable'}
					<div class="rounded-2xl border border-danger/40 bg-danger/10 px-4 py-3 text-[13.5px] text-danger">{t('The server could not be reached. Try again in a moment.')}</div>
				{:else}
					{@render children()}
				{/if}
			</div>
		</main>
	</div>
</div>

<!-- Bottom bar HP & tablet: kartu bulat mengambang, fixed z-20. -->
<nav class="fixed inset-x-3 bottom-[max(12px,env(safe-area-inset-bottom))] z-20 rounded-[26px] border border-line bg-surface/95 p-1.5 shadow-[0_1px_2px_rgba(15,23,42,.06),0_10px_30px_rgba(15,23,42,.12)] backdrop-blur md:inset-x-6 lg:hidden" aria-label={t('Quick navigation')}>
	<div class="grid grid-cols-5 gap-1">
		{#each quick as q (q.href)}
			<a href={q.href} data-sveltekit-reload={q.href.startsWith('/app') ? undefined : ''} aria-current={isActive(q.href) ? 'page' : undefined}
				class="flex min-h-[52px] min-w-0 flex-col items-center justify-center gap-0.5 rounded-[20px] px-1 text-[11px] font-medium {isActive(q.href) ? 'bg-primary-soft font-semibold text-primary-text' : 'text-ink-2'}">
				<Icon name={q.icon} class="size-[22px]" /><span class="w-full truncate text-center">{q.label}</span>
			</a>
		{/each}
		{#each Array(Math.max(0, 3 - quick.length)) as _, i (i)}<span></span>{/each}
		<a href="/notifications" data-sveltekit-reload class="relative flex min-h-[52px] min-w-0 flex-col items-center justify-center gap-0.5 rounded-[20px] px-1 text-[11px] font-medium text-ink-2">
			<span class="relative"><Icon name="bell" class="size-[22px]" />
				{#if session.me?.unread}<span class="absolute -top-1.5 left-3 grid min-w-[18px] place-items-center rounded-full bg-danger px-1 text-[10px] leading-[18px] font-bold text-white">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}
			</span>
			<span class="w-full truncate text-center">{t('Notifications')}</span>
		</a>
		<button class="flex min-h-[52px] min-w-0 flex-col items-center justify-center gap-0.5 rounded-[20px] px-1 text-[11px] font-medium text-ink-2" onclick={() => (menuOpen = true)}>
			<Icon name="menu-2" class="size-[22px]" /><span class="w-full truncate text-center">{t('Menu')}</span>
		</button>
	</div>
</nav>

<!-- Menu HP & tablet: dialog, tidak mendorong konten. -->
<Dialog bind:open={menuOpen} title={session.me?.user.name || session.me?.brand || 'Wise Zone'} description={session.me?.user.email}>
	{@render navList()}
	<div class="mt-4 flex flex-col gap-1 border-t border-line pt-3">
		<a href="/account" data-sveltekit-reload class="flex min-h-11 items-center gap-3 rounded-[14px] px-3 text-[14px] text-ink hover:bg-hover"><Icon name="user-circle" class="size-[18px]" />{t('My Account')}</a>
		<a href={oldHref} data-sveltekit-reload class="flex min-h-11 items-center gap-3 rounded-[14px] px-3 text-[14px] text-ink-2 hover:bg-hover"><Icon name="history" class="size-[18px]" />{t('Back to the current version')}</a>
	</div>
</Dialog>
