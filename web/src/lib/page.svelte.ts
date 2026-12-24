import { base } from '$app/paths';
import { getJson } from './api.svelte';
import { session } from './session.svelte';

/** The page data on screen, so an action from outside the page (Urungkan) can refresh it. */
let current: { load(silent?: boolean): Promise<void> } | null = null;
export const reloadPage = () => current?.load(true);

/**
 * Daftar yang pernah dibuka ditampilkan langsung dari simpanan lalu diperbarui diam-diam, supaya pindah menu/tab tidak
 * berkedip. Hanya halaman daftar (formulir tidak boleh terisi data lama); dikosongkan setiap ada perubahan data.
 */
const LIST = /^\/(?:(?:backend|user)\/(?:dashboard|sales|orders|billing|docs|services|spk|tickets|procurement|monitors|announcements|audit-logs|reports(?:\/costs)?|contracts|network)|notifications)(?:\?|$)/;
const cache = new Map<string, unknown>();
export const clearPageCache = () => cache.clear();

/** Ambil lebih dulu daftar tab lain supaya pindah tab langsung tampil. */
export const peek = <T>(url: string) => cache.get(url) as T | undefined;
export async function prefetch(url: string) {
	if (cache.has(url) || !LIST.test(url)) return;
	try {
		const res = await getJson<{ page?: unknown }>(url);
		if (res.page !== undefined) cache.set(url, res.page);
	} catch { /* diambil lagi saat tabnya dibuka */ }
}

/** Halaman terakhir ditolak karena level akun (403): kartu "gagal dimuat" berganti jadi "tidak punya akses". */
export const access = $state({ denied: false });

/** Loads a portal page's data as JSON (`{page, unread}`) from its usual address. */
export class PageData<T> {
	data = $state<T | null>(null);
	loading = $state(true);
	failed = $state(false);
	private seq = 0;
	constructor(private url: () => string) {}
	async load(silent = false) {
		current = this;
		const url = this.url();
		const seq = ++this.seq;
		const kept = cache.get(url) as T | undefined;
		if (kept !== undefined) this.data = kept;
		if (!silent) this.loading = this.data === null;
		this.failed = false;
		access.denied = false;
		try {
			const res = await getJson<{ page?: T; unread: number; redirect?: string }>(url);
			if (seq !== this.seq) return; // tab sudah diganti lagi
			if (res.page === undefined) {
				// Server menolak halaman ini (mis. pelanggan membuka halaman staf): muat penuh halaman tujuan supaya menu ikut akun yang aktif.
				const to = res.redirect;
				if (to && /^\/(user|backend)\//.test(to) && base + to.split('?')[0] !== location.pathname) return location.replace(base + to);
				throw new Error('unavailable');
			}
			this.data = res.page;
			if (LIST.test(url)) cache.set(url, res.page);
			if (session.me) session.me.unread = res.unread;
		} catch (e) {
			if (seq === this.seq) {
				access.denied = e instanceof Error && e.message === 'forbidden';
				this.failed = true;
			}
		} finally {
			if (seq === this.seq) this.loading = false;
		}
	}
}
