<script lang="ts">
	/** A surface card. Head: title (+ sub) left, `end` right; wraps instead of overlapping. */
	import type { Snippet } from 'svelte';
	let { title = '', sub = '', end, children, class: cls = '' }: { title?: string; sub?: string; end?: Snippet; children: Snippet; class?: string } = $props();
</script>

<section class="flex min-w-0 flex-col gap-4 rounded-3xl border border-line bg-surface p-4 shadow-sm md:p-5 {cls}">
	{#if title || end}
		<div class="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
			<div class="min-w-0">
				{#if title}<h2 class="text-[15px] font-bold leading-6 break-words">{title}</h2>{/if}
				{#if sub}<p class="text-[12.5px] text-ink-3">{sub}</p>{/if}
			</div>
			{#if end}<div class="flex min-w-0 flex-wrap items-center gap-2">{@render end()}</div>{/if}
		</div>
	{/if}
	{@render children()}
</section>
