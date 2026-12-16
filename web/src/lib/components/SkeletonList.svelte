<script lang="ts">
	let { rows = 4 }: { rows?: number } = $props();
</script>

<ul class="flex flex-col gap-2" aria-busy="true">
	{#each Array(rows) as _, i (i)}
		<li class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-4 rounded-2xl border border-line bg-surface-2 px-4 py-3">
			<div class="flex min-w-0 flex-col gap-2"><div class="h-4 w-44 max-w-full animate-pulse rounded bg-hover"></div><div class="h-3 w-60 max-w-full animate-pulse rounded bg-hover"></div></div>
			<div class="h-6 w-20 animate-pulse rounded-full bg-hover"></div>
		</li>
	{/each}
</ul>
