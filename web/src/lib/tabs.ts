/** Tab yang sedang dibuka disimpan di alamat sebagai `?tab=nama-inggris`, supaya bertahan saat dimuat ulang atau dibagikan. */
import { goto } from '$app/navigation';

export const slug = (key: string) => key.toLowerCase().replace(/_/g, '-');

/** Nama di alamat bila berbeda dari kunci tab (mengikuti label Inggris), mis. CONVERTED → onboarded. */
export type Names = Record<string, string>;
export const nameOf = (key: string, names: Names = {}) => names[key] ?? slug(key);

/** Kunci tab dari alamat; nama lama dan `?status=` tetap terbaca. */
export function tabFrom(url: URL, keys: readonly string[], fallback: string, names: Names = {}): string {
	const raw = slug(url.searchParams.get('tab') ?? url.searchParams.get('status') ?? '');
	return keys.find((k) => nameOf(k, names) === raw || slug(k) === raw) ?? fallback;
}

export function keepTab(key: string, names: Names = {}) {
	const u = new URL(location.href);
	u.searchParams.delete('status');
	if (key) u.searchParams.set('tab', nameOf(key, names));
	else u.searchParams.delete('tab');
	goto(u.pathname + u.search, { replaceState: true, keepFocus: true, noScroll: true });
}
