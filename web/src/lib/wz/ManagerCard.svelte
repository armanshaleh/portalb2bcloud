<script lang="ts">
	/** Manajer akun pelanggan/prospek; "Pindahkan" hanya untuk C level dan Direktur. */
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';

	type Person = { id: string; name: string };
	let { manager, managers = [], canMove = false, url, onmoved }: { manager: Person | null; managers?: Person[]; canMove?: boolean; url: string; onmoved: () => void } = $props();
	let open = $state(false);
	let busy = $state(false);
	let to = $state('');
	async function move() {
		if (!to) return;
		busy = true;
		const res = await postForm(url, { account_manager: to });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { open = false; onmoved(); }
	}
</script>

<section class="wz-card">
	<CardHead title={t('Account Manager')} sub={manager?.name ?? t('Not set')}>
		{#if canMove}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" onclick={() => { to = ''; open = true; }}>{t('Move')}</button>{/if}
	</CardHead>
</section>

<WzDialog bind:open title={t('Move Account Manager')} desc={t('Older documents keep the previous name; new documents use the new one.')} yes={t('Move')} {busy} onconfirm={move}>
	<label class="wz-field"><span class="wz-label">{t('Move to')}</span>
		<select class="wz-input" bind:value={to} required>
			<option value="" disabled>{t('Choose…')}</option>
			{#each managers.filter((p) => p.id !== manager?.id) as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
		</select></label>
</WzDialog>
