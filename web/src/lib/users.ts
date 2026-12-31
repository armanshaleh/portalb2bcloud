export type StaffRow = {
	id: string; email: string; full_name: string; roles: string[]; staff_level: string | null; divisions: string[];
	disabled: boolean; totp: boolean; last_sign_in_at: string | null;
	employee_code: string | null; phone: string | null;
};
export type CustomerRow = {
	id: string; user_id: string; customer_code: string; name: string; verified_email: string; status: string;
	archived_at: string | null; last_sign_in_at: string | null;
	verification_level: 'NONE' | 'BASIC' | 'ADVANCED' | null; advanced_pending: boolean;
	customer_type: string; verified_at: string | null; active_services: number;
};
export type InvitationRow = { id: string; email: string; customer_type: string; display_name: string; state: string; created_at: string; earlier: number };
export type UsersPayload = {
	can_assign: boolean;
	managers: { id: string; name: string }[];
	can: { staff: boolean; customers: boolean; superuser: boolean };
	me: string;
	view: string;
	staff: StaffRow[];
	customers: CustomerRow[];
	active_customers: CustomerRow[] | null;
	archived_count: number;
	invitations: InvitationRow[];
	levels: { code: string; label: string }[];
	grantable: string[];
	divisions: { code: string; label: string }[];
	suggested_password: string;
};

export const LEVEL_SHORT: Record<string, string> = { ADMINISTRATOR: 'Administrator', CLEVEL: 'C Level', MANAGER: 'Manager', STAFF: 'Staff', INVESTOR: 'Investor' };
export const DIVISION_SHORT: Record<string, string> = { SALES: 'Sales', FINANCE: 'Finance/Admin', NOC: 'NOC/Engineering', PROCUREMENT: 'Procurement', LEGAL: 'Legal' };
export const DIVISION_TONE: Record<string, 'success' | 'violet' | 'teal' | 'neutral' | 'warning'> = { SALES: 'success', FINANCE: 'violet', NOC: 'teal', PROCUREMENT: 'warning', LEGAL: 'neutral' };
export const needsDivisions = (level: string) => level === 'MANAGER' || level === 'STAFF';
