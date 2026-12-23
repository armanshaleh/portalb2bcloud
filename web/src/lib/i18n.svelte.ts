/** English is the source language; the Indonesian table comes from the backend (same file as the current app). */
let table = $state<Record<string, string>>({});
let lang = $state('en');

export async function loadI18n(language: string) {
	lang = language;
	document.documentElement.lang = language;
	if (language !== 'id') { table = {}; return; }
	try {
		const res = await fetch('/api/v1/i18n', { credentials: 'same-origin' });
		if (res.ok) table = await res.json();
	} catch { /* keep English */ }
}

export function t(s: string): string {
	return table[s] ?? s;
}

export function currentLang() {
	return lang;
}

const MONTHS: Record<string, string[]> = {
	en: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
	id: ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des']
};

/** "17 Dec 2026 00:40" in Jakarta time, like the current portal. */
export function dateTime(iso: string | null | undefined): string {
	if (!iso) return '—';
	const d = new Date(new Date(iso).getTime() + 7 * 3600 * 1000);
	const m = (MONTHS[lang] || MONTHS.en)[d.getUTCMonth()];
	const p = (n: number) => String(n).padStart(2, '0');
	return `${p(d.getUTCDate())} ${m} ${d.getUTCFullYear()} ${p(d.getUTCHours())}:${p(d.getUTCMinutes())}`;
}
