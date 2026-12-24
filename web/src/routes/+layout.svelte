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
	import LoginGate from '$lib/wz/LoginGate.svelte';
	import { getJson, postForm } from '$lib/api.svelte';
	import { reloadPage } from '$lib/page.svelte';
	import { dateTime } from '$lib/i18n.svelte';
	import Toaster from '$lib/components/Toaster.svelte';
	import { head, setHead } from '$lib/head.svelte';
	import { idr } from '$lib/format';
	import { beforeNavigate, onNavigate } from '$app/navigation';
	import { onLinkClick } from '$lib/nav';
	import { watchScrollFade } from '$lib/fade';
	import { refitOnRotate } from '$lib/viewport';

	let { children }: { children: Snippet } = $props();
	// Hanya saat pindah halaman; ganti tab (query) tidak boleh mengosongkan header (kedip).
	beforeNavigate(({ from, to }) => { menuOpen = false; sheet = ''; if (from?.url.pathname !== to?.url.pathname) setHead(''); });
	// Halaman lama tetap tampil sampai data halaman baru siap (maks. 0,7 dtk), lalu langsung diganti (tanpa pudar bertumpuk).
	// requestAnimationFrame berhenti selama transisi menunggu, jadi dicek dengan setTimeout.
	function contentReady() {
		const until = Date.now() + 700;
		return new Promise<void>((done) => {
			const check = () => (!document.querySelector('.wz-main .wz-skel') || Date.now() > until ? done() : setTimeout(check, 30));
			setTimeout(check, 0);
		});
	}
	// Transisi halus antar halaman (ganti tab di halaman yang sama tidak perlu).
	onNavigate((nav) => {
		if (!document.startViewTransition || nav.from?.url.pathname === nav.to?.url.pathname) return;
		return new Promise((resolve) => {
			document.startViewTransition(async () => { resolve(); await nav.complete; await contentReady(); });
		});
	});
	onMount(() => {
		document.addEventListener('click', onLinkClick, true);
		return () => document.removeEventListener('click', onLinkClick, true);
	});
	onMount(watchScrollFade);
	onMount(refitOnRotate);
	let menuOpen = $state(false);
	let sheet = $state<'' | 'notif' | 'account'>('');
	type N = { id: string; title_text: string; body_text: string | null; read_at: string | null; created_at: string };
	let notifs = $state<N[] | null>(null);
	async function openNotifs() {
		menuOpen = false;
		if (sheet === 'notif') { sheet = ''; return; }
		sheet = 'notif';
		await loadNotifs();
	}
	/** Diambil lebih dulu supaya lembar notifikasi terbuka tanpa meloncat. */
	async function loadNotifs() {
		try {
			const res = await getJson<{ page: { all: N[] }; unread: number }>('/notifications');
			notifs = res.page.all.slice(0, 5);
			if (session.me) session.me.unread = res.unread;
		} catch { notifs ??= []; }
	}
	async function readAll() {
		await postForm('/notifications/read-all', {});
		if (session.me) session.me.unread = 0;
		notifs = (notifs ?? []).map((n) => ({ ...n, read_at: n.read_at ?? new Date().toISOString() }));
		reloadPage();
	}
	function toggle(what: 'menu' | 'account') {
		if (what === 'menu') { sheet = ''; menuOpen = !menuOpen; } else sheet = sheet === 'account' ? '' : 'account';
	}
	function closeSheets() { menuOpen = false; sheet = ''; }
	async function logout() {
		await postForm('/logout', {});
		location.href = '/auth';
	}
	const otherLang = $derived(session.me?.lang === 'id' ? { code: 'en', name: 'English' } : { code: 'id', name: 'Bahasa Indonesia' });

	onMount(async () => { await loadSession(); if (session.me) await loadNotifs(); });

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
	// Desktop: atas popup notif/akun sejajar dengan atas kartu pertama, kanannya rata dengan header.
	function placePop(node: HTMLElement) {
		const place = () => {
			const h = document.querySelector('.wz-app:not(.wz-sheets) .wz-head')?.getBoundingClientRect();
			if (!h) return;
			node.style.setProperty('--pop-top', `${Math.round(h.bottom) + 12}px`);
			node.style.setProperty('--pop-right', `${Math.round(document.documentElement.clientWidth - h.right)}px`);
		};
		place();
		window.addEventListener('resize', place);
		return { destroy: () => window.removeEventListener('resize', place) };
	}
	function toggleSidebar() {
		collapsed = !collapsed;
		try { localStorage.setItem('wz-sb', collapsed ? '1' : '0'); } catch { /* private mode */ }
	}
	const initials = $derived.by(() => {
		const n = (session.me?.user.name || session.me?.user.email || '?').trim();
		const parts = n.split(/[\s@.]+/).filter(Boolean);
		return ((parts[0]?.[0] ?? '?') + (parts[1]?.[0] ?? '')).toUpperCase();
	});
	// Halaman yang alamatnya di luar menu induknya.
	const menuPath = () => {
		let p = page.url.pathname
			.replace(`${base}/backend/contracts`, `${base}/backend/docs`)
			.replace(`${base}/user/docs`, `${base}/user/contracts`)
			.replace(`${base}/backend/customers/`, `${base}/users/`);
		const hasTerms = session.me?.nav?.some((i) => i.href === '/app/backend/quote-terms');
		if (!hasTerms) p = p.replace(`${base}/backend/quote-terms`, `${base}/backend/settings`);
		return p;
	};
	const isActive = (href: string) => {
		if (!href.startsWith('/app')) return false;
		const [path, query] = href.split('?');
		if (!menuPath().startsWith(path)) return false;
		if (!query) return true;
		const want = new URLSearchParams(query);
		// Detail pelanggan tidak punya ?tab, tetapi tetap bagian menu Pelanggan.
		const detail = page.url.pathname.startsWith(`${base}/backend/customers/`);
		for (const [k, v] of want) if ((detail ? 'customers' : page.url.searchParams.get(k) ?? (k === 'tab' ? 'staff' : '')) !== v) return false;
		return true;
	};

	let theme = $state<'light' | 'dark'>('light');
	// Judul tab browser mengikuti judul halaman yang sedang dibuka.
	$effect(() => {
		const name = head.title || (page.data.title ? t(page.data.title) : '');
		document.title = name ? `${name} · Wise Zone` : 'Wise Zone';
	});
	onMount(() => { theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light'; document.documentElement.dataset.theme = theme; });
	function toggleTheme() {
		const dark = !document.documentElement.classList.contains('dark');
		document.documentElement.classList.toggle('dark', dark);
		theme = dark ? 'dark' : 'light';
		document.documentElement.dataset.theme = theme;
		try { localStorage.setItem('wc-theme', theme); } catch { /* private mode */ }
	}

	// Kolom tanggal yang tidak di-bind: petunjuk kosong (iPhone) ikut isinya.
	$effect(() => {
		const sync = (e: Event) => { const el = e.target as HTMLInputElement; if (/^(date|time|datetime-local)$/.test(el.type)) el.toggleAttribute('data-empty', !el.value); };
		document.addEventListener('input', sync, true);
		return () => document.removeEventListener('input', sync, true);
	});
</script>

<Toaster />

{#if !session.me}
	<div class="wz-root wz-app" data-theme={theme} style="display: grid; place-items: center; min-height: 100dvh">
		{#if session.error}<p class="cap">{t('The server could not be reached. Try again in a moment.')}</p>{/if}
	</div>
{:else}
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
				{#each head.btns as b (b.href)}<a class="wz-iconbtn wz-app-mob-inline" href={b.href} data-sveltekit-reload={b.reload ? '' : undefined} aria-label={t(b.label)} title={t(b.label)}><Icon name={b.icon} class="wz-icon" /></a>{/each}
				{#if head.danger}{@const dg = head.danger}<button class="wz-btn wz-btn--danger-ghost wz-btn--sm wz-app-desk-inline" type="button" onclick={dg.onclick}><Icon name={dg.icon} class="wz-icon" />{t(dg.label)}</button><button class="wz-iconbtn wz-app-mob-inline" type="button" style="color: var(--danger)" aria-label={t(dg.label)} title={t(dg.label)} onclick={dg.onclick}><Icon name={dg.icon} class="wz-icon" /></button>{/if}
				{#if head.acts.length}<span class="wz-head__acts">{#each head.acts as a (a.icon)}<a class="wz-iconbtn" href={a.href} aria-label={a.label} title={a.label} target="_blank" rel="noopener"><Icon name={a.icon} class="wz-icon" /></a>{/each}</span>{/if}
				<button class="wz-iconbtn" type="button" aria-label={t('Light / Dark')} onclick={toggleTheme}><Icon name={theme === 'dark' ? 'sun' : 'moon'} class="wz-icon" /></button>
				<span class="wz-app-desk" style="position: relative">
					<button class="wz-iconbtn" type="button" aria-label={t('Notifications')} aria-expanded={sheet === 'notif'} onclick={openNotifs}><Icon name="bell" class="wz-icon" /></button>
					{#if session.me?.unread}<span class="wz-count" style="position: absolute; top: 2px; right: 2px">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}
				</span>
				<button class="wz-userchip wz-app-desk" type="button" aria-label={t('My Account')} aria-expanded={sheet === 'account'} onclick={() => toggle('account')}><span class="wz-avatar">{initials}</span></button>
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
			<a class="wz-tabbtn" href={q.href} data-sveltekit-reload={q.href.startsWith('/app') ? undefined : ''} aria-current={!menuOpen && sheet !== 'notif' && isActive(q.href) ? 'page' : undefined}><Icon name={q.icon} class="wz-icon" />{q.label}</a>
		{/each}
		<button class="wz-tabbtn" type="button" onclick={openNotifs} aria-current={sheet === 'notif' || (!menuOpen && page.url.pathname.startsWith(`${base}/notifications`)) ? 'page' : undefined}><Icon name="bell" class="wz-icon" />{#if session.me?.unread}<span class="wz-tabcount">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}{t('Notifications')}</button>
		<button class="wz-tabbtn" type="button" aria-current={menuOpen ? 'page' : undefined} onclick={() => toggle('menu')}><Icon name="menu-2" class="wz-icon" />{t('Menu')}</button>
	</nav>
</div>

{/if}

<!-- Lembar menu (HP & tablet), notifikasi (semua ukuran), dan akun — kanvas c-menu-* / c-notifsheet-*. -->
{#snippet accountItems()}
	<a class="wz-sheet__item" href="{base}/account" onclick={closeSheets}><Icon name="user-circle" />{t('My Account')}</a>
	<a class="wz-sheet__item" href="/lang/{otherLang.code}" data-sveltekit-reload><Icon name="language" />{otherLang.name}</a>
	<button class="wz-sheet__item" type="button" onclick={toggleTheme}><Icon name={theme === 'dark' ? 'sun' : 'moon'} />{theme === 'dark' ? t('Light Mode') : t('Dark Mode')}</button>
	<button class="wz-sheet__item" type="button" onclick={logout}><Icon name="logout" />{t('Sign Out')}</button>
{/snippet}
{#if session.me && (menuOpen || sheet)}
	<div class="wz-app wz-sheets" data-theme={theme}>
		<button class="wz-sheet-bd" type="button" aria-label={t('Close')} onclick={closeSheets}></button>
		<div class="wz-sheet" use:placePop class:wz-sheet--n={sheet === 'notif'} class:wz-sheet--acc={sheet === 'account'} role="dialog" aria-label={sheet === 'notif' ? t('Notifications') : t('Menu')}>
			<div class="wz-sheet__head">
				{#if sheet === 'notif'}
					<strong>{t('Notifications')}{#if session.me.unread}<span class="wz-sheet__cnt">{session.me.unread > 99 ? '99+' : session.me.unread}</span>{/if}</strong>
				{:else}
					<div class="wz-sheet__who"><b>{session.me.user.name || session.me.brand}</b><span>{session.me.user.email}</span></div>
				{/if}
				<div class="wz-sheet__tools">
					{#if sheet === 'notif' && session.me.unread}<button class="nt-mark" type="button" onclick={readAll}><Icon name="check" />{t('Mark All Read')}</button>{/if}
					<button class="wz-iconbtn" type="button" aria-label={t('Close')} onclick={closeSheets}><Icon name="x" /></button>
				</div>
			</div>
			{#if sheet === 'notif'}
				<div class="wz-sheet__body">
					{#each notifs ?? [] as n (n.id)}
						<a class="wz-notif" class:wz-notif--unread={!n.read_at} href="/notifications/{n.id}" onclick={closeSheets}><span class="wz-notif__dot"></span><div style="min-width: 0"><p class="wz-notif__t">{n.title_text}</p>{#if n.body_text}<p class="wz-notif__b">{n.body_text}</p>{/if}</div><span class="wz-notif__time">{dateTime(n.created_at).slice(0, 6)}</span></a>
					{:else}
						<p class="cap" style="padding: 16px 10px; text-align: center">{notifs ? t('No notifications yet') : '…'}</p>
					{/each}
				</div>
				<div class="wz-sheet__foot"><a class="wz-btn wz-btn--outline" href="{base}/notifications" onclick={closeSheets}>{t('View All')}</a></div>
			{:else}
				<nav class="wz-sheet__body">
					{#if sheet === 'account'}
						{@render accountItems()}
					{:else}
						{#each sections as sec, si (sec.name || si)}
							{#if sec.name}<p class="wz-sheet__sec">{sec.name}</p>{/if}
							{#each sec.items as item (item.href)}
								<a class="wz-sheet__item" href={item.href} data-sveltekit-reload={item.href.startsWith('/app') ? undefined : ''} aria-current={isActive(item.href) ? 'page' : undefined} onclick={closeSheets}><Icon name={item.icon} />{item.label}</a>
							{/each}
						{/each}
						<p class="wz-sheet__sec">{t('Account')}</p>
						{@render accountItems()}
					{/if}
				</nav>
			{/if}
		</div>
	</div>
{/if}

<div class="wz-root" style="min-height: 0; background: none" data-theme={theme}><LoginGate /></div>
