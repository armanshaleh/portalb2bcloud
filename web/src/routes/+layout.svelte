<script lang="ts">
	/*
	 * KONTRAK LAYOUT — app shell
	 * Mobile (<768): satu kolom; header sticky (z-20) di atas; bottom bar fixed (z-20) + spacer pb-28 di <main>;
	 *   menu lengkap di sheet bawah (dialog, z-50); tepi px-4.
	 * Tablet (768–1023): header sticky dengan tombol menu → drawer kiri (dialog, z-50, tidak memakan ruang konten);
	 *   tanpa bottom bar; tepi px-6, jarak kartu gap-5.
	 * Desktop (≥1024): grid [16rem | 1fr]; sidebar sticky setinggi layar; konten max-w-7xl mx-auto px-8.
	 * Titik overlap yang diantisipasi: judul panjang di header (min-w-0 + truncate), menu panjang (sidebar scroll
	 *   sendiri), konten di bawah bottom bar (spacer), dialog di atas header (top layer + z-50), lebar halaman (overflow-x-clip).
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
	const QUICK = ['/backend/dashboard', '/app/users', '/backend/billing', '/backend/services', '/backend/tickets', '/app/user/dashboard', '/app/user/billing', '/app/user/tickets'];
	const quick = $derived((session.me?.nav ?? []).filter((i) => QUICK.includes(i.href)).slice(0, 3));
	// The same page in the current version (for the "back" link).
	const oldHref = $derived(page.url.pathname.replace(/^\/app\/users/, '/backend/users').replace(/^\/app\/user\//, '/user/') + page.url.search);
	const isActive = (href: string) => (href.startsWith('/app') ? page.url.pathname.startsWith(href) : false);

	function toggleTheme() {
		const dark = !document.documentElement.classList.contains('dark');
		document.documentElement.classList.toggle('dark', dark);
		try { localStorage.setItem('wc-theme', dark ? 'dark' : 'light'); } catch { /* private mode */ }
	}
</script>

{#snippet navList()}
	<nav aria-label={t('Main navigation')} class="flex flex-col gap-0.5">
		{#each sections as sec (sec.name)}
			{#if sec.name}<p class="px-3 pt-4 pb-1 text-[11px] font-semibold tracking-wide text-ink-3">{sec.name}</p>{/if}
			{#each sec.items as item (item.href)}
				<a
					href={item.href}
					data-sveltekit-reload={item.href.startsWith('/app') ? undefined : ''}
					aria-current={isActive(item.href) ? 'page' : undefined}
					class="flex min-h-11 min-w-0 items-center gap-3 rounded-xl px-3 text-[13.5px] font-medium transition-colors lg:min-h-10
						{isActive(item.href) ? 'bg-primary-soft text-primary-text font-semibold' : 'text-ink-2 hover:bg-hover hover:text-ink'}"
				>
					<Icon name={item.icon} class="size-[18px]" />
					<span class="truncate">{item.label}</span>
				</a>
			{/each}
		{/each}
	</nav>
{/snippet}

<Toaster />

<div class="min-h-dvh overflow-x-clip lg:grid lg:grid-cols-[16rem_minmax(0,1fr)]">
	<!-- Desktop sidebar: in the grid, sticky, scrolls on its own. -->
	<aside class="hidden lg:sticky lg:top-0 lg:flex lg:h-dvh lg:flex-col lg:gap-4 lg:border-r lg:border-line lg:bg-surface/70 lg:px-3 lg:py-5 lg:backdrop-blur">
		<!-- Same logo files and size as the current version (30px tall, light/dark swap). -->
		<a href={home} class="flex min-h-10 items-center px-3" data-sveltekit-reload={home.startsWith('/app') ? undefined : ''} aria-label={session.me?.brand ?? 'Wise Zone'}>
			<img src="/static/brand/wisezone-light.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} width="394" height="120" class="h-[30px] w-auto dark:hidden" />
			<img src="/static/brand/wisezone-dark.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} width="394" height="120" class="hidden h-[30px] w-auto dark:block" />
		</a>
		<div class="min-h-0 flex-1 overflow-y-auto pr-1">{@render navList()}</div>
		<a href={oldHref} data-sveltekit-reload class="flex min-h-10 items-center gap-2 rounded-xl px-3 text-[12.5px] text-ink-3 hover:bg-hover hover:text-ink">
			<Icon name="history" />{t('Back to the current version')}
		</a>
	</aside>

	<div class="flex min-w-0 flex-col">
		<!-- Header: sticky at z-20, everything inside can shrink. -->
		<header class="sticky top-0 z-20 border-b border-line bg-canvas/85 backdrop-blur">
			<div class="mx-auto flex min-h-16 w-full max-w-7xl items-center gap-3 px-4 md:px-6 lg:px-8">
				<button class="hidden size-11 shrink-0 place-items-center rounded-xl text-ink-2 hover:bg-hover md:max-lg:grid" aria-label={t('Menu')} onclick={() => (menuOpen = true)}>
					<Icon name="menu-2" class="size-5" />
				</button>
				<div class="min-w-0 flex-1">
					<h1 class="truncate text-[17px] font-bold">{page.data.title ? t(page.data.title) : ''}</h1>
					{#if page.data.subtitle}<p class="truncate text-[12.5px] text-ink-2 max-md:hidden">{t(page.data.subtitle)}</p>{/if}
				</div>
				<div class="flex shrink-0 items-center gap-1">
					<button class="grid size-11 place-items-center rounded-xl text-ink-2 hover:bg-hover md:size-10" aria-label={t('Light / Dark')} onclick={toggleTheme}>
						<Icon name="moon" class="size-5 dark:hidden" /><Icon name="sun" class="hidden size-5 dark:block" />
					</button>
					<a href="/notifications" data-sveltekit-reload class="relative hidden size-10 place-items-center rounded-xl text-ink-2 hover:bg-hover md:grid" aria-label={t('Notifications')}>
						<Icon name="bell" class="size-5" />
						{#if session.me?.unread}<span class="absolute top-1.5 right-1.5 grid min-w-4 place-items-center rounded-full bg-danger px-1 text-[10px] leading-4 font-bold text-white">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}
					</a>
					<a href="/account" data-sveltekit-reload class="hidden size-9 place-items-center rounded-full bg-primary-soft text-[13px] font-bold text-primary-text md:grid" aria-label={t('My Account')}>
						{(session.me?.user.name || session.me?.user.email || '?').slice(0, 1).toUpperCase()}
					</a>
				</div>
			</div>
		</header>

		<!-- Spacer for the phone bottom bar: pb-28 under 768px only. -->
		<main class="mx-auto w-full max-w-7xl flex-1 px-4 pt-4 pb-28 md:px-6 md:pt-6 md:pb-10 lg:px-8">
			{#if session.error === 'unavailable'}
				<div class="rounded-2xl border border-danger/40 bg-danger/10 px-4 py-3 text-[13.5px] text-danger">{t('The server could not be reached. Try again in a moment.')}</div>
			{:else}
				{@render children()}
			{/if}
		</main>
	</div>
</div>

<!-- Phone bottom bar: fixed at z-20, the page keeps a pb-28 spacer above it. -->
<nav class="fixed inset-x-0 bottom-0 z-20 border-t border-line bg-surface/90 pb-[env(safe-area-inset-bottom)] backdrop-blur md:hidden" aria-label={t('Quick navigation')}>
	<div class="grid grid-cols-5">
		{#each quick as q (q.href)}
			<a href={q.href} data-sveltekit-reload={q.href.startsWith('/app') ? undefined : ''} aria-current={isActive(q.href) ? 'page' : undefined}
				class="flex min-h-16 min-w-0 flex-col items-center justify-center gap-0.5 px-1 text-[11px] font-medium {isActive(q.href) ? 'text-primary-text' : 'text-ink-2'}">
				<Icon name={q.icon} class="size-[22px]" /><span class="w-full truncate text-center">{q.label}</span>
			</a>
		{/each}
		{#each Array(Math.max(0, 3 - quick.length)) as _, i (i)}<span></span>{/each}
		<a href="/notifications" data-sveltekit-reload class="flex min-h-16 min-w-0 flex-col items-center justify-center gap-0.5 text-[11px] font-medium text-ink-2">
			<Icon name="bell" class="size-[22px]" /><span class="truncate">{t('Alerts')}{session.me?.unread ? ` (${session.me.unread > 99 ? '99+' : session.me.unread})` : ''}</span>
		</a>
		<button class="flex min-h-16 min-w-0 flex-col items-center justify-center gap-0.5 text-[11px] font-medium text-ink-2" onclick={() => (menuOpen = true)}>
			<Icon name="menu-2" class="size-[22px]" /><span class="truncate">{t('Menu')}</span>
		</button>
	</div>
</nav>

<!-- Menu for phones and tablets: a dialog, so it never pushes the content. -->
<Dialog bind:open={menuOpen} title={session.me?.user.name || session.me?.brand || 'Wise Zone'} description={session.me?.user.email}>
	{@render navList()}
	<div class="mt-4 flex flex-col gap-1 border-t border-line pt-3">
		<a href="/account" data-sveltekit-reload class="flex min-h-11 items-center gap-3 rounded-xl px-3 text-[13.5px] text-ink-2 hover:bg-hover"><Icon name="user-circle" class="size-[18px]" />{t('My Account')}</a>
		<a href={oldHref} data-sveltekit-reload class="flex min-h-11 items-center gap-3 rounded-xl px-3 text-[13.5px] text-ink-2 hover:bg-hover"><Icon name="history" class="size-[18px]" />{t('Back to the current version')}</a>
	</div>
</Dialog>
