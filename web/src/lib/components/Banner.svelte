<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	type Tone = 'info' | 'success' | 'warning' | 'danger';
	let { tone = 'info', title = '', children }: { tone?: Tone; title?: string; children?: Snippet } = $props();
	const tones: Record<Tone, string> = {
		info: 'border-info/40 bg-info/10 text-primary-text',
		success: 'border-success/40 bg-success/10 text-success',
		warning: 'border-warning/45 bg-warning/12 text-warning',
		danger: 'border-danger/40 bg-danger/10 text-danger'
	};
	const icons: Record<Tone, string> = { info: 'info-circle', success: 'circle-check', warning: 'alert-triangle', danger: 'alert-triangle' };
</script>

<div class="flex min-w-0 gap-3 rounded-2xl border px-4 py-3 {tones[tone]}" role={tone === 'danger' ? 'alert' : 'status'}>
	<Icon name={icons[tone]} class="mt-0.5 size-5 shrink-0" />
	<div class="min-w-0 text-[13px] leading-5 break-words">
		{#if title}<p class="font-bold">{title}</p>{/if}
		{#if children}<div class="text-ink-2 [&_a]:font-semibold [&_a]:text-primary-text [&_a]:underline">{@render children()}</div>{/if}
	</div>
</div>
