/** Lencana status & label halaman staf (sama dengan makro wz.html). */
import { label } from './format';
import { goto } from '$app/navigation';

export type B = [string, string];
export function docStatus(s: string): B {
	const ok = ['PAID', 'APPROVED', 'SENT', 'SIGNED', 'DONE', 'ACTIVE', 'VERIFIED', 'CLOSED'];
	const warn = ['PENDING_APPROVAL', 'PENDING', 'OPEN', 'IN_PROGRESS', 'ASSIGNED', 'ON_THE_WAY', 'ON_SITE', 'QUEUED'];
	const bad = ['REJECTED', 'CANCELLED', 'SUSPENDED', 'FAILED', 'OVERDUE', 'TERMINATED'];
	return [ok.includes(s) ? 'success' : warn.includes(s) ? 'warning' : bad.includes(s) ? 'danger' : 'neutral', label(s)];
}
export function prospectStatus(s: string): B {
	return [s === 'CONVERTED' ? 'success' : s === 'INVITED' ? 'info' : s === 'LOST' ? 'neutral' : 'warning', ({ OPEN: 'Active', INVITED: 'Invited', CONVERTED: 'Converted', LOST: 'Lost' } as Record<string, string>)[s] ?? s];
}
export function poStatus(s: string): B {
	const l: Record<string, string> = { DRAFT: 'Draft', PENDING_APPROVAL: 'Pending approval', APPROVED: 'Approved', SENT: 'Sent to vendor', CONFIRMED: 'Confirmed by vendor', RECEIVED: 'Received', BILLED: 'Invoiced by vendor', PAID: 'Paid', CANCELLED: 'Cancelled' };
	return [s === 'PAID' ? 'success' : ['SENT', 'CONFIRMED', 'RECEIVED', 'APPROVED'].includes(s) ? 'info' : ['PENDING_APPROVAL', 'BILLED'].includes(s) ? 'warning' : s === 'CANCELLED' ? 'danger' : 'neutral', l[s] ?? s];
}
export function spkStatus(s: string): B {
	const l: Record<string, string> = { ASSIGNED: 'Assigned', ON_THE_WAY: 'On the way', ON_SITE: 'On site', DONE: 'Done', CANCELLED: 'Cancelled' };
	return [s === 'DONE' ? 'success' : s === 'ON_SITE' ? 'info' : s === 'ON_THE_WAY' ? 'warning' : s === 'CANCELLED' ? 'danger' : 'neutral', l[s] ?? s];
}
export function orderStatus(s: string): B {
	return [s === 'APPROVED' ? 'success' : s === 'REJECTED' ? 'danger' : 'warning', label(s)];
}
/** Ikuti alamat tujuan dari server: halaman /app dalam aplikasi, lainnya muat penuh (server mengalihkan bila sudah pindah). */
export function follow(url: string | undefined | null) {
	if (!url) return;
	if (url.startsWith('/app/')) goto(url);
	else location.assign(url);
}
