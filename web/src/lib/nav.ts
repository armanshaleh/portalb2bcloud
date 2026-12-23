/**
 * Pindah halaman tanpa muat ulang: alamat lama (/backend/…, /user/…, /notifications/…) yang dipakai tautan dan jawaban
 * server dibuka langsung di aplikasi. Daftar halaman = `app_redirect` di src/routes/api_v1.rs.
 */
import { goto } from '$app/navigation';

const ID = '[0-9a-f-]{36}';
const MOVED = new RegExp(
	'^/(?:' +
		'user/(?:dashboard|services|billing|contracts|tickets|network|announcements|orders|verification)|user/tickets/new|notifications|account|' +
		'backend/(?:dashboard|sales|orders|products|tickets|monitors|announcements|spk|docs|billing|procurement|services|audit-logs|reports|contracts|settings|quote-terms)|' +
		'backend/procurement/vendors|backend/reports/costs|backend/(?:procurement|billing|products)/new|' +
		`backend/procurement/vendors/${ID}|backend/billing/${ID}/edit|` +
		`backend/(?:billing|services|spk|customers|docs|contracts|procurement|monitors|tickets|products)/${ID}|backend/sales/prospects/${ID}|` +
		`user/(?:services|billing|docs|tickets|contracts)/${ID}` +
		')$'
);
const NOTIF = new RegExp(`^/notifications/${ID}$`);

/** Buka `href` di dalam aplikasi bila bisa; `false` = biarkan browser yang memuat. */
export function openInApp(href: string): boolean {
	const u = new URL(href, location.href);
	if (u.origin !== location.origin) return false;
	if (NOTIF.test(u.pathname)) {
		// Server menandai sudah dibaca lalu mengalihkan; ikuti alamat akhirnya.
		fetch(u.pathname, { credentials: 'same-origin' })
			.then((r) => {
				const to = new URL(r.url);
				if (to.pathname.startsWith('/app/')) goto(to.pathname + to.search);
				else location.assign(u.pathname);
			})
			.catch(() => location.assign(u.pathname));
		return true;
	}
	const path = u.pathname.startsWith('/app/') ? u.pathname : MOVED.test(u.pathname) ? `/app${u.pathname}` : '';
	if (!path) return false;
	goto(path + u.search + u.hash);
	return true;
}

/** Tangkap klik tautan lama sebelum browser memuat ulang halaman. */
export function onLinkClick(e: MouseEvent) {
	if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
	const a = (e.target as Element).closest?.('a[href]') as HTMLAnchorElement | null;
	if (!a || a.target || a.hasAttribute('download')) return;
	const u = new URL(a.href);
	if (u.origin !== location.origin || !(MOVED.test(u.pathname) || NOTIF.test(u.pathname))) return;
	e.preventDefault();
	openInApp(a.href);
}
