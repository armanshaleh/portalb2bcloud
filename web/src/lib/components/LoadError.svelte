<script lang="ts">
	import EmptyState from './EmptyState.svelte';
	import Button from './Button.svelte';
	import { t } from '$lib/i18n.svelte';
	let { retry }: { retry: () => void } = $props();
</script>

<EmptyState icon="alert-triangle" title={t('Could not load this page')} text={t('Check your connection and try again.')}>
	{#snippet action()}<Button variant="outline" icon="refresh" onclick={retry}>{t('Try Again')}</Button>{/snippet}
</EmptyState>
