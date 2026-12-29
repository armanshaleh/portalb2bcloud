/** Talks to the Rust backend. Reads use /api/v1/*; actions post to the existing form routes in JSON mode. */

import { offerUndo, type Undo } from './toast.svelte';
import { clearPageCache } from './page.svelte';

export type ActionResult = { ok: boolean; message?: string; redirect?: string; auth?: boolean; undo?: Undo | null; [k: string]: unknown };

const APP_HEADER = { 'x-wz-app': '1' };

/** The session is missing or has ended: the app shows the sign-in popup and waits (typed data stays on screen). */
export const gate = $state<{ open: boolean }>({ open: false });
let waiting: (() => void)[] = [];
export function signIn(): Promise<void> {
	gate.open = true;
	return new Promise((done) => waiting.push(done));
}
export function signedIn() {
	gate.open = false;
	const w = waiting;
	waiting = [];
	w.forEach((done) => done());
}
/** Maintenance mode was switched on: reload so the server shows its notice. */
function underMaintenance(res: Response) {
	const on = res.headers.has('x-wz-maintenance');
	if (on) location.reload();
	return on;
}

const needsSignIn = (x: { auth?: boolean; ok?: boolean; redirect?: string } | null) =>
	!!x && x.ok === false && (x.auth === true || !!x.redirect?.startsWith('/session-expired'));

/** GET JSON; without a session the sign-in popup opens and the request is repeated afterwards. */
export async function getJson<T>(url: string): Promise<T> {
	const res = await fetch(url, { headers: { ...APP_HEADER, accept: 'application/json' }, credentials: 'same-origin' });
	if (underMaintenance(res)) return new Promise<T>(() => {});
	const type = res.headers.get('content-type') || '';
	const data = type.includes('application/json') ? await res.json() : null;
	if (res.status === 401 || needsSignIn(data) || (res.redirected && res.url.includes('/auth'))) {
		await signIn();
		return getJson<T>(url);
	}
	if (res.status === 403) throw new Error('forbidden');
	if (!data) throw new Error(res.status === 404 ? 'not-found' : 'unavailable');
	if (!res.ok) throw new Error('unavailable');
	return data as T;
}

/** POST a form to an existing route; the backend answers `{ok, message}` instead of redirecting. */
export async function postForm(url: string, data: Record<string, string | string[] | boolean | undefined>): Promise<ActionResult> {
	const body = new URLSearchParams();
	for (const [k, v] of Object.entries(data)) {
		if (v === undefined) continue;
		if (Array.isArray(v)) v.forEach((x) => body.append(k, x));
		else body.append(k, String(v));
	}
	clearPageCache();
	try {
		const res = await fetch(url, {
			method: 'POST',
			headers: { ...APP_HEADER, 'content-type': 'application/x-www-form-urlencoded', accept: 'application/json' },
			body,
			credentials: 'same-origin'
		});
		if (underMaintenance(res)) return new Promise<ActionResult>(() => {});
		const type = res.headers.get('content-type') || '';
		if (!type.includes('application/json')) return { ok: false, message: res.status === 403 ? 'Not allowed.' : 'Something went wrong. Try again.' };
		const out = (await res.json()) as ActionResult;
		if (needsSignIn(out) && url !== '/auth' && url !== '/auth/2fa') {
			await signIn();
			return postForm(url, data);
		}
		if (out.ok && out.undo && out.message) offerUndo(out.message, out.undo);
		return out;
	} catch {
		return { ok: false, message: 'No connection. Check your network and try again.' };
	}
}

/** POST a multipart form (file uploads) to an existing route in JSON mode. */
export async function postMultipart(url: string, body: FormData): Promise<ActionResult> {
	clearPageCache();
	try {
		const res = await fetch(url, { method: 'POST', headers: { ...APP_HEADER, accept: 'application/json' }, body, credentials: 'same-origin' });
		if (underMaintenance(res)) return new Promise<ActionResult>(() => {});
		const type = res.headers.get('content-type') || '';
		if (!type.includes('application/json')) return { ok: false, message: res.status === 413 ? 'The file is too large.' : 'Something went wrong. Try again.' };
		const out = (await res.json()) as ActionResult;
		if (needsSignIn(out)) {
			await signIn();
			return postMultipart(url, body);
		}
		return out;
	} catch {
		return { ok: false, message: 'The server could not be reached. Try again in a moment.' };
	}
}
