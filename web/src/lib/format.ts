import { currentLang } from './i18n.svelte';

const MONTHS: Record<string, string[]> = {
	en: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
	id: ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des']
};

/** "Rp 1.320.000", like the current portal. */
export function idr(n: number | null | undefined): string {
	const v = Math.round(n ?? 0);
	const s = Math.abs(v).toString().replace(/\B(?=(\d{3})+(?!\d))/g, '.');
	return `${v < 0 ? '-' : ''}Rp ${s}`;
}

/** "17 Dec 2026": a plain date stays as it is; a timestamp is read in Jakarta time. */
export function date(v: string | null | undefined): string {
	if (!v) return '—';
	let y: number, m: number, d: number;
	if (/^\d{4}-\d{2}-\d{2}$/.test(v)) [y, m, d] = v.split('-').map(Number), (m -= 1);
	else {
		const j = new Date(new Date(v).getTime() + 7 * 3600 * 1000);
		y = j.getUTCFullYear(); m = j.getUTCMonth(); d = j.getUTCDate();
	}
	return `${String(d).padStart(2, '0')} ${(MONTHS[currentLang()] || MONTHS.en)[m]} ${y}`;
}

/** "PENDING_APPROVAL" → "Pending Approval" (badges read in Title Case). */
export function label(s: string | null | undefined): string {
	return (s ?? '').toLowerCase().split(/[_\s]+/).filter(Boolean).map((w) => w[0].toUpperCase() + w.slice(1)).join(' ');
}

export function filesize(n: number): string {
	if (n < 1024) return `${n} B`;
	if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
	return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
export const ms = (n: number | null | undefined) => (n == null ? '—' : `${n.toFixed(1)} ms`);
export const pct = (n: number | null | undefined) => (n == null ? '—' : `${n.toFixed(n === 100 ? 0 : 2)}%`);

/** "17 Dec 2026 09:12" (Jakarta time). */
export function datetime(v: string | null | undefined): string {
	if (!v) return '—';
	const j = new Date(new Date(v).getTime() + 7 * 3600 * 1000);
	const p = (n: number) => String(n).padStart(2, '0');
	return `${date(v)} ${p(j.getUTCHours())}:${p(j.getUTCMinutes())}`;
}
