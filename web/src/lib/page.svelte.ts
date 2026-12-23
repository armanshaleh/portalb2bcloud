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
		try {
			const res = await getJson<{ page: T; unread: number }>(url);
			if (seq !== this.seq) return; // tab sudah diganti lagi
			this.data = res.page;
			if (LIST.test(url)) cache.set(url, res.page);
			if (session.me) session.me.unread = res.unread;
		} catch {
			if (seq === this.seq) this.failed = true;
		} finally {
			if (seq === this.seq) this.loading = false;
		}
	}
}
