import { t } from './i18n.svelte';

export const DOC_KIND: Record<string, string> = {
	FAB: 'Subscription Form (SOF)', BAA: 'Service Activation Certificate (SAC)', BAST: 'Service Handover Certificate (SHC)', PKS: 'Master Service Agreement (MSA)', SPKM: 'Internet Partnership Work Order', BA: 'Order'
};
export const DOC_TITLE: Record<string, string> = { FAB: 'SUBSCRIPTION FORM', BAA: 'SERVICE ACTIVATION CERTIFICATE', BAST: 'SERVICE HANDOVER CERTIFICATE', SPKM: 'INTERNET PARTNERSHIP WORK ORDER', PKS: 'MASTER SERVICE AGREEMENT', BA: 'BERITA ACARA' };

/** Lencana dokumen layanan untuk pelanggan (kanvas c-contracts): bisa dua lencana (status + "Perlu Tindakan"). */
export function docBadges(doc: { doc_kind: string; status: string }): [string, string][] {
	switch (doc.status) {
		case 'SIGNED': return [['success', t('Already Signed')]];
		case 'APPROVED': return [['info', t('Awaiting Signature')], ['warning', t('Action Needed')]];
		case 'PENDING_APPROVAL': return [['warning', t('Pending Approval')]];
		case 'CANCELLED': return [['danger', t('Cancelled')]];
		default: return doc.doc_kind === 'FAB' ? [['neutral', t('To Complete')], ['warning', t('Action Needed')]] : [['neutral', t('Draft')]];
	}
}
