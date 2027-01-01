<script lang="ts">
	/** Dialog ubah PIC pelanggan (Tagihan, Teknis, Administrasi, Legal) → POST /user/contacts. Dipakai Ringkasan & Akun Saya. */
	import { t } from '$lib/i18n.svelte';
	import { postForm } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import WzDialog from './WzDialog.svelte';

	type Contact = { contact_type: string; name: string; email: string | null; phone: string | null; position: string | null };
	/** `only`: peran yang ditampilkan (billing/technical/admin/legal); kosong = semua. Yang tidak tampil tetap ikut tersimpan. */
	let { open = $bindable(false), contacts, onsaved, only }: { open?: boolean; contacts: Contact[]; onsaved?: () => void; only?: string[] } = $props();
	const ROLES = ['billing', 'technical', 'admin', 'legal'] as const;
	const ROLE_KEY: Record<string, string> = { billing: 'BILLING', technical: 'TECHNICAL', admin: 'ADMIN', legal: 'LEGAL' };
	const ROLE_LABEL: Record<string, string> = { billing: 'Billing PIC', technical: 'Technical PIC', admin: 'Administration PIC', legal: 'Legal PIC' };
	let saving = $state(false);
	let cf = $state<Record<string, string>>({});
	$effect(() => {
		if (!open) return;
		const f: Record<string, string> = {};
		for (const r of ROLES) {
			const x = contacts.find((k) => k.contact_type === ROLE_KEY[r]);
			f[`${r}_name`] = x?.name ?? ''; f[`${r}_position`] = x?.position ?? ''; f[`${r}_email`] = x?.email ?? ''; f[`${r}_phone`] = x?.phone ?? '';
		}
		cf = f;
	});
	async function save() {
		saving = true;
		const res = await postForm('/user/contacts', cf);
		saving = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { open = false; onsaved?.(); }
	}
</script>

<WzDialog bind:open wide title={t('Edit Contacts')} desc={t('Keep your contacts current so invoices and alerts reach the right people.')} yes={t('Save Contacts')} busy={saving} onconfirm={save}>
	{#each ROLES.filter((x) => !only?.length || only.includes(x)) as r (r)}
		{@const opt = r === 'admin' || r === 'legal'}
		<p class="wz-sec" style="margin: 0">{t(ROLE_LABEL[r])}{#if opt}&nbsp;<span class="cap">({t('Optional')})</span>{/if}</p>
		<div class="f2">
			<label class="wz-field"><span class="wz-label">{t('Name')}</span><input placeholder="John Doe" class="wz-input" bind:value={cf[`${r}_name`]} maxlength="120" required={!opt} /></label>
			<label class="wz-field"><span class="wz-label">{t('Position')}</span><input placeholder={t('Director')} class="wz-input" bind:value={cf[`${r}_position`]} maxlength="100" /></label>
			<label class="wz-field"><span class="wz-label">{t('Email')}</span><input placeholder="john.doe@example.com" class="wz-input" type="email" bind:value={cf[`${r}_email`]} maxlength="200" required={!opt} /></label>
			<label class="wz-field"><span class="wz-label">{t('Mobile No.')}</span><input placeholder="+62 812-0000-0000" class="wz-input" type="tel" inputmode="tel" bind:value={cf[`${r}_phone`]} maxlength="30" /></label>
		</div>
	{/each}
</WzDialog>
