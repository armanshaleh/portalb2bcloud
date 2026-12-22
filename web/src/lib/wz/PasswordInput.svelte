<script lang="ts">
	/** Kolom kata sandi kanvas dengan tombol tampilkan/sembunyikan di dalam kolom. */
	import { t } from '$lib/i18n.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import type { FullAutoFill } from 'svelte/elements';
	let { value = $bindable(''), name = '', autocomplete = 'current-password', required = true, id = '' }: { value?: string; name?: string; autocomplete?: FullAutoFill; required?: boolean; id?: string } = $props();
	let show = $state(false);
</script>

<div style="position: relative; display: flex">
	<input class="wz-input" {id} {name} type={show ? 'text' : 'password'} {autocomplete} {required} maxlength="72" bind:value style="padding-right: 44px" />
	<button class="wz-iconbtn" type="button" aria-label={t(show ? 'Hide password' : 'Show password')} onclick={() => (show = !show)} style="position: absolute; right: 4px; top: 50%; transform: translateY(-50%)"><Icon name={show ? 'eye-off' : 'eye'} class="wz-icon" /></button>
</div>
