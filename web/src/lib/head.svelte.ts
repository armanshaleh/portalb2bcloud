/** Header halaman detail (kanvas): tombol kembali, judul + lencana, subjudul (opsional nominal tebal), aksi ikon (Unduh/Cetak). */
export type HeadAct = { href: string; icon: string; label: string };
/** Tombol teks di kanan header (mis. "Buka Pelanggan"); `primary` untuk aksi utama, `reload` untuk halaman lama. */
export type HeadBtn = { href: string; icon: string; label: string; primary?: boolean; reload?: boolean };
type Head = {
	title: string; sub: string; back: string; mobileTitle: string;
	badges: { tone: string; text: string }[]; money: { v: number; suffix: string } | null; acts: HeadAct[]; btns: HeadBtn[];
};
export const head: Head = $state({ title: '', sub: '', back: '', mobileTitle: '', badges: [], money: null, acts: [], btns: [] });
export function setHead(title: string, sub = '', more: Partial<Head> = {}) {
	Object.assign(head, { title, sub, back: '', mobileTitle: '', badges: [], money: null, acts: [], btns: [] }, more);
}
