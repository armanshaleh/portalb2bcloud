/** Tab yang sedang dibuka disimpan di alamat sebagai `?tab=nama-inggris`, supaya bertahan saat dimuat ulang atau dibagikan. */
import { goto } from '$app/navigation';

export const slug = (key: string) => key.toLowerCase().replace(/_/g, '-');

/** Kunci tab dari alamat; tautan lama `?status=` tetap terbaca. */
export function tabFrom(url: URL, keys: readonly string[], fallback: string): string {
	const raw = slug(url.searchParams.get('tab') ?? url.searchParams.get('status') ?? '');
	return keys.find((k) => slug(k) === raw) ?? fallback;
}

export function keepTab(key: string) {
	const u = new URL(location.href);
	u.searchParams.delete('status');
	if (key) u.searchParams.set('tab', slug(key));
	else u.searchParams.delete('tab');
	goto(u.pathname + u.search, { replaceState: true, keepFocus: true, noScroll: true });
}
