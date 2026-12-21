// Pelanggan dan Akun Staf adalah dua menu terpisah (kanvas); judul mengikuti ?tab=.
export function load({ url }: { url: URL }) {
	return url.searchParams.get('tab') === 'staff'
		? { title: 'Staff Accounts', subtitle: 'Internal team · levels · passwords' }
		: { title: 'Customers', subtitle: 'Customer archive & invitations' };
}
