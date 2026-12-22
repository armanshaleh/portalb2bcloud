import { t } from './i18n.svelte';

/** Lencana dokumen tagihan di portal pelanggan (kanvas c-billing / c-invoice / c-sph). */
export function billBadge(doc: { doc_type: string; status: string; accepted_at?: string | null; due_date?: string | null }, today = ''): [string, string] {
	if (doc.doc_type === 'QUO') {
		if (doc.accepted_at) return ['success', t('Accepted')];
		if (doc.status === 'CANCELLED') return ['danger', t('Cancelled')];
		return ['warning', t('Awaiting Your Approval')];
	}
	if (doc.status === 'PAID') return ['success', t('Paid')];
	if (doc.status === 'CANCELLED') return ['danger', t('Cancelled')];
	if (today && doc.due_date && doc.due_date < today) return ['danger', t('Overdue')];
	return ['success', t('Sent')];
}
export const KIND: Record<string, string> = { MRC: 'MRC', OTC: 'OTC', JASA: 'Service Fee', PERANGKAT: 'Device', OTHER: 'Other' };
export const todayWib = () => new Date(Date.now() + 7 * 3600e3).toISOString().slice(0, 10);
