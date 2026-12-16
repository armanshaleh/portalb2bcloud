<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	let { icon, title, text = '', action }: { icon: string; title: string; text?: string; action?: Snippet } = $props();
</script>

<div class="flex flex-col items-center gap-1 px-4 py-12 text-center">
	<span class="mb-1 grid size-12 place-items-center rounded-2xl bg-primary-soft text-primary-text"><Icon name={icon} class="size-6" /></span>
	<p class="text-[15px] font-bold">{title}</p>
	{#if text}<p class="max-w-sm text-[13px] text-ink-2">{text}</p>{/if}
	{#if action}<div class="mt-3">{@render action()}</div>{/if}
</div>
