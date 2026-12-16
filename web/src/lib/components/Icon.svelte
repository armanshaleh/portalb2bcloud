<script lang="ts">
	/** An icon from the portal's Tabler sprite (/static/icons.svg); decorative unless a label is given. */
	let { name, class: cls = 'size-4', label = '' }: { name: string; class?: string; label?: string } = $props();
</script>

<svg class="shrink-0 {cls}" aria-hidden={label ? undefined : 'true'} role={label ? 'img' : undefined} aria-label={label || undefined} focusable="false">
	<use href="/static/icons.svg#{name}"></use>
</svg>
