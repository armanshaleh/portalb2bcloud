import { t } from './i18n.svelte';

export const LINE: Record<string, string> = { CLOUD: 'Wise Cloud', NETWORK: 'Wise Network', MANAGED: 'Wise Managed' };
export const CYCLE: Record<string, string> = { MONTHLY: 'monthly', QUARTERLY: 'quarterly', ANNUALLY: 'yearly' };
export const CYCLE_TITLE: Record<string, string> = { MONTHLY: 'Monthly', QUARTERLY: 'Quarterly', ANNUALLY: 'Yearly' };
export const CYCLE_PER: Record<string, string> = { MONTHLY: 'month', QUARTERLY: 'quarter', ANNUALLY: 'year' };

/** Lencana status layanan (kanvas): Uji Coba (info), Aktif (success), Ditangguhkan (warning), Menunggu Aktivasi, Dihentikan. */
export function serviceBadgeKey(status: string, trial: boolean): [string, string] {
	if (trial && status === 'ACTIVE') return ['info', 'Trial'];
	if (status === 'ACTIVE') return ['success', 'Active'];
	if (status === 'SUSPENDED') return ['warning', 'Suspended'];
	if (status === 'PENDING_ACTIVATION') return ['neutral', 'Pending activation'];
	return ['neutral', 'Terminated'];
}
export function serviceBadge(status: string, trial: boolean): [string, string] {
	const [tone, k] = serviceBadgeKey(status, trial);
	return [tone, t(k)];
}

/** Hari uji coba ke-n dari total (tanggal ISO); null bila bukan masa uji coba. */
export function trialDay(activated: string | null, until: string | null, today: string): [number, number] | null {
	if (!activated || !until || until < today) return null;
	const a = Date.parse(activated.slice(0, 10)), u = Date.parse(until), n = Date.parse(today);
	const total = Math.round((u - a) / 864e5);
	if (total <= 0) return null;
	return [Math.min(total, Math.max(1, Math.round((n - a) / 864e5) + 1)), total];
}
