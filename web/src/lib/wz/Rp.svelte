<script lang="ts">
	/** Nominal uang tebal (kanvas `.rp`); `amount` membungkus dengan `.wz-amount` untuk ujung baris daftar. */
	import { idr } from '$lib/format';
	let { v, amount = false, per = '' }: { v: number | null | undefined; amount?: boolean; per?: string } = $props();
</script>

{#if amount}<span class="wz-amount"><span class="rp">{idr(v)}</span>{#if per}<span class="wz-amount__per">{per}</span>{/if}</span>{:else}<span class="rp">{idr(v)}</span>{/if}
