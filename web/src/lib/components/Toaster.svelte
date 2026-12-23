<script lang="ts">
	import { toasts, dismiss, toast, type Toast } from '$lib/toast.svelte';
	import { postForm } from '$lib/api.svelte';
	import { reloadPage } from '$lib/page.svelte';
	import { t } from '$lib/i18n.svelte';
	import Icon from './Icon.svelte';

	async function undo(x: Toast) {
		if (!x.undo) return;
		dismiss(x.id);
		const res = await postForm(x.undo.action, x.undo.fields);
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		reloadPage();
	}
</script>

<!-- Kanan bawah di desktop; di HP & tablet di atas bottom bar. Tidak menutupi judul. -->
<div class="pointer-events-none fixed inset-x-0 bottom-24 z-50 flex flex-col items-center gap-2 px-4 lg:bottom-5 lg:items-end lg:pr-5" aria-live="polite" role="status">
	{#each toasts as tst (tst.id)}
		<div class="pointer-events-auto flex min-h-12 w-full max-w-md items-center gap-3 rounded-2xl border border-line bg-surface py-2 pr-2 pl-4 shadow-xl">
			<Icon name={tst.kind === 'error' ? 'alert-triangle' : 'circle-check'} class="size-5 shrink-0 {tst.kind === 'error' ? 'text-danger' : 'text-success'}" />
			<p class="min-w-0 flex-1 text-[13.5px] leading-5 break-words">{tst.text}</p>
			{#if tst.undo}<button class="shrink-0 rounded-lg px-2 py-1.5 text-[13.5px] font-semibold text-primary hover:bg-hover" type="button" onclick={() => undo(tst)}>{t('Undo')}</button>{/if}
			<button class="grid size-8 shrink-0 place-items-center rounded-lg text-ink-3 hover:bg-hover" aria-label="Close" onclick={() => dismiss(tst.id)}><Icon name="x" /></button>
		</div>
	{/each}
</div>
