<script module lang="ts">
	// Isian SHC: referensi, kelayakan (Network), fasilitas (Cloud). Kosong = tidak dicetak.
	export const SHC_KEYS: string[] = ['customer_po', 'ticket_no', 'capacity_ok', 'device_ok', 'cable_ok', 'facilities'];
</script>

<script lang="ts">
	import { t } from '$lib/i18n.svelte';
	let { f = $bindable(), line }: { f: Record<string, string>; line: string | null } = $props();
</script>

<div class="f2">
	<label class="wz-field"><span class="wz-label">{t('Customer PO number')}</span><input class="wz-input" maxlength="80" placeholder="PO-001/2026" bind:value={f.customer_po} /></label>
	<label class="wz-field"><span class="wz-label">{t('Ticket number')}</span><input class="wz-input" maxlength="80" placeholder="TKT-0001" bind:value={f.ticket_no} /></label>
</div>
{#if line === 'NETWORK'}
	<div class="wz-field">
		<span class="wz-label">{t('Feasibility check')}</span>
		<div class="g g3">
			{#each [['capacity_ok', 'Capacity meets the minimum'], ['device_ok', 'Devices (modem, SFP)'], ['cable_ok', 'Cable / core']] as [k, l] (k)}
				<label class="wz-field"><span class="wz-hint">{t(l)}</span><select class="wz-input" bind:value={f[k]}><option value="">—</option><option value="PASS">{t('Feasible')}</option><option value="FAIL">{t('Not feasible')}</option></select></label>
			{/each}
		</div>
	</div>
{:else if line === 'CLOUD'}
	<label class="wz-field"><span class="wz-label">{t('Facilities handed over')}</span><textarea class="wz-input" rows="3" maxlength="500" placeholder={t('One per line, e.g. rack U1-U4, power A and B, access card')} bind:value={f.facilities}></textarea></label>
{/if}
