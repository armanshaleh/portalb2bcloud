<script lang="ts">
	/*
	 * KONTRAK LAYOUT — app shell = markup kanvas Wise Zone (wz-root/wz-side/wz-col/wz-head/wz-main/wz-bottombar, CSS di $lib/wz/wz.css)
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
	import '$lib/wz/wz.css';
	import '$lib/wz/app-shell.css';
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { session, loadSession } from '$lib/session.svelte';
	import { t } from '$lib/i18n.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Dialog from '$lib/components/Dialog.svelte';
	import Toaster from '$lib/components/Toaster.svelte';
	import { head, setHead } from '$lib/head.svelte';
	import { idr } from '$lib/format';
	import { beforeNavigate } from '$app/navigation';

	let { children }: { children: Snippet } = $props();
	beforeNavigate(() => setHead(''));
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
		'/app/backend/dashboard': 'Overview', '/app/backend/billing': 'Billing', '/app/backend/tickets': 'Tickets',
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

	let theme = $state<'light' | 'dark'>('light');
	onMount(() => { theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light'; document.documentElement.dataset.theme = theme; });
	function toggleTheme() {
		const dark = !document.documentElement.classList.contains('dark');
		document.documentElement.classList.toggle('dark', dark);
		theme = dark ? 'dark' : 'light';
		document.documentElement.dataset.theme = theme;
		try { localStorage.setItem('wc-theme', theme); } catch { /* private mode */ }
	}
</script>

<Toaster />

<div class="wz-root has-shell sb wz-app" data-theme={theme}>
	<input class="sb-toggle" type="checkbox" id="sbToggle" aria-label={t('Collapse')} checked={collapsed} onchange={toggleSidebar} />
	<!-- Desktop: sidebar kartu (kanvas). -->
	<aside class="wz-side" aria-label={t('Main navigation')}>
		<div class="wz-side__logo">
			<a href={home} class="wz-logo-full" data-sveltekit-reload={home.startsWith('/app') ? undefined : ''} aria-label={session.me?.brand ?? 'Wise Zone'}>
				<span class="wz-logo-mark">
					<img class="wz-logo-light" src="/static/brand/mark-light.png?v={session.me?.asset_v ?? ''}" alt="" />
					<img class="wz-logo-dark" src="/static/brand/mark-dark.png?v={session.me?.asset_v ?? ''}" alt="" />
				</span>
				<span class="wz-logo-text">
					<img class="wz-logo-light" src="/static/brand/wise-text-light.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} />
					<img class="wz-logo-dark" src="/static/brand/wise-text-dark.png?v={session.me?.asset_v ?? ''}" alt={session.me?.brand ?? 'Wise Zone'} />
				</span>
			</a>
		</div>
		<nav class="wz-app-nav">
			{#each sections as sec, si (sec.name || si)}
				{#if sec.name}<p class="wz-side__section">{sec.name}</p>{/if}
				{#each sec.items as item (item.href)}
					<a class="wz-nav" href={item.href} title={item.label} data-sveltekit-reload={item.href.startsWith('/app') ? undefined : ''} aria-current={isActive(item.href) ? 'page' : undefined}>
						<Icon name={item.icon} class="wz-icon" /><span class="lbl">{item.label}</span>
					</a>
				{/each}
			{/each}
		</nav>
		<div class="wz-side__foot">
			<label class="wz-nav sb-collapse" for="sbToggle" title={collapsed ? t('Expand') : t('Collapse')}><Icon name="layout-sidebar-left-collapse" class="wz-icon" /><span class="lbl">{t('Collapse')}</span></label>
		</div>
	</aside>

	<div class="wz-col">
		<header class="wz-head">
			{#if head.back}<a class="wz-iconbtn wz-head__back" href={head.back} aria-label={t('Back')} data-sveltekit-reload={head.back.startsWith('/app') ? undefined : ''}><Icon name="arrow-left" class="wz-icon" /></a>{/if}
			<div style="min-width: 0; flex: 1">
				{#if head.title}
					<div class="wz-head__row">
						<h1 class="wz-head__title"><span class="wz-app-desk-inline">{head.title}</span><span class="wz-app-mob-inline">{head.mobileTitle ? t(head.mobileTitle) : head.title}</span></h1>
						{#each head.badges as b (b.text)}<span class="wz-badge wz-badge--{b.tone} wz-app-desk-inline">{t(b.text)}</span>{/each}
					</div>
					{#if head.sub || head.money}<p class="wz-head__sub" class:wz-app-desk-block={!!head.mobileTitle}>{head.sub}{#if head.money}{head.sub ? ' · ' : ''}<span class="rp">{idr(head.money.v)}</span>{head.money.suffix ? ` / ${t(head.money.suffix)}` : ""}{/if}</p>{/if}
				{:else}
					<h1 class="wz-head__title">{page.data.title ? t(page.data.title) : ''}</h1>
					{#if page.data.subtitle}<p class="wz-head__sub">{t(page.data.subtitle)}</p>{/if}
				{/if}
			</div>
			<div class="wz-head__end">
				{#each head.btns as b (b.href)}<a class="wz-btn wz-btn--sm {b.primary ? 'wz-btn--primary' : 'wz-btn--outline'} wz-app-desk-inline" href={b.href} data-sveltekit-reload={b.reload ? '' : undefined} style={b.primary ? 'color: var(--primary-ink)' : ''}><Icon name={b.icon} class="wz-icon" />{t(b.label)}</a>{/each}
				{#if head.danger}{@const dg = head.danger}<button class="wz-btn wz-btn--danger-ghost wz-btn--sm wz-app-desk-inline" type="button" onclick={dg.onclick}><Icon name={dg.icon} class="wz-icon" />{t(dg.label)}</button><button class="wz-iconbtn wz-app-mob-inline" type="button" style="color: var(--danger)" aria-label={t(dg.label)} title={t(dg.label)} onclick={dg.onclick}><Icon name={dg.icon} class="wz-icon" /></button>{/if}
				{#if head.acts.length}<span class="wz-head__acts">{#each head.acts as a (a.icon)}<a class="wz-iconbtn" href={a.href} aria-label={a.label} title={a.label} target="_blank" rel="noopener"><Icon name={a.icon} class="wz-icon" /></a>{/each}</span>{/if}
				<button class="wz-iconbtn" type="button" aria-label={t('Light / Dark')} onclick={toggleTheme}><Icon name={theme === 'dark' ? 'sun' : 'moon'} class="wz-icon" /></button>
				<span class="wz-app-desk" style="position: relative">
					<a class="wz-iconbtn" href="{base}/notifications" aria-label={t('Notifications')}><Icon name="bell" class="wz-icon" /></a>
					{#if session.me?.unread}<span class="wz-count" style="position: absolute; top: 2px; right: 2px">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}
				</span>
				<a class="wz-userchip wz-app-desk" href="{base}/account" aria-label={t('My Account')}><span class="wz-avatar">{initials}</span></a>
			</div>
		</header>
		<main class="wz-main wz-wrap">
			{#if head.title && head.mobileTitle}
				<!-- HP: judul detail (nomor + lencana + subjudul) pindah ke atas isi halaman, header hanya judul umum (kanvas). -->
				<div class="wz-app-mob-block" style="flex-direction: column; gap: 8px">
					<p class="wz-dhead__code" style="margin: 0; min-width: 0; overflow-wrap: anywhere">{head.title}</p>
					{#if head.badges.length}<div style="display: flex; flex-wrap: wrap; gap: 6px">{#each head.badges as b (b.text)}<span class="wz-badge wz-badge--{b.tone}">{t(b.text)}</span>{/each}</div>{/if}
					{#if head.sub || head.money}<p style="margin: 0; font-size: 12.5px; color: var(--ink-2)">{head.sub}{#if head.money}{head.sub ? ' · ' : ''}<span class="rp">{idr(head.money.v)}</span>{head.money.suffix ? ` / ${t(head.money.suffix)}` : ''}{/if}</p>{/if}
				</div>
			{/if}
			{#if head.btns.length}
				<div class="wz-app-mob-block" style="flex-wrap: wrap; gap: 8px; justify-content: flex-end">{#each head.btns as b (b.href)}<a class="wz-btn wz-btn--sm {b.primary ? 'wz-btn--primary' : 'wz-btn--outline'}" href={b.href} data-sveltekit-reload={b.reload ? '' : undefined} style={b.primary ? 'color: var(--primary-ink)' : ''}><Icon name={b.icon} class="wz-icon" />{t(b.label)}</a>{/each}</div>
			{/if}
			{#if session.error === 'unavailable'}
				<div class="wz-banner wz-banner--danger"><div><b>{t('The server could not be reached. Try again in a moment.')}</b></div></div>
			{:else}
				{@render children()}
			{/if}
		</main>
	</div>

	<!-- HP & tablet: bottom bar kanvas. -->
	<nav class="wz-bottombar" aria-label={t('Quick navigation')}>
		{#each quick as q (q.href)}
			<a class="wz-tabbtn" href={q.href} data-sveltekit-reload={q.href.startsWith('/app') ? undefined : ''} aria-current={isActive(q.href) ? 'page' : undefined}><Icon name={q.icon} class="wz-icon" />{q.label}</a>
		{/each}
		<a class="wz-tabbtn" href="{base}/notifications" aria-current={page.url.pathname.startsWith(`${base}/notifications`) ? 'page' : undefined}><Icon name="bell" class="wz-icon" />{#if session.me?.unread}<span class="wz-tabcount">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}{t('Notifications')}</a>
		<button class="wz-tabbtn" type="button" onclick={() => (menuOpen = true)}><Icon name="menu-2" class="wz-icon" />{t('Menu')}</button>
	</nav>
</div>

<!-- Menu HP & tablet. -->
<Dialog bind:open={menuOpen} title={session.me?.user.name || session.me?.brand || 'Wise Zone'} description={session.me?.user.email}>
	<nav class="wz-app-nav">
		{#each sections as sec, si (sec.name || si)}
			{#if sec.name}<p class="wz-side__section">{sec.name}</p>{/if}
			{#each sec.items as item (item.href)}
				<a class="wz-nav" href={item.href} data-sveltekit-reload={item.href.startsWith('/app') ? undefined : ''} aria-current={isActive(item.href) ? 'page' : undefined}><Icon name={item.icon} class="wz-icon" /><span class="lbl">{item.label}</span></a>
			{/each}
		{/each}
		<p class="wz-side__section">{t('Account')}</p>
		<a class="wz-nav" href="{base}/account"><Icon name="user-circle" class="wz-icon" /><span class="lbl">{t('My Account')}</span></a>
		<a class="wz-nav" href={oldHref} data-sveltekit-reload><Icon name="history" class="wz-icon" /><span class="lbl">{t('Back to the current version')}</span></a>
	</nav>
</Dialog>
