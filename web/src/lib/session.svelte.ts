import { getJson } from './api.svelte';
import { loadI18n } from './i18n.svelte';

export type NavItem = { href: string; label: string; icon: string; section: string };
export type Me = {
	user: { id: string; email: string; name: string; level: string | null; divisions: string[]; is_superuser: boolean; is_staff: boolean };
	home: string;
	caps: Record<string, boolean>;
	lang: string;
	unread: number;
	nav: NavItem[];
	brand: string;
	asset_v: string;
	greeting: { kind: 'join' | 'first' | 'back'; login: number; name: string | null; position: string | null; verification: 'ADVANCED' | 'REVIEW' | null };
};

export const session = $state<{ me: Me | null; error: string | null }>({ me: null, error: null });

export async function loadSession() {
	try {
		const me = await getJson<Me>('/api/v1/me');
		await loadI18n(me.lang);
		session.me = me;
	} catch (e) {
		session.error = (e as Error).message;
	}
}
