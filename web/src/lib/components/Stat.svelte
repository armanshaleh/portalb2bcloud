<script lang="ts">
	let { k, v, h = '', loading = false }: { k: string; v: string; h?: string; loading?: boolean } = $props();
</script>

<div class="flex min-w-0 flex-col gap-1 rounded-2xl border border-line bg-surface p-4 shadow-sm">
	<p class="truncate text-[12.5px] font-medium text-ink-2">{k}</p>
	{#if loading}
		<div class="h-7 w-28 max-w-full animate-pulse rounded bg-hover"></div><div class="h-3.5 w-20 animate-pulse rounded bg-hover"></div>
	{:else}
		<p class="text-[18px] font-bold leading-7 tabular-nums break-words lg:text-[22px]">{v}</p>
		{#if h}<p class="truncate text-[12px] text-ink-3">{h}</p>{/if}
	{/if}
</div>
