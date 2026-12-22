export type DocLine = { kind: string; desc: string; qty: string; price: string };
export const isKso = (line: string, docType: string, lines: DocLine[]) => line === 'NETWORK' && docType === 'QUO' && lines.some((l) => /\bkso\b|kerja sama operasi/i.test(l.desc));
