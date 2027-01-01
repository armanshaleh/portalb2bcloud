<script lang="ts">
	/*
	 * KONTRAK LAYOUT - Pelanggan & Akun Staf (board kanvas users / users-verif / staff / staff-done / staff-off)
	 * Satu kartu: lt-top tab saring + tombol utama (Undang Pelanggan / Tambah Staf) → lt-bar cari + jumlah → daftar
	 *   (pelanggan: wz-lrow; staf: wz-prow dengan lencana level/divisi, aksi Kata Sandi / Level / Nonaktifkan).
	 * Dialog kanvas: kata sandi, level, konfirmasi, arsip (ketik kode), tambah staf, undang pelanggan.
	 * --- catatan lama ---
	 * Mobile (<768): satu kartu; kepala kartu = tab (scroll sendiri) di baris 1, cari + tombol tambah di baris 2
	 *   (flex-wrap, input w-full); baris orang 1 kolom dengan aksi di bawah; form tambah sebagai sheet bawah.
	 * Tablet (768–1023): kepala kartu satu baris bila muat (tab kiri, cari + tombol kanan), turun rapi bila tidak;
	 *   baris orang 2 kolom (nama kanan, aksi kanan bawah); form sebagai dialog tengah; gap-5.
	 * Desktop (≥1024): sama dengan tablet di dalam max-w-7xl; form tambah sebagai panel kanan; hover jelas.
	 * Overlap diantisipasi: tab yang panjang (scroll di dalam tab), kotak cari vs tombol (flex-wrap + min-w-0),
	 *   nama/email panjang (truncate / line-clamp), bubble banyak (flex-wrap), dialog di atas header (top layer).
	 */
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { getJson, postForm } from '$lib/api.svelte';
	import { t, dateTime } from '$lib/i18n.svelte';
	import { date } from '$lib/format';
	import { toast } from '$lib/toast.svelte';
	import { session } from '$lib/session.svelte';
	import type { UsersPayload, StaffRow, CustomerRow, InvitationRow } from '$lib/users';
	import { LEVEL_SHORT, DIVISION_SHORT, DIVISION_TONE, needsDivisions } from '$lib/users';
	import '$lib/pages/users.css';
	import '$lib/pages/staff.css';
	import { setHead } from '$lib/head.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import LtTop from '$lib/wz/LtTop.svelte';
	import WzEmpty from '$lib/wz/WzEmpty.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	// ---------- state ----------
	let data = $state<UsersPayload | null>(null);
	let loading = $state(true);
	let failed = $state(false);
	let query = $state('');
	let busy = $state<string | null>(null);

	let tab = $state(page.url.searchParams.get('tab') === 'customers' ? 'customers' : 'staff');
	let view = $state(['invites', 'invitations', 'archived'].includes(page.url.searchParams.get('view') ?? '') ? (page.url.searchParams.get('view') === 'archived' ? 'archived' : 'invites') : 'active');
	// svelte-ignore state_referenced_locally
	let shown = $state(view);

	// dialogs
	let pwFor = $state<{ userId: string; email: string; totp: boolean; back: string } | null>(null);
	let pwValue = $state('');
	let levelFor = $state<StaffRow | null>(null);
	let levelValue = $state('');
	let divisionsValue = $state<string[]>([]);
	let confirmFor = $state<{ title: string; text: string; action: string; url: string; data: Record<string, string>; danger: boolean } | null>(null);
	let archiveFor = $state<CustomerRow | null>(null);
	let archiveCode = $state('');
	let addOpen = $state(false);
	let pwOpen = $state(false);
	let levelOpen = $state(false);
	let confOpen = $state(false);
	let archOpen = $state(false);
	let inviteOpen = $state(false);
	let inviteLink = $state<string | null>(null);
	let form = $state({ name: '', email: '', level: '', divisions: [] as string[], password: '', customer_type: 'ENT', display_name: '', account_manager: '', employee_code: '', phone: '' });
	let fieldData = $state({ employee_code: '', phone: '' });
	let formError = $state('');

	// ---------- derived ----------
	const canStaff = $derived(data?.can.staff ?? false);
	const canCustomers = $derived(data?.can.customers ?? false);
	const q = $derived(query.trim().toLowerCase());
	// Nama di alamat mengikuti label tab.
	const VIEW_NAMES: Record<string, string> = { advanced: 'advanced-verification', pending: 'pending-verification', invites: 'invitations' };
	const raw = page.url.searchParams.get('view') ?? '';
	const fromUrl = Object.keys(VIEW_NAMES).find((k) => VIEW_NAMES[k] === raw) ?? raw;
	let sfilter = $state(raw === 'disabled' ? 'off' : 'active');
	const staffAll = $derived((data?.staff ?? []).filter((s) => !q || `${s.full_name} ${s.email}`.toLowerCase().includes(q)));
	const staff = $derived(staffAll.filter((s) => (sfilter === 'active' ? !s.disabled : s.disabled)));
	// Saringan pelanggan aktif (kanvas): Terverifikasi, Verifikasi Lanjutan, Menunggu Verifikasi, Ditangguhkan, Semua.
	let vfilter = $state(['advanced', 'pending', 'suspended', 'all'].find((k) => k === (fromUrl === 'active' ? page.url.searchParams.get('f') : fromUrl)) ?? 'verified');
	const VF: Record<string, (c: CustomerRow) => boolean> = {
		verified: (c) => c.status === 'VERIFIED',
		advanced: (c) => c.advanced_pending,
		pending: (c) => c.status === 'PENDING_VERIFICATION',
		suspended: (c) => c.status === 'SUSPENDED',
		all: () => true
	};
	const allCustomers = $derived((data?.customers ?? []).filter((c) => !q || `${c.name} ${c.verified_email} ${c.customer_code}`.toLowerCase().includes(q)));
	const customers = $derived(shown === 'active' ? allCustomers.filter(VF[vfilter] ?? VF.all) : allCustomers);
	const activeCustomers = $derived((data?.active_customers ?? data?.customers ?? []).filter((c) => !q || `${c.name} ${c.verified_email} ${c.customer_code}`.toLowerCase().includes(q)));
	const vfOptions = $derived([
		{ value: 'all', label: t('All'), count: activeCustomers.length },
		{ value: 'verified', label: t('Verified'), count: activeCustomers.filter(VF.verified).length },
		{ value: 'advanced', label: t('Advanced Verification'), count: activeCustomers.filter(VF.advanced).length },
		{ value: 'pending', label: t('Pending Verification'), count: activeCustomers.filter(VF.pending).length },
		{ value: 'suspended', label: t('Suspended'), count: activeCustomers.filter(VF.suspended).length }
	]);
	const LEVEL: Record<string, string> = { BASIC: 'Basic', ADVANCED: 'Advanced' };
	const invitations = $derived((data?.invitations ?? []).filter((i) => !q || `${i.display_name} ${i.email}`.toLowerCase().includes(q)));
	const tabOptions = $derived([
		...(canStaff ? [{ value: 'staff', label: t('Staff'), count: data?.staff.length }] : []),
		...(canCustomers ? [{ value: 'customers', label: t('Customers') }] : [])
	]);
	const viewOptions = $derived([
		{ value: 'active', label: t('Active') },
		{ value: 'invites', label: t('Invitations') },
		{ value: 'archived', label: t('Archived') }
	]);
	let custTab = $state('verified');
	$effect(() => { custTab = view === 'active' ? vfilter : view; });
	$effect(() => setHead(t(tab === 'staff' ? 'Staff Accounts' : 'Customers'), t(tab === 'staff' ? 'Staff, levels & divisions' : 'Customers, verification & invitations')));
	function pickCust(k: string) { if (k === 'invites' || k === 'archived') { view = k; } else { vfilter = k; if (view !== 'active') view = 'active'; else return syncUrl(); } onView(); }
	const count = $derived(tab === 'staff' ? staff.length : shown === 'invites' ? invitations.length : customers.length);
	const levelOptions = $derived((data?.levels ?? []).filter((l) => data?.grantable.includes(l.code)));
	const isSuper = $derived(data?.can.superuser ?? false);

	// ---------- data ----------
	// Daftar yang tampil baru berganti setelah datanya ada, supaya pindah tab tidak memperlihatkan data tab sebelumnya sekejap.
	const cache = new Map<string, UsersPayload>();
	let seq = 0;
	async function load(silent = false) {
		if (!silent && !data) loading = true;
		if (silent) cache.clear(); // sesudah ada perubahan
		failed = false;
		const want = view;
		const n = ++seq;
		const kept = cache.get(want);
		if (kept) { data = kept; shown = want; }
		try {
			const res = await getJson<UsersPayload>(`/api/v1/users?view=${want}`);
			if (n !== seq) return;
			cache.set(want, res);
			data = res;
			shown = want;
			if (tab === 'staff' && !data.can.staff) tab = 'customers';
			if (tab === 'customers' && !data.can.customers) tab = 'staff';
		} catch {
			if (n === seq) failed = true;
		} finally {
			if (n === seq) loading = false;
		}
	}
	onMount(async () => {
		await load();
		// Siapkan tab lain supaya pindah tab langsung tampil.
		for (const v of ['active', 'archived', 'invites']) if (!cache.has(v)) getJson<UsersPayload>(`/api/v1/users?view=${v}`).then((r) => cache.set(v, r)).catch(() => {});
	});

	function syncUrl() {
		const u = new URL(page.url);
		u.searchParams.set('tab', tab);
		u.searchParams.delete('f');
		if (tab === 'customers') u.searchParams.set('view', VIEW_NAMES[view === 'active' ? vfilter : view] ?? (view === 'active' ? vfilter : view));
		else if (sfilter === 'off') u.searchParams.set('view', 'disabled');
		else u.searchParams.delete('view');
		goto(u.pathname + u.search, { replaceState: true, keepFocus: true, noScroll: true });
	}
	function onTab() { query = ''; syncUrl(); }
	function onView() { query = ''; syncUrl(); load(); }

	async function run(key: string, url: string, body: Record<string, string | string[] | boolean | undefined>, after?: () => void) {
		busy = key;
		const res = await postForm(url, body);
		busy = null;
		if (res.message) toast(res.message, res.ok ? 'success' : 'error');
		else if (!res.ok) toast(t('Something went wrong. Try again.'), 'error');
		if (res.ok) {
			after?.();
			await load(true);
		}
		return res;
	}

	// ---------- actions ----------
	function openPassword(userId: string, email: string, totp: boolean, back: string) {
		pwValue = data?.suggested_password ?? '';
		pwFor = { userId, email, totp, back };
		pwOpen = true;
	}
	function openLevel(s: StaffRow) {
		levelFor = s;
		levelValue = s.staff_level ?? '';
		divisionsValue = [...s.divisions];
		fieldData = { employee_code: s.employee_code ?? '', phone: s.phone ?? '' };
		levelOpen = true;
	}
	function askConfirm(c: NonNullable<typeof confirmFor>) { confirmFor = c; confOpen = true; }
	function openAdd() {
		formError = '';
		form = { name: '', email: '', level: '', divisions: [], password: data?.suggested_password ?? '', customer_type: 'ENT', display_name: '', account_manager: '', employee_code: '', phone: '' };
		if (tab === 'staff') addOpen = true;
		else { inviteLink = null; inviteOpen = true; }
	}
	async function submitStaff() {
		formError = '';
		if (needsDivisions(form.level) && form.divisions.length === 0) { formError = t('Managers and staff need at least one division; access adds up.'); return; }
		const res = await run('add', '/backend/users/staff', { name: form.name, email: form.email, level: form.level, divisions: form.divisions, password: form.password, employee_code: form.employee_code, phone: form.phone });
		if (res.ok) addOpen = false; else formError = res.message ?? '';
	}
	async function submitInvite() {
		formError = '';
		const res = await run('invite', '/backend/invitations', { customer_type: form.customer_type, display_name: form.display_name, email: form.email, account_manager: form.account_manager });
		if (res.ok && typeof res.link === 'string') inviteLink = res.link; else if (!res.ok) formError = res.message ?? '';
	}
	async function copy(text: string) {
		try { await navigator.clipboard.writeText(text); toast(t('Copied.')); } catch { toast(t('Copy failed - select the text and copy it.'), 'error'); }
	}
	const inviteTone = (s: string) => (s === 'Accepted' ? 'success' : s === 'Revoked' ? 'neutral' : s === 'Expired' ? 'danger' : 'info');
	const statusTone = (s: string) => (s === 'VERIFIED' ? 'success' : s === 'PENDING_VERIFICATION' ? 'warning' : 'danger');
	const statusLabel = (s: string) => ({ VERIFIED: 'Verified', PENDING_VERIFICATION: 'Pending Verification', SUSPENDED: 'Suspended', REJECTED: 'Rejected' })[s] ?? s;
</script>


<div class="pg-users pg-staff" style="display: contents">
	{#if failed}
		<LoadError retry={() => load()} />
	{:else}
		<section class="wz-card">
			{#if tab === 'staff'}
				<LtTop wide={false} bind:value={sfilter} onchange={syncUrl} items={[{ key: 'active', label: t('Active'), count: staffAll.filter((s) => !s.disabled).length }, { key: 'off', label: t('Disabled'), count: staffAll.filter((s) => s.disabled).length }]}>
					{#if canStaff}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" onclick={openAdd}><Icon name="plus" class="wz-icon" />{t('Staff')}</button>{/if}
				</LtTop>
			{:else}
				<LtTop bind:value={custTab} onchange={pickCust} items={[...vfOptions.map((o) => ({ key: o.value, label: o.label, count: o.count })), { key: 'invites', label: t('Invitations'), count: data?.invitations.length }, { key: 'archived', label: t('Archived'), count: data?.archived_count }]}>
					{#if canCustomers && view !== 'archived'}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" onclick={openAdd}><Icon name="send" class="wz-icon" />{t('Invite Client')}</button>{/if}
				</LtTop>
			{/if}
			<div class="lt-bar"><input class="wz-input" type="search" bind:value={query} placeholder={tab === 'staff' ? t('Name or email') : t('Company name, ID or email')} aria-label={t('Search')} /><span class="cap" style="flex: none">{count} {tab === 'staff' ? t('accounts') : view === 'invites' ? t('invitations') : t('customers')}</span></div>
			{#if loading}
				<div class="wz-skel" style="height: 280px; border-radius: 16px"></div>
			{:else if tab === 'staff'}
				{#if staff.length === 0}
					<WzEmpty icon={q ? 'search' : 'users'} title={q ? t('No staff match your search') : t('No staff yet')} text={q ? t('Try another name or email.') : t('Add the first staff account.')} />
				{:else}
					<div class="stack-s">
						{#each staff as s (s.id)}
							{@const editable = isSuper || ['MANAGER', 'STAFF'].includes(s.staff_level ?? '')}
							<div class="wz-prow" style={s.disabled ? 'opacity: .7' : ''}>
								<div class="row" style="gap: 4px"><Badge tone="info" text={t(LEVEL_SHORT[s.staff_level ?? ''] ?? s.staff_level ?? '')} />{#each s.divisions as dv (dv)}<Badge tone={DIVISION_TONE[dv] === 'violet' || DIVISION_TONE[dv] === 'teal' ? 'neutral' : (DIVISION_TONE[dv] ?? 'neutral')} text={t(DIVISION_SHORT[dv] ?? dv)} />{/each}</div>
								<div class="wz-prow__name">{s.full_name || s.email}</div>
								<div class="wz-prow__email">{s.email}</div>
								<div class="wz-prow__sub">{s.last_sign_in_at ? `${t('Last sign-in')} ${dateTime(s.last_sign_in_at)}` : t('Never signed in')}{#if s.disabled}<span style="color: var(--danger); font-weight: 600">{', '}{t('Disabled')}</span>{/if}{#if s.totp}{', '}2FA{/if}</div>
								<div class="wz-prow__actions">
									<button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={() => openPassword(s.id, s.email, s.totp, '/backend/users?tab=staff')}><Icon name="key" class="wz-icon" />{t('Password')}</button>
									{#if editable}<button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={() => openLevel(s)}><Icon name="users" class="wz-icon" />{t('Level')}</button>{/if}
									{#if editable && s.staff_level !== 'ADMINISTRATOR' && s.id !== data?.me}
										{#if s.disabled}<button class="wz-btn wz-btn--link wz-btn--sm" type="button" disabled={busy === `act-${s.id}`} onclick={() => run(`act-${s.id}`, `/backend/users/${s.id}/active`, { active: 'true' })}>{t('Enable')}</button>
										{:else}<button class="wz-btn wz-btn--danger-link wz-btn--sm" type="button" onclick={() => askConfirm({ title: t('Disable this account?'), text: `${s.email} - ${t('They are signed out immediately.')}`, action: t('Disable'), url: `/backend/users/${s.id}/active`, data: { active: 'false' }, danger: true })}><Icon name="ban" class="wz-icon" />{t('Disable')}</button>{/if}
									{/if}
								</div>
							</div>
						{/each}
					</div>
				{/if}
			{:else if shown === 'invites'}
				{#if invitations.length === 0}
					<WzEmpty icon={q ? 'search' : 'mail'} title={q ? t('No invitations match your search') : t('No invitations yet')} text={q ? '' : t('Invite a client to register on the portal.')} />
				{:else}
					<ul class="wz-list">
						{#each invitations as i (i.id)}
							<li><div class="wz-lrow" style={i.state === 'Revoked' ? 'opacity: .7' : ''}><div style="min-width: 0"><p class="wz-lrow__title">{i.display_name}</p><p class="wz-lrow__meta">{i.email}, {i.customer_type}, {t('Sent')} {dateTime(i.created_at)}{#if i.earlier}{', '}{i.earlier} {t('earlier invitation(s) replaced')}{/if}</p></div>
								<div class="wz-lrow__end"><Badge tone={inviteTone(i.state)} text={t(i.state)} />{#if i.state === 'Awaiting sign-up'}<button class="wz-btn wz-btn--danger-link wz-btn--sm" type="button" onclick={() => askConfirm({ title: t('Revoke this invitation?'), text: i.email, action: t('Revoke'), url: `/backend/invitations/${i.id}/revoke`, data: {}, danger: true })}><Icon name="x" class="wz-icon" />{t('Revoke')}</button>{/if}</div></div></li>
						{/each}
					</ul>
				{/if}
			{:else}
				{#if customers.length === 0}
					<WzEmpty icon={q ? 'search' : shown === 'archived' ? 'archive' : 'users'} title={q ? t('No customers match your search') : shown === 'archived' ? t('No archived customers') : t('No customers yet')} text={q || shown === 'archived' ? '' : t('Customers appear here after they register.')} />
				{:else}
					<ul class="wz-list">
						{#each customers as c (c.id)}
							<li><a class="wz-lrow" href="/app/backend/customers/{c.id}" style={c.archived_at ? 'opacity: .75' : ''}><div style="min-width: 0"><p class="wz-lrow__title">{c.name}</p>
								<p class="wz-lrow__meta">{c.customer_code}, {c.customer_type === 'ENT' ? t('enterprise') : t('personal')}, {c.active_services ? `${c.active_services} ${t('active services')}` : t('no services yet')}, {#if c.archived_at}{t('archived')} {date(c.archived_at)}{:else if c.verified_at}{t('verified')} {date(c.verified_at)}{:else}{c.verified_email}{/if}</p></div>
								<div class="wz-lrow__end">
									{#if c.archived_at}<Badge text={t('Archived')} />{:else if c.status !== 'VERIFIED'}<Badge tone={statusTone(c.status)} text={t(statusLabel(c.status))} />{/if}
									{#if c.advanced_pending}<Badge tone="warning" text={t('Documents to review')} />{/if}
									{#if c.verification_level && LEVEL[c.verification_level]}<Badge tone={c.verification_level === 'ADVANCED' ? 'success' : 'info'} text={t(LEVEL[c.verification_level])} />{/if}
								</div></a></li>
						{/each}
					</ul>
				{/if}
			{/if}
		</section>
	{/if}
</div>

<WzDialog bind:open={pwOpen} onclose={() => (pwFor = null)} title={t('Password')} desc={pwFor?.email ?? ''}>
	{#if pwFor}
		{@const f = pwFor}
		<form class="stack-s" onsubmit={(e) => { e.preventDefault(); run('pw', `/backend/users/${f.userId}/password`, { password: pwValue, back: f.back }, () => (pwOpen = false)); }}>
			<label class="wz-field"><span class="wz-label">{t('Set a New Password')}</span><div class="row" style="flex-wrap: nowrap"><input placeholder={t('At least 8 characters')} class="wz-input" bind:value={pwValue} minlength="8" maxlength="72" required autocomplete="off" spellcheck="false" style="font-family: ui-monospace, monospace" /><button class="wz-btn wz-btn--outline" type="button" onclick={() => copy(pwValue)}><Icon name="copy" class="wz-icon" />{t('Copy')}</button></div></label>
			<p class="wz-hint">{t('Generated to meet the password rule. Share it securely.')}</p>
			<div class="row-end"><button class="wz-btn wz-btn--primary" type="submit" disabled={busy === 'pw'}><Icon name="check" class="wz-icon" />{t('Set Password')}</button></div>
		</form>
		<div class="stack-s" style="border-top: 1px solid var(--line); padding-top: 12px">
			<p class="wz-label">{t('Or let them choose')}</p>
			<div class="row">
				<button class="wz-btn wz-btn--outline" type="button" disabled={busy === 'link'} onclick={() => run('link', `/backend/users/${f.userId}/reset-link`, { back: f.back }, () => (pwOpen = false))}><Icon name="mail" class="wz-icon" />{t('Email Reset Link')}</button>
				{#if f.totp}<button class="wz-btn wz-btn--danger-ghost" type="button" disabled={busy === '2fa'} onclick={() => run('2fa', `/backend/users/${f.userId}/reset-2fa`, { back: f.back }, () => (pwOpen = false))}><Icon name="shield-lock" class="wz-icon" />{t('Reset 2FA')}</button>{/if}
			</div>
		</div>
	{/if}
</WzDialog>

<WzDialog bind:open={levelOpen} onclose={() => (levelFor = null)} title={t('Level')} desc={levelFor?.email ?? ''} yes={t('Save Level')} busy={busy === 'level'} onconfirm={() => {
	const s = levelFor; if (!s) return;
	if (needsDivisions(levelValue) && divisionsValue.length === 0) { toast(t('Managers and staff need at least one division; access adds up.'), 'error'); return; }
	run('level', `/backend/users/${s.id}/roles`, { level: levelValue, divisions: needsDivisions(levelValue) ? divisionsValue : [], ...fieldData }, () => (levelOpen = false));
}}>
	<div class="stack-s" role="radiogroup" aria-label={t('Level')}>
		{#each levelOptions as l (l.code)}<label class="check"><input type="radio" value={l.code} bind:group={levelValue} /> {l.label}</label>{/each}
	</div>
	{#if needsDivisions(levelValue)}
		<p class="wz-label">{t('Divisions')}</p>
		<div class="f2">{#each data?.divisions ?? [] as dv (dv.code)}<label class="check"><input type="checkbox" value={dv.code} bind:group={divisionsValue} /> {dv.label}</label>{/each}</div>
		<p class="wz-hint">{t('Managers and staff need at least one division; access adds up.')}</p>
	{/if}
	<div class="f2">
		<label class="wz-field"><span class="wz-label">{t('Employee ID (Optional)')}</span><input placeholder="ATT-0012" class="wz-input" maxlength="30" bind:value={fieldData.employee_code} /></label>
		<label class="wz-field"><span class="wz-label">{t('Mobile No. (Optional)')}</span><input placeholder="+62 812-0000-0000" class="wz-input" type="tel" maxlength="32" bind:value={fieldData.phone} /></label>
	</div>
	<p class="wz-hint">{t('Printed on work orders.')}</p>
</WzDialog>

<WzDialog bind:open={confOpen} onclose={() => (confirmFor = null)} danger={confirmFor?.danger ?? false} title={confirmFor?.title ?? ''} desc={confirmFor?.text ?? ''} yes={confirmFor?.action ?? ''} busy={busy === 'confirm'} onconfirm={() => { const c = confirmFor; if (c) run('confirm', c.url, c.data, () => (confOpen = false)); }} />

<WzDialog bind:open={archOpen} onclose={() => (archiveFor = null)} danger title={t('Archive this customer?')} desc={t('Login is blocked and active services are suspended. Invoices, documents and history are kept.')} code={archiveFor?.customer_code ?? ''} yes={t('Archive')} busy={busy === 'archive'} onconfirm={(code) => { const c = archiveFor; if (c) run('archive', `/backend/customers/${c.id}/archive`, { archive: 'true', confirm: code }, () => (archOpen = false)); }} />

<WzDialog bind:open={addOpen} wide title={t('Add Staff')} desc={t('The account is active immediately.')} yes={t('Create Account')} busy={busy === 'add'} onconfirm={() => submitStaff()}>
	<label class="wz-field"><span class="wz-label">{t('Full Name')}</span><input placeholder="John Doe" class="wz-input" bind:value={form.name} minlength="2" maxlength="100" required /></label>
	<label class="wz-field"><span class="wz-label">{t('Email')}</span><input placeholder="john.doe@example.com" class="wz-input" type="email" bind:value={form.email} required /></label>
	<div class="f2">
		<label class="wz-field"><span class="wz-label">{t('Employee ID (Optional)')}</span><input placeholder="ATT-0012" class="wz-input" maxlength="30" bind:value={form.employee_code} /></label>
		<label class="wz-field"><span class="wz-label">{t('Mobile No. (Optional)')}</span><input placeholder="+62 812-0000-0000" class="wz-input" type="tel" maxlength="32" bind:value={form.phone} /></label>
	</div>
	<label class="wz-field"><span class="wz-label">{t('Level')}</span><select class="wz-input" bind:value={form.level} required><option value="" disabled>{t('Choose a level…')}</option>{#each levelOptions as l (l.code)}<option value={l.code}>{l.label}</option>{/each}</select></label>
	{#if needsDivisions(form.level)}<p class="wz-label">{t('Divisions')}</p><div class="f2">{#each data?.divisions ?? [] as dv (dv.code)}<label class="check"><input type="checkbox" value={dv.code} bind:group={form.divisions} /> {dv.label}</label>{/each}</div>{/if}
	<label class="wz-field"><span class="wz-label">{t('Initial Password')}</span><div class="row" style="flex-wrap: nowrap"><input placeholder={t('At least 8 characters')} class="wz-input" bind:value={form.password} minlength="8" maxlength="72" required autocomplete="off" spellcheck="false" style="font-family: ui-monospace, monospace" /><button class="wz-btn wz-btn--outline" type="button" onclick={() => copy(form.password)}><Icon name="copy" class="wz-icon" />{t('Copy')}</button></div><p class="wz-hint">{t('Generated to meet the password rule. Share it securely.')}</p></label>
	{#if formError}<p class="wz-error" role="alert">{formError}</p>{/if}
</WzDialog>

<WzDialog bind:open={inviteOpen} wide title={t('Invite Client')} desc={t('The client sets a password and completes KYC from a one-time link (valid 14 days).')} yes={inviteLink ? t('Done') : t('Create Invitation Link')} busy={busy === 'invite'} onconfirm={inviteLink ? undefined : () => submitInvite()}>
	{#if inviteLink}
		<p class="wz-banner wz-banner--success" style="margin: 0">{t('Invitation created. The link is shown only once.')}</p>
		<div class="row" style="flex-wrap: nowrap"><input class="wz-input" readonly value={inviteLink} style="font-family: ui-monospace, monospace; font-size: 12.5px" /><button class="wz-btn wz-btn--outline" type="button" onclick={() => copy(inviteLink ?? '')}><Icon name="copy" class="wz-icon" />{t('Copy')}</button></div>
	{:else}
		<label class="wz-field"><span class="wz-label">{t('Account Type')}</span><select class="wz-input" bind:value={form.customer_type}><option value="ENT">{t('Corporate (ENT)')}</option><option value="IND">{t('Individual (IND)')}</option></select></label>
		<label class="wz-field"><span class="wz-label">{t('Company / Full Name')}</span><input placeholder="PT Contoh Jaya" class="wz-input" bind:value={form.display_name} maxlength="200" required /></label>
		<label class="wz-field"><span class="wz-label">{t('Email')}</span><input placeholder="john.doe@example.com" class="wz-input" type="email" bind:value={form.email} required /></label>
		{#if data?.can_assign}<label class="wz-field"><span class="wz-label">{t('Account Manager')}</span><select class="wz-input" bind:value={form.account_manager}><option value="">{t('Myself')}</option>{#each data.managers ?? [] as m (m.id)}{#if m.id !== data.me}<option value={m.id}>{m.name}</option>{/if}{/each}</select></label>{/if}
		{#if formError}<p class="wz-error" role="alert">{formError}</p>{/if}
	{/if}
</WzDialog>
