<script lang="ts">
	import { toasts, dismiss } from '$lib/toast.svelte';
	import Icon from './Icon.svelte';
</script>

<!-- Top centre on every device, above the header and dialogs' backdrop. -->
<div class="pointer-events-none fixed inset-x-0 top-3 z-50 flex flex-col items-center gap-2 px-4" aria-live="polite" role="status">
	{#each toasts as tst (tst.id)}
		<div class="pointer-events-auto flex min-h-12 w-full max-w-md items-center gap-3 rounded-2xl border border-line bg-surface py-2 pr-2 pl-4 shadow-xl">
			<Icon name={tst.kind === 'error' ? 'alert-triangle' : 'circle-check'} class="size-5 shrink-0 {tst.kind === 'error' ? 'text-danger' : 'text-success'}" />
			<p class="min-w-0 flex-1 text-[13.5px] leading-5 break-words">{tst.text}</p>
			<button class="grid size-8 shrink-0 place-items-center rounded-lg text-ink-3 hover:bg-hover" aria-label="Close" onclick={() => dismiss(tst.id)}><Icon name="x" /></button>
		</div>
	{/each}
</div>
