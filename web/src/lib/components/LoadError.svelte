<script lang="ts">
	import EmptyState from './EmptyState.svelte';
	import Button from './Button.svelte';
	import { t } from '$lib/i18n.svelte';
	import { base } from '$app/paths';
	import { access } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	let { retry }: { retry: () => void } = $props();
</script>

{#if access.denied}
<EmptyState icon="lock" title={t('You do not have access')} text={t('This page needs a higher account level. Ask the Administrator to raise your account level if needed.')}>
	{#snippet action()}<Button variant="outline" icon="arrow-left" onclick={() => location.assign(session.me?.home ?? `${base}/`)}>{t('Back to Overview')}</Button>{/snippet}
</EmptyState>
{:else}
<EmptyState icon="alert-triangle" title={t('Could not load this page')} text={t('Check your connection and try again.')}>
	{#snippet action()}<Button variant="outline" icon="refresh" onclick={retry}>{t('Try Again')}</Button>{/snippet}
</EmptyState>
{/if}
