import { getJson } from './api.svelte';
import { session } from './session.svelte';

/** The page data on screen, so an action from outside the page (Urungkan) can refresh it. */
let current: { load(silent?: boolean): Promise<void> } | null = null;
export const reloadPage = () => current?.load(true);

/** Loads a portal page's data as JSON (`{page, unread}`) from its usual address. */
export class PageData<T> {
	data = $state<T | null>(null);
	loading = $state(true);
	failed = $state(false);
	constructor(private url: () => string) {}
	async load(silent = false) {
		current = this;
		if (!silent) this.loading = true;
		this.failed = false;
		try {
			const res = await getJson<{ page: T; unread: number }>(this.url());
			this.data = res.page;
			if (session.me) session.me.unread = res.unread;
		} catch {
			this.failed = true;
		} finally {
			this.loading = false;
		}
	}
}
