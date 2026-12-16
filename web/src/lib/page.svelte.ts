import { getJson } from './api';
import { session } from './session.svelte';

/** Loads a portal page's data as JSON (`{page, unread}`) from its usual address. */
export class PageData<T> {
	data = $state<T | null>(null);
	loading = $state(true);
	failed = $state(false);
	constructor(private url: () => string) {}
	async load(silent = false) {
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
