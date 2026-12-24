<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Akun Saya (board kanvas c-account / c-account-basic untuk pelanggan, account untuk staf)
	 * g.g2 dua kolom (HP satu kolom).
	 * Pelanggan kiri: Level Verifikasi (ikon, lini aktif/terkunci, tombol Lengkapi bila Dasar) → Profil Perusahaan (kv kanan
	 *   + Ajukan Perubahan Data) → PIC (baris + ubah, Tambah PIC → dialog kontak) → Dokumen Perusahaan (status per dokumen).
	 * Staf kiri: Profil (nama, email, level) → Template Tanda Tangan (privat).
	 * Kanan (semua): Ganti Kata Sandi (tampilkan sandi, meter kekuatan, syarat, cocok) → Autentikasi Dua Faktor → Preferensi.
	 */
	import '$lib/pages/c-account.css';
	import '$lib/pages/account.css';
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t, currentLang } from '$lib/i18n.svelte';
	import { filesize, datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { session, loadSession } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import ContactsDialog from '$lib/wz/ContactsDialog.svelte';
	import PasswordInput from '$lib/wz/PasswordInput.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Contact = { contact_type: string; name: string; email: string | null; phone: string | null; position: string | null };
	type Doc = { doc_type: string; original_name: string; file_size: number; status: string; review_note: string | null };
	type Company = { company_name: string; customer_code: string; customer_type: string; status: string; npwp: string | null; address: string | null; city: string | null; province: string | null; postal_code: string | null; phone: string | null; level: string | null; contacts: Contact[]; documents: Doc[] };
	type Data = { setup: string | null; qr: string; uri: string; email_notifications: boolean; recovery_left: number; has_signature: boolean; totp_since: string | null; smtp: boolean; require_2fa: boolean; company: Company | null };
	let setupMode = $state(false);
	const pd = new PageData<Data>(() => (setupMode ? '/account?setup=1' : '/account'));
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const me = $derived(session.me?.user);
	const co = $derived(d?.company ?? null);
	$effect(() => setHead(t('Account'), t(me?.is_staff ? 'Profile, signature, security & preferences' : 'Company profile, security & preferences')));

	const DOC: Record<string, string> = { KTP_DIRECTOR: 'Director KTP', KTP: 'Responsible Person KTP', NPWP: 'Company NPWP', AKTA: 'Deed of Establishment', AKTA_PERUBAHAN: 'Latest Amendment Deed', SK_KEMENKUMHAM: 'Kemenkumham SK', NIB: 'NIB' };
	const DOC_ST: Record<string, [string, string]> = { VERIFIED: ['success', 'Verified'], PENDING: ['warning', 'Under Review'], REJECTED: ['danger', 'Rejected'] };
	const ROLE: Record<string, string> = { BILLING: 'Billing', TECHNICAL: 'Technical', ADMIN: 'Administration', LEGAL: 'Legal' };
	const advanced = $derived(co?.level === 'ADVANCED' || co?.customer_type === 'IND');
	const verifiedDocs = $derived((co?.documents ?? []).filter((x) => x.status === 'VERIFIED').length);
	let contactsOpen = $state(false);
	let contactRoles = $state<string[]>([]);
	const openContacts = (roles: string[]) => { contactRoles = roles; contactsOpen = true; };

	// Nama (staf)
	let newName = $state<string | null>(null);
	async function saveName(e: SubmitEvent) {
		e.preventDefault();
		busy = 'name';
		const res = await postForm('/account/profile', { name: newName ?? '' });
		busy = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { await loadSession(); newName = null; }
	}

	// Kata sandi
	let pw = $state({ current: '', password: '', confirm: '' });
	const rules = $derived([
		[pw.password.length >= 8, 'At least 8 characters'],
		[/[A-Z]/.test(pw.password), 'Uppercase letter'],
		[/[a-z]/.test(pw.password), 'Lowercase letter'],
		[/\d/.test(pw.password), 'A number']
	] as [boolean, string][]);
	const special = $derived(/[^A-Za-z0-9]/.test(pw.password));
	const score = $derived(rules.filter(([ok]) => ok).length + (special ? 1 : 0));
	const strength = $derived(!pw.password ? '' : score <= 2 ? 'Weak' : score <= 4 ? (special ? 'Strong' : 'Strong enough · add a special character') : 'Strong');
	const tone = $derived(score <= 2 ? 'var(--danger)' : score <= 4 ? 'var(--warning)' : 'var(--success)');
	const canSave = $derived(rules.every(([ok]) => ok) && pw.password === pw.confirm && !!pw.current);
	let busy = $state('');
	async function savePassword(e: SubmitEvent) {
		e.preventDefault();
		busy = 'pw';
		const res = await postForm('/account/password', pw);
		busy = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) pw = { current: '', password: '', confirm: '' };
	}

	// 2FA
	let code = $state('');
	let codes = $state<string[]>([]);
	let offOpen = $state(false);
	let offPw = $state('');
	let recPw = $state('');
	let recOpen = $state(false);
	async function newCodes() {
		busy = '2fa';
		const res = await postForm('/account/2fa/recovery', { password: recPw });
		busy = '';
		const got = (res as { page?: { codes?: string[] } }).page?.codes;
		if (got?.length) { codes = got; recOpen = false; recPw = ''; pd.load(true); return; }
		toast(res.message ?? '', 'error');
	}
	async function startTwofa() {
		busy = '2fa';
		const res = await postForm('/account/2fa/start', {});
		busy = '';
		if (res.message && !res.ok) toast(res.message, 'error');
		setupMode = true;
		pd.load(true);
	}
	async function confirmTwofa(e: SubmitEvent) {
		e.preventDefault();
		busy = '2fa';
		const res = await postForm('/account/2fa/confirm', { code });
		busy = '';
		const got = (res as { page?: { codes?: string[] } }).page?.codes;
		if (got?.length) { codes = got; setupMode = false; code = ''; pd.load(true); return; }
		toast(res.message ?? '', 'error');
	}
	async function disableTwofa() {
		busy = '2fa';
		const res = await postForm('/account/2fa/disable', { password: offPw });
		busy = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { offOpen = false; offPw = ''; pd.load(true); }
	}

	// Tanda tangan (staf)
	let sigBust = $state(0);
	async function uploadSig(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const f = input.files?.[0];
		if (!f) return;
		const fd = new FormData();
		fd.append('file', f);
		busy = 'sig';
		const res = await postMultipart('/account/signature', fd);
		busy = '';
		input.value = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { sigBust++; pd.load(true); }
	}
	let sigDelOpen = $state(false);
	async function deleteSig() {
		const res = await postForm('/account/signature/delete', {});
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		sigDelOpen = false;
		pd.load(true);
	}

	// Preferensi
	let lang = $state('');
	let notify = $state(false);
	$effect(() => {
		if (d && !lang) { lang = currentLang(); notify = d.email_notifications; }
	});
	async function savePrefs(e: SubmitEvent) {
		e.preventDefault();
		busy = 'prefs';
		const changed = lang !== currentLang();
		const res = await postForm('/account/preferences', { language: lang, email_notifications: notify ? 'on' : undefined });
		busy = '';
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok && changed) location.reload();
	}
</script>

<div class="pg-c-account pg-account" style="display: contents">
	{#snippet prefs()}
				<section class="wz-card">
					<CardHead title={t('Preferences')} />
					<form class="stack" onsubmit={savePrefs}>
						<label class="wz-field"><span class="wz-label">{t('Language')}</span><select class="wz-input" bind:value={lang}><option value="id">Bahasa Indonesia</option><option value="en">English</option></select></label>
						<label class="check"><input type="checkbox" bind:checked={notify} disabled={!d?.smtp} /><span>{t(co ? 'Send invoice & ticket notifications to my email' : 'Send notifications to my email')}</span></label>
						{#if !d?.smtp}<p class="wz-hint">{t('Email delivery is not configured on this server yet.')}</p>{/if}
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy === 'prefs'}><Icon name="check" class="wz-icon" />{t('Save Preferences')}</button></div>
					</form>
				</section>
	{/snippet}
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g g2"><section class="wz-card wz-skel" style="height: 420px"></section><section class="wz-card wz-skel" style="height: 420px"></section></div>
	{:else if d}
		{#if d.require_2fa && !d.totp_since}
			<WzBanner tone="warning" title={t('Two-factor authentication is required for staff.')}>{t('Set it up below to continue to the backend.')}</WzBanner>
		{/if}
		<div class="g g2">
			<div class="stack">
				{#if co}
					<section class="wz-card">
						<CardHead title={t('Verification Level')} sub={t('Determines which service lines you can order')}><Badge tone={advanced ? 'success' : 'info'} text={t(advanced ? 'Advanced' : 'Basic')} /></CardHead>
						<div class="lv-head"><span class="lv-ic" class:ok={advanced}><Icon name="shield-check" class="wz-icon" /></span><div><b>{t(advanced ? 'Advanced Verified' : 'Basic Verified')}</b><span>{t(advanced ? 'All service lines can be ordered.' : 'Can order Wise Managed.')}</span></div></div>
						<div class="lv-lines">
							<div class="on"><Icon name="circle-check" class="wz-icon" />Wise Managed</div>
							<div class={advanced ? 'on' : 'off'}><Icon name={advanced ? 'circle-check' : 'lock'} class="wz-icon" />Wise Cloud</div>
							<div class={advanced ? 'on' : 'off'}><Icon name={advanced ? 'circle-check' : 'lock'} class="wz-icon" />Wise Network</div>
						</div>
						{#if !advanced}<div class="row-end" style="margin-top: 12px"><a class="wz-btn wz-btn--primary" href="{base}/user/verification" style="color: var(--primary-ink)"><Icon name="shield-check" class="wz-icon" />{t('Complete Advanced Verification')}</a></div>{/if}
					</section>
					<section class="wz-card">
						<CardHead title={t('Company Profile')} sub={t('Changes are verified by a Wise Zone admin')} />
						<dl class="kv kv-r" style="grid-template-columns: auto minmax(0, 1fr)">
							<dt>{t(co.customer_type === 'IND' ? 'Name' : 'Company')}</dt><dd>{co.company_name}</dd>
							<dt>{t('Customer ID')}</dt><dd>{co.customer_code}</dd>
							{#if co.npwp}<dt>NPWP</dt><dd>{co.npwp}</dd>{/if}
							{#if co.address}<dt>{t('Address')}</dt><dd>{co.address}{#if co.city}<br />{[co.city, co.province].filter(Boolean).join(', ')} {co.postal_code ?? ''}{/if}</dd>{/if}
							{#if co.phone}<dt>{t('Phone')}</dt><dd>{co.phone}</dd>{/if}
						</dl>
						<div class="row-end"><a class="wz-btn wz-btn--outline wz-btn--sm" href="{base}/user/tickets/new?category=GENERAL"><Icon name="pencil" class="wz-icon" />{t('Request Data Change')}</a></div>
					</section>
					<section class="wz-card">
						<CardHead title="PIC" />
						<ul class="wz-list">
							{#each co.contacts as c (c.contact_type)}
								<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{c.name}</p><p class="wz-lrow__meta">{t(ROLE[c.contact_type] ?? c.contact_type)} · {[c.email, c.phone].filter(Boolean).join(' · ')}</p></div><div class="wz-lrow__end"><button class="wz-iconbtn" type="button" aria-label="{t('Edit PIC')} {c.name}" onclick={() => openContacts([c.contact_type.toLowerCase()])}><Icon name="pencil" class="wz-icon" /></button></div></div></li>
							{/each}
						</ul>
						{#each [['billing', 'technical', 'admin', 'legal'].filter((r) => !co.contacts.some((k) => k.contact_type === r.toUpperCase() && k.name))] as missing}
							{#if missing.length}<div class="row-end" style="margin-top: 8px"><button class="wz-btn wz-btn--ghost wz-btn--sm" type="button" onclick={() => openContacts(missing)}><Icon name="plus" class="wz-icon" />{t('PIC')}</button></div>{/if}
						{/each}
					</section>

				{:else if me}
					<section class="wz-card">
						<CardHead title={t('Profile')} sub={t('Email and level are changed by an Administrator')}>
							{#if newName === null}<button class="wz-iconbtn" type="button" aria-label={t('Edit name')} onclick={() => (newName = me.name)}><Icon name="pencil" class="wz-icon" /></button>{/if}
						</CardHead>
						<form class="stack" onsubmit={saveName}>
							{#if newName !== null}
								<!-- svelte-ignore a11y_autofocus -->
								<label class="wz-field"><span class="wz-label">{t('Name')}</span><input placeholder="John Doe" class="wz-input" maxlength="100" required autofocus bind:value={newName} /></label>
							{/if}
							<dl class="kv kv-r" style="grid-template-columns: auto minmax(0, 1fr); margin: 0">
								{#if newName === null}<dt>{t('Name')}</dt><dd>{me.name}</dd>{/if}
								<dt>Email</dt><dd>{me.email}</dd>
								{#if me.level}<dt>{t('Level')}</dt><dd>{t(me.level.charAt(0) + me.level.slice(1).toLowerCase())}</dd>{/if}
								{#if me.divisions?.length}<dt>{t('Divisions')}</dt><dd>{me.divisions.map((x) => t(x)).join(', ')}</dd>{/if}
							</dl>
							{#if newName !== null}
								<div class="row-end">
									<button class="wz-btn wz-btn--outline" type="button" onclick={() => (newName = null)}>{t('Cancel')}</button>
									<button class="wz-btn wz-btn--primary" type="submit" disabled={busy === 'name' || !newName.trim() || newName.trim() === me.name}><Icon name="check" class="wz-icon" />{t('Save')}</button>
								</div>
							{/if}
						</form>
					</section>
					<section class="wz-card">
						<CardHead title={t('Signature Template')}><Badge tone={d.has_signature ? 'success' : 'neutral'} text={t(d.has_signature ? 'Saved' : 'Not Set')} /></CardHead>
						<div class="stack">
							{#if d.has_signature}<div class="sig"><img src="/account/signature?v={sigBust}" alt={t('Your signature')} style="max-height: 96px; max-width: 100%" /></div>{/if}
							<p class="muted" style="margin: 0">{t('Printed only on documents you approve. Kept private.')}</p>
							<p class="wz-hint">{t('Use a PNG with a transparent background.')}</p>
							<div class="row-end">
								{#if d.has_signature}<button class="wz-btn wz-btn--danger-ghost" type="button" onclick={() => (sigDelOpen = true)}>{t('Remove')}</button>{/if}
								<label class="wz-btn wz-btn--outline" aria-disabled={busy === 'sig'}><Icon name="signature" class="wz-icon" />{t(d.has_signature ? 'Change Signature' : 'Upload Signature')}<input type="file" accept="image/png" hidden onchange={uploadSig} /></label>
							</div>
						</div>
					</section>
					{@render prefs()}
				{/if}
			</div>
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Change Password')} />
					<form class="stack" onsubmit={savePassword}>
						<label class="wz-field"><span class="wz-label">{t('Current Password')}</span><PasswordInput name="current" bind:value={pw.current} /></label>
						<div class="wz-field">
							<label class="wz-label" for="pw-new">{t('New Password')}</label>
							<PasswordInput id="pw-new" name="password" autocomplete="new-password" bind:value={pw.password} />
							{#if pw.password}
								<div style="display: grid; grid-template-columns: repeat(4, 1fr); gap: 4px; margin-top: 8px" aria-hidden="true">
									{#each [1, 2, 3, 4] as n (n)}<span style="height: 4px; border-radius: 999px; background: {Math.min(score, 4) >= n ? tone : 'var(--line)'}"></span>{/each}
								</div>
								<p class="cap" style="margin: 6px 0 0">{t(strength)}</p>
							<ul class="pw-req" aria-label={t('Password requirements')}>
								{#each rules as [ok, label] (label)}<li class:ok><Icon name={ok ? 'circle-check' : 'circle'} class="wz-icon" /><span>{t(label)}</span></li>{/each}
								<li class:ok={special} style="grid-column: 1 / -1"><Icon name={special ? 'circle-check' : 'circle'} class="wz-icon" /><span>{t('Special character')} <i>({t('optional')})</i></span></li>
							</ul>
							{/if}
						</div>
						<div class="wz-field">
							<label class="wz-label" for="pw-confirm">{t('Confirm New Password')}</label>
							<PasswordInput id="pw-confirm" name="confirm" autocomplete="new-password" bind:value={pw.confirm} />
							{#if pw.confirm}
								{#if pw.confirm === pw.password}<p class="pw-match"><Icon name="circle-check" class="wz-icon" />{t('Passwords match')}</p>
								{:else}<p class="pw-match" style="color: var(--danger)"><Icon name="alert-circle" class="wz-icon" />{t('Passwords do not match')}</p>{/if}
							{/if}
						</div>
						<p class="cap">{t('Other devices are signed out after the change.')}</p>
						<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={!canSave || busy === 'pw'}><Icon name="lock" class="wz-icon" />{t('Update Password')}</button></div>
					</form>
				</section>
				<section class="wz-card" id="twofa">
					<CardHead title={t('Two-Factor Authentication')}><Badge tone={d.totp_since ? 'success' : 'neutral'} text={t(d.totp_since ? 'On' : 'Off')} /></CardHead>
					{#if codes.length}
						<div class="stack">
							<WzBanner tone="warning" title={t('Save these recovery codes')}>{t('Each code works once if you lose your phone. They are shown only once.')}</WzBanner>
							<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; font-family: ui-monospace, monospace; font-size: 14px">{#each codes as c (c)}<span class="wz-chip" style="justify-content: center; padding: 6px">{c}</span>{/each}</div>
							<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" onclick={() => navigator.clipboard?.writeText(codes.join('\n'))}><Icon name="copy" class="wz-icon" />{t('Copy')}</button><button class="wz-btn wz-btn--primary" type="button" onclick={() => (codes = [])}>{t('I have saved them')}</button></div>
						</div>
					{:else if d.totp_since}
						<div class="stack">
							<p class="muted" style="margin: 0">{t('On since')} {datetime(d.totp_since)} · {d.recovery_left} {t('recovery codes left.')}</p>
							{#if d.require_2fa}<p class="cap" style="margin: 0">{t('Required for staff accounts; ask an admin to reset it if you lose your phone.')}</p>{/if}
							<div class="row-end">
								{#if !d.require_2fa}<button class="wz-btn wz-btn--danger-ghost" type="button" onclick={() => (offOpen = true)}>{t('Turn Off')}</button>{/if}
								<button class="wz-btn wz-btn--outline" type="button" onclick={() => { recPw = ''; recOpen = true; }}><Icon name="key" class="wz-icon" />{t('Recovery Codes')}</button>
							</div>
						</div>
					{:else if d.setup}
						<form class="stack" onsubmit={confirmTwofa}>
							<p class="muted" style="margin: 0">{t('1. Scan this QR code with Google Authenticator, Microsoft Authenticator, 1Password or a similar app.')}</p>
							<div style="display: grid; place-items: center; background: #fff; border-radius: 12px; padding: 12px; width: fit-content; margin: 0 auto">{@html d.qr}</div>
							<p class="cap" style="overflow-wrap: anywhere">{t('Or enter this key manually:')} <span class="code">{d.setup}</span></p>
							<label class="wz-field"><span class="wz-label">{t('2. Enter the 6-digit code from the app to confirm.')}</span><input placeholder="123456" class="wz-input" inputmode="numeric" autocomplete="one-time-code" maxlength="6" pattern="[0-9]{'{'}6{'}'}" required bind:value={code} /></label>
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy === '2fa' || code.length !== 6}><Icon name="shield-check" class="wz-icon" />{t('Turn On')}</button></div>
						</form>
					{:else}
						<div class="stack">
							<p class="muted" style="margin: 0">{t('Sign-in requires a 6-digit code from an authenticator app on your phone (Google Authenticator, Authy, etc.).')}</p>
							<div class="row-end"><button class="wz-btn wz-btn--primary" type="button" disabled={busy === '2fa'} onclick={startTwofa}><Icon name="shield-check" class="wz-icon" />{t('Turn On 2FA')}</button></div>
						</div>
					{/if}
				</section>
				{#if co}{@render prefs()}{/if}
			</div>
		</div>
		{#if co}
			<section class="wz-card r-center">
						<CardHead title={t('Company Documents')} sub="{verifiedDocs} {t('of')} {co.documents.length} {t('documents verified')}" />
						<ul class="wz-list doc-grid">
							{#each co.documents as x, i (i)}
								{@const s = DOC_ST[x.status] ?? ['neutral', x.status]}
								<li><div class="wz-lrow"><div style="min-width: 0"><p class="wz-lrow__title">{t(DOC[x.doc_type] ?? x.doc_type)}</p><p class="wz-lrow__meta fm"><span class="fn" title={x.original_name}>{x.original_name}</span><span class="fx">&nbsp;· {filesize(x.file_size)}</span></p>{#if x.review_note}<p class="wz-lrow__meta">{x.review_note}</p>{/if}</div><div class="wz-lrow__end"><Badge tone={s[0]} text={t(s[1])} /></div></div></li>
							{/each}
						</ul>
					</section>
		{/if}
		{#if co}<ContactsDialog bind:open={contactsOpen} only={contactRoles} contacts={co.contacts} onsaved={() => pd.load(true)} />{/if}
	{/if}
</div>

<WzDialog bind:open={recOpen} icon="key" title={t('Make new recovery codes?')} desc={t('The old codes stop working. Enter your password to confirm.')} yes={t('Make New Codes')} busy={busy === '2fa'} onconfirm={newCodes}>
	<label class="wz-field"><span class="wz-label">{t('Password')}</span><PasswordInput bind:value={recPw} /></label>
</WzDialog>

<WzDialog bind:open={offOpen} danger title={t('Turn off two-factor authentication?')} desc={t('Enter your password to confirm.')} yes={t('Turn Off')} busy={busy === '2fa'} onconfirm={disableTwofa}>
	<label class="wz-field"><span class="wz-label">{t('Password')}</span><PasswordInput bind:value={offPw} /></label>
</WzDialog>
<WzDialog bind:open={sigDelOpen} danger title={t('Remove your signature?')} yes={t('Remove')} onconfirm={deleteSig} />
