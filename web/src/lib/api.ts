/** Talks to the Rust backend. Reads use /api/v1/*; actions post to the existing form routes in JSON mode. */

import { offerUndo, type Undo } from './toast.svelte';

export type ActionResult = { ok: boolean; message?: string; redirect?: string; auth?: boolean; undo?: Undo | null; [k: string]: unknown };

const APP_HEADER = { 'x-wz-app': '1' };

function toSignIn() {
	location.href = '/auth?next=' + encodeURIComponent(location.pathname + location.search);
}

/** GET JSON; a missing session or a page that is not JSON sends the user to the sign-in page. */
export async function getJson<T>(url: string): Promise<T> {
	const res = await fetch(url, { headers: { ...APP_HEADER, accept: 'application/json' }, credentials: 'same-origin' });
	const type = res.headers.get('content-type') || '';
	if (res.redirected || !type.includes('application/json')) {
		if (res.url.includes('/auth') || res.status === 401) toSignIn();
		throw new Error(res.status === 404 ? 'not-found' : 'unavailable');
	}
	if (!res.ok) throw new Error('unavailable');
	return res.json() as Promise<T>;
}

/** POST a form to an existing route; the backend answers `{ok, message}` instead of redirecting. */
export async function postForm(url: string, data: Record<string, string | string[] | boolean | undefined>): Promise<ActionResult> {
	const body = new URLSearchParams();
	for (const [k, v] of Object.entries(data)) {
		if (v === undefined) continue;
		if (Array.isArray(v)) v.forEach((x) => body.append(k, x));
		else body.append(k, String(v));
	}
	try {
		const res = await fetch(url, {
			method: 'POST',
			headers: { ...APP_HEADER, 'content-type': 'application/x-www-form-urlencoded', accept: 'application/json' },
			body,
			credentials: 'same-origin'
		});
		const type = res.headers.get('content-type') || '';
		if (!type.includes('application/json')) return { ok: false, message: res.status === 403 ? 'Not allowed.' : 'Something went wrong. Try again.' };
		const out = (await res.json()) as ActionResult;
		if (out.auth) toSignIn();
		if (out.ok && out.undo && out.message) offerUndo(out.message, out.undo);
		return out;
	} catch {
		return { ok: false, message: 'No connection. Check your network and try again.' };
	}
}

/** POST a multipart form (file uploads) to an existing route in JSON mode. */
export async function postMultipart(url: string, body: FormData): Promise<ActionResult> {
	try {
		const res = await fetch(url, { method: 'POST', headers: { ...APP_HEADER, accept: 'application/json' }, body, credentials: 'same-origin' });
		const type = res.headers.get('content-type') || '';
		if (!type.includes('application/json')) return { ok: false, message: res.status === 413 ? 'The file is too large.' : 'Something went wrong. Try again.' };
		return (await res.json()) as ActionResult;
	} catch {
		return { ok: false, message: 'The server could not be reached. Try again in a moment.' };
	}
}
