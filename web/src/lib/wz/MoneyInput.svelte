<script lang="ts">
	/** Kolom nominal Rupiah: tampil dengan titik ribuan, nilai terikat berupa angka tanpa titik (server membaca keduanya). */
	let { value = $bindable(), name = '', required = false, placeholder = '', id = '' }: { value?: string | number | null; name?: string; required?: boolean; placeholder?: string; id?: string } = $props();
	const fmt = (v: string | number | null | undefined) => (v === '' || v == null ? '' : Number(v).toLocaleString('id-ID'));
	let shown = $state('');
	$effect(() => { shown = fmt(value); });
	function input(e: Event) {
		const el = e.currentTarget as HTMLInputElement;
		value = el.value.replace(/\D/g, '').replace(/^0+(?=\d)/, '');
		shown = fmt(value);
		el.value = shown;
	}
</script>

<input class="wz-input" {id} inputmode="numeric" {placeholder} {required} value={shown} oninput={input} />
{#if name}<input type="hidden" {name} value={value ?? ''} />{/if}
