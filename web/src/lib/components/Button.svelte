<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import Icon from './Icon.svelte';

	type Variant = 'primary' | 'outline' | 'ghost' | 'danger' | 'danger-ghost';
	let {
		variant = 'primary',
		size = 'md',
		icon = '',
		loading = false,
		disabled = false,
		type = 'button',
		class: cls = '',
		children,
		...rest
	}: HTMLButtonAttributes & { variant?: Variant; size?: 'sm' | 'md'; icon?: string; loading?: boolean; children?: Snippet } = $props();

	const variants: Record<Variant, string> = {
		primary: 'bg-primary text-primary-ink hover:bg-primary-hover shadow-sm',
		outline: 'border border-line-strong bg-surface text-ink hover:bg-hover',
		ghost: 'text-ink-2 hover:bg-hover hover:text-ink',
		danger: 'bg-danger text-white hover:opacity-90',
		'danger-ghost': 'text-danger hover:bg-danger/10'
	};
	// Thumb-friendly on phones (44px), compact from tablets up.
	const sizes = { sm: 'min-h-11 md:min-h-8 px-3 text-[13px] gap-1.5', md: 'min-h-11 md:min-h-10 px-4 text-sm gap-2' };
</script>

<button
	{type}
	disabled={disabled || loading}
	aria-busy={loading || undefined}
	class="inline-flex min-w-0 select-none items-center justify-center whitespace-nowrap rounded-[10px] font-semibold transition-[background-color,color,transform,opacity] duration-150 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-50 {variants[variant]} {sizes[size]} {cls}"
	{...rest}
>
	{#if loading}
		<span class="size-4 animate-spin rounded-full border-2 border-current border-r-transparent" aria-hidden="true"></span>
	{:else if icon}
		<Icon name={icon} />
	{/if}
	{#if children}<span class="truncate">{@render children()}</span>{/if}
</button>
