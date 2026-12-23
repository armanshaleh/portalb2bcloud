/** Menandai area ber-scroll supaya tepi yang masih menyimpan isi diberi bayangan (app-shell.css). */
const AREAS = '.wz-list, .wz-sheet__body, .wz-app-nav, .wz-dialog__body, .wz-tabs, .wz-table-wrap, dialog .overflow-y-auto, .wz-scroll';
const SIZE = 30;

function paint(el: HTMLElement) {
	const y = el.scrollHeight - el.clientHeight;
	const x = el.scrollWidth - el.clientWidth;
	const style = getComputedStyle(el);
	const scrolls = (v: string) => v === 'auto' || v === 'scroll';
	const horizontal = style.flexDirection.startsWith('row') && style.display.includes('flex');
	const gap = style.display.includes('flex') || style.display.includes('grid') ? parseFloat(horizontal ? style.columnGap : style.rowGap) || 0 : 0;
	el.style.setProperty('--gap', `${gap}px`);
	const set = (name: string, px: number) => el.style.setProperty(name, `${Math.max(0, Math.min(SIZE, px))}px`);
	if (y > 1 && scrolls(style.overflowY)) {
		set('--ft', el.scrollTop);
		set('--fb', y - el.scrollTop);
		el.dataset.fade = 'y';
	} else if (x > 1 && scrolls(style.overflowX)) {
		set('--fl', el.scrollLeft);
		set('--fr', x - el.scrollLeft);
		el.dataset.fade = 'x';
	} else delete el.dataset.fade;
}

export function watchScrollFade() {
	let frame = 0;
	const all = () => {
		frame = 0;
		document.querySelectorAll<HTMLElement>(AREAS).forEach(paint);
		const root = document.documentElement;
		root.toggleAttribute('data-scrolled', window.scrollY > 4);
		root.toggleAttribute('data-more', window.scrollY + window.innerHeight < root.scrollHeight - 4);
	};
	const soon = () => { frame ||= requestAnimationFrame(all); };
	const changes = new MutationObserver(soon);
	changes.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['open', 'class'] });
	document.addEventListener('scroll', soon, true);
	window.addEventListener('resize', soon);
	soon();
	return () => {
		changes.disconnect();
		document.removeEventListener('scroll', soon, true);
		window.removeEventListener('resize', soon);
		cancelAnimationFrame(frame);
	};
}
