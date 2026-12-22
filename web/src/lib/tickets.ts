import { t } from './i18n.svelte';
export const CATEGORY: Record<string, string> = { GENERAL: 'General', TECHNICAL: 'Technical Support', VISIT_DC: 'DC Visit', GOODS_IN: 'Goods In', GOODS_OUT: 'Goods Out', REACTIVATION: 'Re-activation', BILLING: 'Billing' };
export function ticketBadge(s: string): [string, string] {
	switch (s) {
		case 'OPEN': return ['warning', t('Open')];
		case 'IN_PROGRESS': return ['warning', t('In Progress')];
		case 'APPROVED': return ['success', t('Approved')];
		case 'CLOSED': return ['success', t('Closed')];
		case 'REJECTED': return ['danger', t('Rejected')];
		default: return ['neutral', s];
	}
}
export const PRIORITY: Record<string, string> = { LOW: 'Low', NORMAL: 'Normal', HIGH: 'High', URGENT: 'Urgent' };
