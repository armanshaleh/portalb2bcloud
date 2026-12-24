/** Badge tone + English label for each status, matching the current portal's colours. */
export type Tone = 'info' | 'success' | 'warning' | 'danger' | 'neutral' | 'violet' | 'teal';
import { t } from './i18n.svelte';

/** Like the current portal: translate the raw status ("PAID" → "LUNAS"), then show it in Title Case ("Lunas"). */
function L(key: string): string {
	return t(key)
		.toLowerCase()
		.split(/\s+/)
		.filter(Boolean)
		.map((w) => w[0].toUpperCase() + w.slice(1))
		.join(' ');
}
export const statusText = (s: string) => raw(s);
const raw = (s: string) => L(s.replace(/_/g, ' '));

export const docStatus = (s: string): [Tone, string] => [
	['PAID', 'APPROVED', 'SENT'].includes(s) ? 'success' : s === 'PENDING_APPROVAL' ? 'warning' : ['REJECTED', 'CANCELLED'].includes(s) ? 'danger' : 'neutral',
	raw(s)
];
export const serviceDocStatus = (s: string): [Tone, string] => [
	s === 'SIGNED' ? 'success' : s === 'APPROVED' ? 'info' : s === 'PENDING_APPROVAL' ? 'warning' : s === 'CANCELLED' ? 'danger' : 'neutral',
	L(({ DRAFT: 'To complete', PENDING_APPROVAL: 'Pending approval', APPROVED: 'Awaiting signature', SIGNED: 'Signed', CANCELLED: 'Cancelled' } as Record<string, string>)[s] ?? s.replace(/_/g, ' '))
];
export const ticketStatus = (s: string): [Tone, string] => [['APPROVED', 'CLOSED'].includes(s) ? 'success' : s === 'REJECTED' ? 'danger' : 'warning', raw(s)];
export const orderStatus = (s: string): [Tone, string] => [s === 'APPROVED' ? 'success' : s === 'REJECTED' ? 'danger' : 'warning', raw(s)];
export const customerStatus = (s: string): [Tone, string] => [
	s === 'VERIFIED' ? 'success' : s === 'PENDING_VERIFICATION' ? 'warning' : ['SUSPENDED', 'REJECTED'].includes(s) ? 'danger' : 'neutral',
	L(({ VERIFIED: 'Verified', PENDING_VERIFICATION: 'Pending verification', SUSPENDED: 'Suspended', REJECTED: 'Rejected' } as Record<string, string>)[s] ?? s.replace(/_/g, ' '))
];
export const monitorStatus = (s: string): [Tone, string] => [s === 'UP' ? 'success' : s === 'DOWN' ? 'danger' : s === 'PENDING' ? 'warning' : 'neutral', raw(s)];
export const announcementBadge = (c: string): [Tone, string] => [
	c === 'INCIDENT' ? 'danger' : c === 'MAINTENANCE' ? 'warning' : c === 'NETWORK_UPGRADE' ? 'info' : 'success',
	L(({ MAINTENANCE: 'Scheduled Maintenance', NETWORK_UPGRADE: 'Network Upgrade', INCIDENT: 'Emergency Incident', GENERAL: 'General Info' } as Record<string, string>)[c] ?? c.replace(/_/g, ' '))
];
export const SERVICE_DOC_KIND: Record<string, string> = {
	FAB: 'Subscription form (SOF)', BA: 'Order', SPK: 'Work order (SPK)', BAA: 'Activation report (SAC)', BAST: 'Handover report (SHC)', PKS: 'Master service agreement (MSA)', SPKM: 'Internet Partnership work order'
};
export const TICKET_CATEGORY: Record<string, string> = {
	GENERAL: 'General', TECHNICAL: 'Technical support', VISIT_DC: 'Visit Data Center', GOODS_IN: 'Goods In', GOODS_OUT: 'Goods Out', REACTIVATION: 'Re-activation', BILLING: 'Billing'
};
