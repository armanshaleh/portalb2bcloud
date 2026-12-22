export type Undo = { action: string; fields: Record<string, string> };
export type Toast = { id: number; kind: 'success' | 'error'; text: string; undo?: Undo };

let seq = 0;
export const toasts = $state<Toast[]>([]);
/** Undo actions from the last responses, attached to the toast that shows the same message. */
const offers = new Map<string, Undo>();

export function offerUndo(text: string, undo: Undo) {
	offers.set(text, undo);
}

export function toast(text: string, kind: 'success' | 'error' = 'success') {
	const id = ++seq;
	const undo = kind === 'success' ? offers.get(text) : undefined;
	offers.delete(text);
	toasts.push({ id, kind, text, undo });
	setTimeout(() => dismiss(id), undo ? 10000 : kind === 'error' ? 6000 : 4000);
}

export function dismiss(id: number) {
	const i = toasts.findIndex((x) => x.id === id);
	if (i >= 0) toasts.splice(i, 1);
}
