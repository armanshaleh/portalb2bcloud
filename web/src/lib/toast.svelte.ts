export type Toast = { id: number; kind: 'success' | 'error'; text: string };

let seq = 0;
export const toasts = $state<Toast[]>([]);

export function toast(text: string, kind: 'success' | 'error' = 'success') {
	const id = ++seq;
	toasts.push({ id, kind, text });
	setTimeout(() => dismiss(id), kind === 'error' ? 6000 : 4000);
}

export function dismiss(id: number) {
	const i = toasts.findIndex((x) => x.id === id);
	if (i >= 0) toasts.splice(i, 1);
}
