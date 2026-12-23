<script lang="ts">
	/** A row of tabs; scrolls sideways inside itself when it does not fit (never the page). */
	type Opt = { value: string; label: string; count?: number };
	let { options, value = $bindable(), label, onchange }: { options: Opt[]; value: string; label: string; onchange?: (v: string) => void } = $props();
</script>

<div class="wz-scroll max-w-full min-w-0 overflow-x-auto [scrollbar-width:none]">
	<div role="tablist" aria-label={label} class="inline-flex gap-1 rounded-xl bg-hover p-1">
		{#each options as o (o.value)}
			<button
				role="tab"
				type="button"
				aria-selected={value === o.value}
				class="inline-flex min-h-10 items-center gap-1.5 whitespace-nowrap rounded-[9px] px-3 text-[13px] font-semibold transition-colors duration-200 md:min-h-8
					{value === o.value ? 'bg-surface text-ink shadow-sm' : 'text-ink-2 hover:text-ink'}"
				onclick={() => { value = o.value; onchange?.(o.value); }}
			>
				{o.label}
				{#if o.count !== undefined}<span class="rounded-full bg-hover px-1.5 text-[11px] text-ink-3">{o.count}</span>{/if}
			</button>
		{/each}
	</div>
</div>
