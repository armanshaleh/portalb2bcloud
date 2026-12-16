<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import { t } from '$lib/i18n.svelte';

	/**
	 * Native <dialog> (top layer, focus trap, Escape). Phones: a sheet at the bottom; tablets: centred;
	 * `side` panels slide in from the right on desktop.
	 */
	let {
		open = $bindable(false),
		title,
		description = '',
		side = false,
		children,
		footer,
		onclose
	}: { open?: boolean; title: string; description?: string; side?: boolean; children: Snippet; footer?: Snippet; onclose?: () => void } = $props();

	let el: HTMLDialogElement | undefined = $state();

	$effect(() => {
		if (!el) return;
		if (open && !el.open) el.showModal();
		if (!open && el.open) el.close();
	});
</script>

<dialog
	bind:this={el}
	onclose={() => { open = false; onclose?.(); }}
	onclick={(e) => { if (e.target === el) el?.close(); }}
	aria-labelledby="dlg-title"
	class="z-50 m-0 flex-col overflow-hidden bg-surface p-0 text-ink shadow-2xl backdrop:bg-[rgb(8_12_34/0.45)] backdrop:backdrop-blur-[2px] open:flex
		max-md:mt-auto max-md:max-h-[88dvh] max-md:w-full max-md:max-w-none max-md:rounded-t-3xl
		md:m-auto md:max-h-[85dvh] md:w-[min(32rem,calc(100vw-3rem))] md:rounded-2xl
		{side ? 'lg:mr-0 lg:h-dvh lg:max-h-dvh lg:w-[28rem] lg:rounded-none lg:rounded-l-2xl' : ''}"
>
	<header class="flex items-start gap-3 border-b border-line px-5 py-4">
		<div class="min-w-0 flex-1">
			<h2 id="dlg-title" class="text-base font-bold break-words">{title}</h2>
			{#if description}<p class="mt-0.5 text-[13px] text-ink-2">{description}</p>{/if}
		</div>
		<button type="button" class="grid size-11 shrink-0 place-items-center rounded-xl text-ink-2 hover:bg-hover md:size-9" aria-label={t('Close')} onclick={() => el?.close()}>
			<Icon name="x" class="size-5" />
		</button>
	</header>
	<div class="min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 py-4">
		{@render children()}
	</div>
	{#if footer}
		<footer class="flex flex-wrap items-center justify-end gap-2 border-t border-line px-5 py-3 pb-[max(0.75rem,env(safe-area-inset-bottom))]">
			{@render footer()}
		</footer>
	{/if}
</dialog>
