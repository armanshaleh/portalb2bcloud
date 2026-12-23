<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pengumuman pelanggan (board kanvas c-ann)
	 * Grid `.ann-g` kartu pengumuman: baris lencana kategori + waktu (cap) → judul 16/24 tebal → isi (muted, pre-line) →
	 *   lampiran sebagai `.wz-lrow` (ikon · nama · ukuran). Kolom & lebar mengikuti CSS board (HP 1 kolom).
	 */
	import '$lib/pages/c-ann.css';
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { filesize, datetime } from '$lib/format';
	import { announcementBadge } from '$lib/status';
	import { PageData } from '$lib/page.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type File = { id: string; original_name: string; mime_type: string; file_size: number };
	type Row = { id: string; category: string; title: string; body: string; created_at: string; files: File[] };
	const pd = new PageData<{ rows: Row[] }>(() => '/user/announcements');
	onMount(() => pd.load());
	const d = $derived(pd.data);
</script>

<div class="pg-c-ann" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="ann-g">{#each [0, 1] as i (i)}<section class="wz-card wz-skel" style="height: 160px"></section>{/each}</div>
	{:else if d && !d.rows.length}
		<section class="wz-card"><WzEmpty icon="speakerphone" title={t('No announcements yet')} text={t('Maintenance windows and network updates appear here.')} /></section>
	{:else if d}
		<div class="ann-g">
			{#each d.rows as a (a.id)}
				{@const b = announcementBadge(a.category)}
				<section class="wz-card">
					<div class="row"><Badge tone={b[0]} text={t(b[1])} /><span class="cap">{datetime(a.created_at)}</span></div>
					<h2 style="font-size: 16px; line-height: 24px; font-weight: 700; overflow-wrap: anywhere">{a.title}</h2>
					<p class="muted" style="font-size: 13.5px; white-space: pre-line; overflow-wrap: anywhere">{a.body}</p>
					{#each a.files ?? [] as f (f.id)}
						<a class="wz-lrow" href="/files/announcement/{f.id}" target="_blank" rel="noopener" style="grid-template-columns: auto minmax(0,1fr) auto">
							<Icon name={f.mime_type === 'application/pdf' ? 'file-text' : 'paperclip'} class="wz-icon" /><span class="wz-lrow__title fn-t" title={f.original_name}>{f.original_name}</span><span class="cap">{filesize(f.file_size)}</span>
						</a>
					{/each}
				</section>
			{/each}
		</div>
	{/if}
</div>
