<script lang="ts">
	import type { Snippet } from 'svelte';
	/** Outlined, lightly tinted bubble in the text colour of its tone — the portal's status style. */
	type Tone = 'info' | 'success' | 'warning' | 'danger' | 'neutral' | 'violet' | 'teal';
	let { tone = 'neutral', children }: { tone?: Tone; children: Snippet } = $props();
	const tones: Record<Tone, string> = {
		info: 'border-info/50 bg-info/12 text-primary-text',
		success: 'border-success/50 bg-success/12 text-success',
		warning: 'border-warning/50 bg-warning/14 text-warning',
		danger: 'border-danger/50 bg-danger/12 text-danger',
		neutral: 'border-line-strong bg-hover text-ink-2',
		violet: 'border-violet-500/45 bg-violet-500/12 text-violet-700 dark:text-violet-300',
		teal: 'border-teal-600/45 bg-teal-600/12 text-teal-700 dark:text-teal-300'
	};
</script>

<span class="inline-flex max-w-full items-center whitespace-nowrap rounded-full border px-2 py-px text-[11.5px] font-semibold leading-5 {tones[tone]}">
	<span class="truncate">{@render children()}</span>
</span>
