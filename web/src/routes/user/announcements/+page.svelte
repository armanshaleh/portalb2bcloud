<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pengumuman klien
	 * Mobile (<768): kartu per pengumuman, 1 kolom: badge + tanggal (wrap) → judul → isi (pre-wrap, break-words) → lampiran.
	 * Tablet (768–1023): sama, lampiran 2 kolom. Desktop (≥1024): kolom baca max-w-3xl agar baris teks tidak terlalu panjang.
	 * Overlap diantisipasi: nama file lampiran panjang (truncate dalam chip), URL panjang di isi (break-words).
	 */
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { dateTime } from '$lib/i18n.svelte';
	import { filesize } from '$lib/format';
	import { announcementBadge } from '$lib/status';
	import { PageData } from '$lib/page.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import LoadError from '$lib/components/LoadError.svelte';

	type File = { id: string; original_name: string; mime_type: string; file_size: number };
	type Row = { id: string; category: string; title: string; body: string; created_at: string; files: File[] };
	const pd = new PageData<{ rows: Row[] }>(() => '/user/announcements');
	onMount(() => pd.load());
	const card = 'flex min-w-0 flex-col gap-3 rounded-3xl border border-line bg-surface p-4 shadow-sm md:p-5';
</script>

<div class="flex max-w-3xl flex-col gap-4 md:gap-5">
	{#if pd.loading}
		{#each [0, 1] as i (i)}
			<div class={card} aria-busy="true"><div class="h-5 w-40 animate-pulse rounded-full bg-hover"></div><div class="h-5 w-3/4 animate-pulse rounded bg-hover"></div><div class="h-12 w-full animate-pulse rounded bg-hover"></div></div>
		{/each}
	{:else if pd.failed}
		<div class={card}><LoadError retry={() => pd.load()} /></div>
	{:else if pd.data && pd.data.rows.length === 0}
		<div class={card}><EmptyState icon="speakerphone" title={t('No announcements yet')} text={t('Maintenance windows and network updates appear here.')} /></div>
	{:else if pd.data}
		{#each pd.data.rows as a (a.id)}
			{@const b = announcementBadge(a.category)}
			<article class={card}>
				<div class="flex flex-wrap items-center gap-x-3 gap-y-1"><Badge tone={b[0]}>{t(b[1])}</Badge><span class="text-[12px] text-ink-3">{dateTime(a.created_at)}</span></div>
				<h2 class="text-[16px] font-bold leading-6 break-words">{a.title}</h2>
				<p class="text-[13.5px] leading-6 whitespace-pre-wrap break-words text-ink-2">{a.body}</p>
				{#if a.files?.length}
					<div class="grid grid-cols-1 gap-2 md:grid-cols-2">
						{#each a.files as f (f.id)}
							<a href="/files/announcement/{f.id}" target="_blank" rel="noopener" class="flex min-h-11 min-w-0 items-center gap-2 rounded-xl border border-line bg-surface-2 px-3 text-[13px] transition-colors hover:border-line-strong hover:bg-hover">
								<Icon name={f.mime_type === 'application/pdf' ? 'file-text' : 'paperclip'} class="size-4 shrink-0 text-ink-3" />
								<span class="min-w-0 flex-1 truncate font-medium">{f.original_name}</span>
								<span class="shrink-0 text-[11.5px] text-ink-3">{filesize(f.file_size)}</span>
							</a>
						{/each}
					</div>
				{/if}
			</article>
		{/each}
	{/if}
</div>
