<script lang="ts">
	/* Popup "Login untuk melanjutkan": dipakai bila sesi belum ada / habis. Memakai rute masuk yang sama dengan halaman /auth
	 * (captcha, batas percobaan, 2FA). Setelah berhasil, halaman yang dituju langsung tampil. */
	import { gate, getJson, postForm, signedIn } from '$lib/api.svelte';
	import { session, type Me } from '$lib/session.svelte';
	import { t as tr } from '$lib/i18n.svelte';
	import WzDialog from './WzDialog.svelte';

	// Sebelum masuk, bahasa akun belum diketahui: popup memakai Bahasa Indonesia.
	const ID: Record<string, string> = { 'Sign in to continue': 'Masuk untuk melanjutkan', 'Sign in': 'Masuk', Password: 'Kata Sandi', 'Security Check': 'Kode Keamanan', 'Security code': 'Kode keamanan', 'New code': 'Kode baru', 'Forgot password?': 'Lupa kata sandi?', 'Verification Code': 'Kode Verifikasi', 'Something went wrong. Try again.': 'Terjadi kesalahan. Coba lagi.' };
	const t = (s: string) => (session.me ? tr(s) : (ID[s] ?? s));

	let email = $state(''), password = $state(''), captcha = $state(''), code = $state('');
	let step = $state<'login' | 'code'>('login');
	let error = $state(''), busy = $state(false), img = $state(Date.now());

	function fresh() { img = Date.now(); captcha = ''; }
	async function submit() {
		busy = true;
		error = '';
		const res = step === 'login'
			? await postForm('/auth', { email, password, captcha, remember: '1' })
			: await postForm('/auth/2fa', { code });
		busy = false;
		if (!res.message && res.redirect?.startsWith('/auth/2fa')) { step = 'code'; return; }
		if (!res.message && res.redirect && !res.redirect.startsWith('/auth')) {
			password = ''; code = ''; step = 'login'; fresh();
			// Masuk dengan akun lain: muat ulang, jangan teruskan halaman milik akun sebelumnya.
			const before = session.me?.user.id;
			const now = before ? await getJson<Me>('/api/v1/me').catch(() => null) : null;
			if (now && now.user.id !== before) return location.replace(now.home);
			signedIn();
			return;
		}
		error = res.message ?? t('Something went wrong. Try again.');
		if (step === 'login') fresh();
	}
</script>

<WzDialog open={gate.open} title={t('Sign in to continue')} icon="lock" yes={t('Sign in')} {busy} sticky onconfirm={submit}>
	{#if step === 'login'}
		<label class="wz-field"><span class="wz-label">{t('Email')}</span><input placeholder="you@company.com" class="wz-input" type="email" autocomplete="username" required bind:value={email} /></label>
		<label class="wz-field"><span class="wz-label">{t('Password')}</span><input class="wz-input" type="password" autocomplete="current-password" required bind:value={password} /></label>
		<div class="wz-field"><span class="wz-label">{t('Security Check')}</span>
			<div style="display: flex; gap: 8px; align-items: center"><img src="/captcha.svg?{img}" alt={t('Security code')} style="height: 40px; border-radius: 10px" />
				<input class="wz-input" style="text-transform: uppercase; min-width: 0; flex: 1" maxlength="6" placeholder={t('Type the 6 characters')} autocomplete="off" required aria-label={t('Security Check')} bind:value={captcha} />
				<button type="button" class="wz-iconbtn" aria-label={t('New code')} title={t('New code')} onclick={fresh}>↻</button></div>
		</div>
		<a class="cap" href="/forgot-password">{t('Forgot password?')}</a>
	{:else}
		<label class="wz-field"><span class="wz-label">{t('Verification Code')}</span><input placeholder="123456" class="wz-input" inputmode="numeric" autocomplete="one-time-code" required bind:value={code} /></label>
	{/if}
	{#if error}<p class="cap" role="alert" style="color: var(--danger)">{t(error)}</p>{/if}
</WzDialog>
