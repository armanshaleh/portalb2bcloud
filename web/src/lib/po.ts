/** Data form PO (baris item jadi field berulang, sama dengan form lama). */
export type PoLine = { class: string; kind: string; desc: string; qty: string; unit: string; price: string; monthly: string };
export const PO_KEYS = ['vendor_id', 'attn', 'service_line', 'delivery_date', 'delivery_location', 'subscription_months', 'payment_terms', 'with_vat', 'quotation_id', 'service_id', 'notes'] as const;
export function poBody(f: Record<string, string>, lines: PoLine[], submit: boolean): Record<string, string | string[] | undefined> {
	const b: Record<string, string | string[] | undefined> = {};
	for (const k of PO_KEYS) b[k] = k === 'with_vat' ? (f.with_vat === '1' ? '1' : undefined) : f[k] ?? '';
	for (const k of ['class', 'kind', 'desc', 'qty', 'unit', 'price', 'monthly'] as const) b[k] = lines.map((l) => l[k]);
	if (submit) b.submit = '1';
	return b;
}
