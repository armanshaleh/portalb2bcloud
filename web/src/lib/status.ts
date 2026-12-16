/** Badge tone + English label for each status, matching the current portal's colours. */
export type Tone = 'info' | 'success' | 'warning' | 'danger' | 'neutral' | 'violet' | 'teal';
import { label } from './format';

export const docStatus = (s: string): [Tone, string] => [
	['PAID', 'APPROVED', 'SENT'].includes(s) ? 'success' : s === 'PENDING_APPROVAL' ? 'warning' : ['REJECTED', 'CANCELLED'].includes(s) ? 'danger' : 'neutral',
	label(s)
];
export const serviceDocStatus = (s: string): [Tone, string] => [
	s === 'SIGNED' ? 'success' : s === 'APPROVED' ? 'info' : s === 'PENDING_APPROVAL' ? 'warning' : s === 'CANCELLED' ? 'danger' : 'neutral',
	({ DRAFT: 'To Complete', PENDING_APPROVAL: 'Pending Approval', APPROVED: 'Awaiting Signature', SIGNED: 'Signed', CANCELLED: 'Cancelled' } as Record<string, string>)[s] ?? label(s)
];
export const ticketStatus = (s: string): [Tone, string] => [['APPROVED', 'CLOSED'].includes(s) ? 'success' : s === 'REJECTED' ? 'danger' : 'warning', label(s)];
export const orderStatus = (s: string): [Tone, string] => [s === 'APPROVED' ? 'success' : s === 'REJECTED' ? 'danger' : 'warning', label(s)];
export const customerStatus = (s: string): [Tone, string] => [
	s === 'VERIFIED' ? 'success' : s === 'PENDING_VERIFICATION' ? 'warning' : ['SUSPENDED', 'REJECTED'].includes(s) ? 'danger' : 'neutral',
	({ VERIFIED: 'Verified', PENDING_VERIFICATION: 'Pending Verification', SUSPENDED: 'Suspended', REJECTED: 'Rejected' } as Record<string, string>)[s] ?? label(s)
];
export const monitorStatus = (s: string): [Tone, string] => [s === 'UP' ? 'success' : s === 'DOWN' ? 'danger' : s === 'PENDING' ? 'warning' : 'neutral', s === 'UP' ? 'Up' : s === 'DOWN' ? 'Down' : label(s)];
export const announcementBadge = (c: string): [Tone, string] => [
	c === 'INCIDENT' ? 'danger' : c === 'MAINTENANCE' ? 'warning' : c === 'NETWORK_UPGRADE' ? 'info' : 'success',
	({ MAINTENANCE: 'Scheduled Maintenance', NETWORK_UPGRADE: 'Network Upgrade', INCIDENT: 'Emergency Incident', GENERAL: 'General Info' } as Record<string, string>)[c] ?? label(c)
];
export const SERVICE_DOC_KIND: Record<string, string> = {
	FAB: 'Subscription form (FAB)', BA: 'Activation agreement (BA)', SPK: 'Work order (SPK)', BAA: 'Activation report (BAA)', BAST: 'Handover report (BAST)', PKS: 'Cooperation agreement (PKS)'
};
export const TICKET_CATEGORY: Record<string, string> = {
	GENERAL: 'General', TECHNICAL: 'Technical support', VISIT_DC: 'Visit Datacenter', GOODS_IN: 'Goods In', GOODS_OUT: 'Goods Out', REACTIVATION: 'Re-activation', BILLING: 'Billing'
};
