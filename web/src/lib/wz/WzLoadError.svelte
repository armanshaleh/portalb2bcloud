<script lang="ts">
	import WzEmpty from './WzEmpty.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/i18n.svelte';
	import { base } from '$app/paths';
	import { access } from '$lib/page.svelte';
	import { session } from '$lib/session.svelte';
	let { retry }: { retry: () => void } = $props();
</script>

<section class="wz-card">
	{#if access.denied}
	<WzEmpty icon="lock" title={t('You do not have access')} text={t('This page needs a higher account level. Ask the Administrator to raise your account level if needed.')}>
		<a class="wz-btn wz-btn--outline" href={session.me?.home ?? `${base}/`}><Icon name="arrow-left" class="wz-icon" />{t('Back to Overview')}</a>
	</WzEmpty>
	{:else}
	<WzEmpty icon="alert-triangle" title={t('Could not load this page')} text={t('Check your connection and try again.')}>
		<button class="wz-btn wz-btn--outline" type="button" onclick={retry}><Icon name="refresh" class="wz-icon" />{t('Try Again')}</button>
	</WzEmpty>
	{/if}
</section>
