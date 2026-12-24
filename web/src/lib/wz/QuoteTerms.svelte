<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Editor S&K Penawaran (board kanvas settings-sk), dipakai tab Pengaturan dan halaman /backend/quote-terms (C Level)
	 * Desktop: skp-g 2 kolom: kiri daftar template per lini (+ Tambah Template), kanan editor. Tablet/HP: daftar jadi dua select
	 *   (Lini Layanan + Template). Editor: lini kecil · nama template · terakhir diubah; Pratinjau Penawaran (PDF tab baru),
	 *   Kembalikan bawaan / Hapus (template tambahan); Nama Template; banner; poin bernomor dengan pegangan seret (juga Alt+↑/↓);
	 *   Tambah Poin; kaki wz-foot (Terakhir Diubah + Simpan Pengaturan). Poin panjang = textarea membungkus.
	 */
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';

	export type Tpl = { key: string; line: string; name: string; builtin: boolean; custom: boolean; count: number; points: string[]; updated_at: string | null; updated_by: string | null; categories: string[] };
	let { templates, back, onchanged }: { templates: Tpl[]; back: string; onchanged: () => void } = $props();
	const LINES: [string, string][] = [['CLOUD', 'Wise Cloud'], ['NETWORK', 'Wise Network'], ['MANAGED', 'Wise Managed']];
	const lineName = (l: string) => LINES.find((x) => x[0] === l)?.[1] ?? l;
	const nameOf = (q: Tpl) => (q.builtin ? t(q.name) : q.name);

	let key = $state(new URLSearchParams(typeof location === 'undefined' ? '' : location.search).get('sk') ?? 'CLOUD');
	const cur = $derived(templates.find((q) => q.key === key) ?? templates[0]);
	let pts = $state<{ id: number; text: string }[]>([]);
	let name = $state('');
	let seq = 0;
	let loadedFor = '';
	function reset() {
		if (!cur) return;
		pts = cur.points.map((p) => ({ id: ++seq, text: p }));
		name = cur.name;
	}
	$effect(() => {
		if (cur && loadedFor !== `${cur.key}:${cur.updated_at}:${cur.count}`) { loadedFor = `${cur.key}:${cur.updated_at}:${cur.count}`; reset(); }
	});
	const line = $derived(cur?.line ?? 'CLOUD');
	function pickLine(l: string) { const first = templates.find((q) => q.line === l); if (first) key = first.key; }

	let busy = $state(false);
	async function save(extra: Record<string, string> = {}) {
		if (!cur) return;
		busy = true;
		const res = await postForm(`/backend/quote-terms/${cur.key}`, { back, line: cur.line, point: pts.map((p) => p.text), ...(cur.builtin ? {} : { name }), ...extra });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { loadedFor = ''; onchanged(); }
	}
	let resetOpen = $state(false);
	let delOpen = $state(false);
	async function del() {
		if (!cur) return;
		busy = true;
		const res = await postForm(`/backend/quote-terms/${cur.key}/delete`, { back });
		busy = false;
		delOpen = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { key = templates.find((q) => q.line === cur.line && q.builtin)?.key ?? 'CLOUD'; onchanged(); }
	}
	let addFor = $state('');
	let addName = $state('');
	let addOpen = $state(false);
	$effect(() => { addOpen = !!addFor; });
	async function addTpl() {
		busy = true;
		const res = await postForm('/backend/quote-terms/new', { line: addFor, name: addName, back });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) {
			const m = /[?&]sk=([^&#]+)/.exec(res.redirect ?? '');
			if (m) key = decodeURIComponent(m[1]);
			addFor = '';
			addName = '';
			onchanged();
		}
	}

	let dragFrom = -1;
	function move(from: number, to: number) {
		if (to < 0 || to >= pts.length || from === to) return;
		const a = [...pts];
		const [x] = a.splice(from, 1);
		a.splice(to, 0, x);
		pts = a;
	}
	let previewForm: HTMLFormElement | undefined = $state();
</script>

<div class="skp-g">
	<nav class="skp-nav" aria-label={t('Quotation Terms')}>
		{#each LINES as [l, ln] (l)}
			<div class="skp-grp">
				<span class="wz-label">{ln}</span>
				{#each templates.filter((q) => q.line === l) as q (q.key)}
					<a href="#terms" aria-current={q.key === key ? 'page' : undefined} onclick={(e) => { e.preventDefault(); key = q.key; }}><span>{nameOf(q)}</span><span class="cap">{q.count} {t('points')}</span></a>
				{/each}
				<div class="skp-add"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (addFor = l)}><Icon name="plus" class="wz-icon" />{t('Template')}</button></div>
			</div>
		{/each}
	</nav>
	{#if cur}
		<div class="stack">
			<div class="skp-sel"><div class="f2">
				<label class="wz-field"><span class="wz-label">{t('Service Line')}</span><select class="wz-input" value={line} onchange={(e) => pickLine((e.currentTarget as HTMLSelectElement).value)}>{#each LINES as [l, ln] (l)}<option value={l}>{ln}</option>{/each}</select></label>
				<label class="wz-field"><span class="wz-label">{t('Template')}</span><select class="wz-input" value={key} onchange={(e) => { const v = (e.currentTarget as HTMLSelectElement).value; if (v === '__add') { addFor = line; (e.currentTarget as HTMLSelectElement).value = key; } else key = v; }}>{#each templates.filter((q) => q.line === line) as q (q.key)}<option value={q.key}>{nameOf(q)} ({q.count} {t('points')})</option>{/each}<option value="__add">+ {t('Template')}</option></select></label>
			</div></div>
			<div class="skp-h">
				<div style="min-width: 0"><p class="cap" style="margin: 0">{lineName(cur.line)}</p><h3>{nameOf(cur)}</h3>
					<p class="cap">{#if cur.custom && cur.updated_at}{t('Last changed')}{cur.updated_by ? ` ${t('by')} ${cur.updated_by}` : ''} · {datetime(cur.updated_at)}{:else}{t('Default terms (not edited yet)')}{/if}</p></div>
				<div class="row">
					<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => previewForm?.submit()}><Icon name="eye" class="wz-icon" />{t('Preview Quotation')}</button>
					{#if cur.builtin && cur.custom}<button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => (resetOpen = true)}><Icon name="arrow-back-up" class="wz-icon" />{t('Restore default')}</button>{/if}
					{#if !cur.builtin}<button class="wz-iconbtn" type="button" aria-label={t('Delete template')} style="color: var(--danger)" onclick={() => (delOpen = true)}><Icon name="trash" class="wz-icon" /></button>{/if}
				</div>
			</div>
			{#if !cur.builtin}<label class="wz-field"><span class="wz-label">{t('Template Name')}</span><input placeholder="John Doe" class="wz-input" bind:value={name} minlength="2" maxlength="60" required /><p class="wz-hint">{t('Appears as an S&K template choice in the category form of this line.')}</p></label>{/if}
			<p class="cap" style="margin: 0">{t('Used by categories')}: {cur.categories.length ? cur.categories.join(', ') : '—'}</p>
			<WzBanner tone="info" icon="info-circle">{t('Only C Level and the Director can see and change these templates. Drag the handle to reorder points. Changes apply to new quotations; accepted quotations keep the terms they were accepted with, and every change is recorded in the Audit Log.')}</WzBanner>
			<ol class="skp-l">
				{#each pts as p, i (p.id)}
					<li class="skp-r" ondragover={(e) => e.preventDefault()} ondrop={(e) => { e.preventDefault(); move(dragFrom, i); dragFrom = -1; }}>
						<span class="skp-drag" draggable="true" role="button" tabindex="0" title={t('Drag to reorder')} aria-label="{t('Drag to reorder')} {i + 1}"
							ondragstart={(e) => { dragFrom = i; e.dataTransfer?.setData('text/plain', String(i)); }}
							onkeydown={(e) => { if (e.key === 'ArrowUp') { e.preventDefault(); move(i, i - 1); } else if (e.key === 'ArrowDown') { e.preventDefault(); move(i, i + 1); } }}><Icon name="grip-vertical" class="wz-icon" /></span>
						<b>{i + 1}.</b>
						<textarea class="wz-input" placeholder={t('Example: payment is due within 14 days.')} rows="2" maxlength="1500" aria-label="{t('Point')} {i + 1}" bind:value={p.text}></textarea>
						<div class="skp-a"><button class="wz-iconbtn" type="button" aria-label={t('Delete point')} onclick={() => (pts = pts.filter((x) => x.id !== p.id))}><Icon name="trash" class="wz-icon" /></button></div>
					</li>
				{/each}
			</ol>
			<div><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => (pts = [...pts, { id: ++seq, text: '' }])}><Icon name="plus" class="wz-icon" />{t('Point')}</button></div>
			<form bind:this={previewForm} method="post" action="/backend/quote-terms/preview" target="_blank" hidden>
				<input type="hidden" name="back" value={back} /><input type="hidden" name="line" value={cur.line} /><input type="hidden" name="key" value={cur.key} />
				{#each pts as p (p.id)}<input type="hidden" name="point" value={p.text} />{/each}
			</form>
		</div>
			<div class="wz-foot" style="grid-column: 1 / -1">
				<div class="wz-foot__total"><span>{t('Last Changed')}</span><b style="font-size: 13px">{cur.custom && cur.updated_at ? `${datetime(cur.updated_at)}${cur.updated_by ? ` · ${cur.updated_by}` : ''}` : t('Default terms (not edited yet)')}</b></div>
				<button class="wz-btn wz-btn--primary" type="button" disabled={busy} onclick={() => save()}><Icon name="device-floppy" class="wz-icon" />{t('Save Settings')}</button>
			</div>
	{/if}
</div>

<WzDialog bind:open={resetOpen} danger title={t('Restore the default terms for this template?')} desc={cur ? `${lineName(cur.line)} · ${nameOf(cur)}` : ''} yes={t('Restore default')} busy={busy} onconfirm={async () => { await save({ reset: '1' }); resetOpen = false; }} />
<WzDialog bind:open={delOpen} danger title={t('Delete this template?')} desc={t('This cannot be undone.')} code={cur?.name ?? ''} yes={t('Delete')} busy={busy} onconfirm={del} />
<WzDialog bind:open={addOpen} onclose={() => (addFor = '')} title={t('Add Template')} desc={lineName(addFor)} yes={t('Add')} busy={busy} onconfirm={() => { if (addName.trim().length >= 2) addTpl(); }}>
	<label class="wz-field"><span class="wz-label">{t('Template Name')}</span><input class="wz-input" bind:value={addName} minlength="2" maxlength="60" required placeholder={t('Template name, e.g. Custom')} /></label>
</WzDialog>
