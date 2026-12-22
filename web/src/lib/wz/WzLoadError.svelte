<script lang="ts">
	import WzEmpty from './WzEmpty.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/i18n.svelte';
	let { retry }: { retry: () => void } = $props();
</script>

<section class="wz-card">
	<WzEmpty icon="alert-triangle" title={t('Could not load this page')} text={t('Check your connection and try again.')}>
		<button class="wz-btn wz-btn--outline" type="button" onclick={retry}><Icon name="refresh" class="wz-icon" />{t('Try Again')}</button>
	</WzEmpty>
</section>
