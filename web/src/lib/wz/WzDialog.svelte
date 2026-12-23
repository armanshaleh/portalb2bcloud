<script lang="ts">
	/**
	 * Dialog kanvas (`wz-dialog`, board confirm-*): native <dialog> di top layer (z-50 setara), fokus terkunci, Escape menutup.
	 * `danger`: ikon peringatan merah + tombol merah (role alertdialog). `code`: wajib ketik kode dulu (aksi berat/permanen);
	 * tombol konfirmasi nonaktif sampai cocok. `children` = isi tambahan (form), `onconfirm` menerima kode yang diketik.
	 */
	import type { Snippet } from 'svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/i18n.svelte';
	let {
		open = $bindable(false),
		title,
		desc = '',
		danger = false,
		icon = '',
		code = '',
		yes = '',
		busy = false,
		wide = false,
		sticky = false,
		children,
		onconfirm,
		onclose
	}: {
		open?: boolean; title: string; desc?: string; danger?: boolean; icon?: string; code?: string; yes?: string; busy?: boolean; wide?: boolean; sticky?: boolean;
		children?: Snippet; onconfirm?: (typed: string) => void; onclose?: () => void;
	} = $props();
	let el: HTMLDialogElement | undefined = $state();
	let typed = $state('');
	$effect(() => {
		if (!el) return;
		if (open && !el.open) { typed = ''; el.showModal(); }
		if (!open && el.open) el.close();
	});
	const ok = $derived(!code || typed.trim() === code);
</script>

<dialog bind:this={el} class="wz-cf" class:wz-cf--wide={wide} role={danger ? 'alertdialog' : 'dialog'} aria-label={title} onclose={() => { if (sticky && open) { el?.showModal(); return; } open = false; onclose?.(); }} oncancel={(e) => { if (sticky) e.preventDefault(); }} onclick={(e) => { if (e.target === el && !sticky) el?.close(); }}>
	<form class="wz-dialog cf-dialog" method="dialog" onsubmit={(e) => { e.preventDefault(); if (ok && !busy) onconfirm?.(typed.trim()); }}>
		<div class="wz-dialog__head">
			{#if danger || icon}
				<span class="wz-cf__icon" class:wz-cf__icon--danger={danger}><Icon name={icon || 'alert-triangle'} class="wz-icon" /></span>
			{/if}
			<div style="min-width: 0">
				<h2 class="wz-dialog__title">{title}</h2>
				{#if desc}<p class="wz-dialog__desc">{desc}</p>{/if}
			</div>
		</div>
		{#if code || children}
			<div class="wz-dialog__body">
				{#if children}{@render children()}{/if}
				{#if code}
					<label class="wz-field"><span class="wz-label">{t('Type {} to confirm').replace('{}', code)}</span><input class="wz-input" type="text" placeholder={code} bind:value={typed} autocomplete="off" /></label>
				{/if}
			</div>
		{/if}
		<div class="wz-dialog__foot">
			{#if !sticky}<button class="wz-btn wz-btn--outline" type="button" onclick={() => el?.close()}>{onconfirm ? t('Cancel') : t('Done')}</button>{/if}
			{#if onconfirm}
				<button class="wz-btn {danger ? 'wz-btn--danger' : 'wz-btn--primary'}" type="submit" disabled={!ok || busy} aria-disabled={!ok || busy}>
					{#if danger}<Icon name={icon || 'alert-triangle'} class="wz-icon" />{/if}{yes || t('Confirm')}
				</button>
			{/if}
		</div>
	</form>
</dialog>
