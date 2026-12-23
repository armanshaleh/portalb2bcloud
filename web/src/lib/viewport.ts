/**
 * Chrome di iPad/iPhone kadang tidak menghitung ulang lebar halaman setelah perangkat diputar, sehingga
 * tampilan desktop tetap dipakai saat vertikal. Mengubah meta viewport sebentar memaksanya menghitung ulang.
 */
export function refitOnRotate() {
	const meta = document.querySelector<HTMLMetaElement>('meta[name=viewport]');
	if (!meta) return;
	const content = meta.content;
	let timer: ReturnType<typeof setTimeout>;
	const refit = () => {
		clearTimeout(timer);
		meta.content = `${content}, maximum-scale=1`;
		timer = setTimeout(() => (meta.content = content), 300);
	};
	window.addEventListener('orientationchange', refit);
	screen.orientation?.addEventListener('change', refit);
	return () => {
		clearTimeout(timer);
		meta.content = content;
		window.removeEventListener('orientationchange', refit);
		screen.orientation?.removeEventListener('change', refit);
	};
}
