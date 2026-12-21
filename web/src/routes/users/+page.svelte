<script lang="ts">
	/*
	 * KONTRAK LAYOUT — halaman Users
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
	import { getJson, postForm } from '$lib/api';
	import { t, dateTime } from '$lib/i18n.svelte';
	import { toast } from '$lib/toast.svelte';
	import { session } from '$lib/session.svelte';
	import type { UsersPayload, StaffRow, CustomerRow, InvitationRow } from '$lib/users';
	import { LEVEL_SHORT, DIVISION_SHORT, DIVISION_TONE, needsDivisions } from '$lib/users';
	import Button from '$lib/components/Button.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Dialog from '$lib/components/Dialog.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Segmented from '$lib/components/Segmented.svelte';
	import PersonRow from '$lib/components/PersonRow.svelte';
	import Icon from '$lib/components/Icon.svelte';

	// ---------- state ----------
	let data = $state<UsersPayload | null>(null);
	let loading = $state(true);
	let failed = $state(false);
	let query = $state('');
	let busy = $state<string | null>(null);

	let tab = $state(page.url.searchParams.get('tab') === 'customers' ? 'customers' : 'staff');
	let view = $state(['invites', 'archived'].includes(page.url.searchParams.get('view') ?? '') ? (page.url.searchParams.get('view') as string) : 'active');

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
	let inviteOpen = $state(false);
	let inviteLink = $state<string | null>(null);
	let form = $state({ name: '', email: '', level: '', divisions: [] as string[], password: '', customer_type: 'ENT', display_name: '' });
	let formError = $state('');

	// ---------- derived ----------
	const canStaff = $derived(data?.can.staff ?? false);
	const canCustomers = $derived(data?.can.customers ?? false);
	const q = $derived(query.trim().toLowerCase());
	const staff = $derived((data?.staff ?? []).filter((s) => !q || `${s.full_name} ${s.email}`.toLowerCase().includes(q)));
	// Saringan pelanggan aktif (kanvas): Terverifikasi · Verifikasi Lanjutan · Menunggu Verifikasi · Ditangguhkan · Semua.
	let vfilter = $state(page.url.searchParams.get('f') ?? 'verified');
	const VF: Record<string, (c: CustomerRow) => boolean> = {
		verified: (c) => c.status === 'VERIFIED',
		advanced: (c) => c.advanced_pending,
		pending: (c) => c.status === 'PENDING_VERIFICATION',
		suspended: (c) => c.status === 'SUSPENDED',
		all: () => true
	};
	const allCustomers = $derived((data?.customers ?? []).filter((c) => !q || `${c.name} ${c.verified_email} ${c.customer_code}`.toLowerCase().includes(q)));
	const customers = $derived(view === 'active' ? allCustomers.filter(VF[vfilter] ?? VF.all) : allCustomers);
	const vfOptions = $derived([
		{ value: 'verified', label: t('Verified'), count: allCustomers.filter(VF.verified).length },
		{ value: 'advanced', label: t('Advanced Verification'), count: allCustomers.filter(VF.advanced).length },
		{ value: 'pending', label: t('Pending Verification'), count: allCustomers.filter(VF.pending).length },
		{ value: 'suspended', label: t('Suspended'), count: allCustomers.filter(VF.suspended).length },
		{ value: 'all', label: t('All') }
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
	const count = $derived(tab === 'staff' ? staff.length : view === 'invites' ? invitations.length : customers.length);
	const levelOptions = $derived((data?.levels ?? []).filter((l) => data?.grantable.includes(l.code)));
	const isSuper = $derived(data?.can.superuser ?? false);

	// ---------- data ----------
	async function load(silent = false) {
		if (!silent) loading = true;
		failed = false;
		try {
			data = await getJson<UsersPayload>(`/api/v1/users?view=${view}`);
			if (tab === 'staff' && !data.can.staff) tab = 'customers';
			if (tab === 'customers' && !data.can.customers) tab = 'staff';
		} catch {
			failed = true;
		} finally {
			loading = false;
		}
	}
	onMount(() => load());

	function syncUrl() {
		const u = new URL(page.url);
		u.searchParams.set('tab', tab);
		if (tab === 'customers') u.searchParams.set('view', view);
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
	}
	function openLevel(s: StaffRow) {
		levelFor = s;
		levelValue = s.staff_level ?? '';
		divisionsValue = [...s.divisions];
	}
	function askConfirm(c: NonNullable<typeof confirmFor>) { confirmFor = c; }
	function openAdd() {
		formError = '';
		form = { name: '', email: '', level: '', divisions: [], password: data?.suggested_password ?? '', customer_type: 'ENT', display_name: '' };
		if (tab === 'staff') addOpen = true;
		else { inviteLink = null; inviteOpen = true; }
	}
	async function submitStaff(e: SubmitEvent) {
		e.preventDefault();
		formError = '';
		if (needsDivisions(form.level) && form.divisions.length === 0) { formError = t('Managers and staff need at least one division; access adds up.'); return; }
		const res = await run('add', '/backend/users/staff', { name: form.name, email: form.email, level: form.level, divisions: form.divisions, password: form.password });
		if (res.ok) addOpen = false; else formError = res.message ?? '';
	}
	async function submitInvite(e: SubmitEvent) {
		e.preventDefault();
		formError = '';
		const res = await run('invite', '/backend/invitations', { customer_type: form.customer_type, display_name: form.display_name, email: form.email });
		if (res.ok && typeof res.link === 'string') inviteLink = res.link; else if (!res.ok) formError = res.message ?? '';
	}
	async function copy(text: string) {
		try { await navigator.clipboard.writeText(text); toast(t('Copied.')); } catch { toast(t('Copy failed — select the text and copy it.'), 'error'); }
	}
	const inviteTone = (s: string) => (s === 'Accepted' ? 'success' : s === 'Revoked' ? 'neutral' : s === 'Expired' ? 'danger' : 'info');
	const statusTone = (s: string) => (s === 'VERIFIED' ? 'success' : s === 'PENDING_VERIFICATION' ? 'warning' : 'danger');
	const statusLabel = (s: string) => ({ VERIFIED: 'Verified', PENDING_VERIFICATION: 'Pending Verification', SUSPENDED: 'Suspended', REJECTED: 'Rejected' })[s] ?? s;
</script>

<svelte:head><title>{tab === 'staff' ? t('Staff Accounts') : t('Customers')} · Wise Zone</title></svelte:head>

<section class="flex flex-col gap-4 rounded-3xl border border-line bg-surface p-4 shadow-sm md:gap-5 md:p-5">
	<!-- Card head: tabs left, search + main action right; wraps instead of overlapping. -->
	<div class="flex flex-wrap items-center gap-3">
		<!-- Pelanggan dan Akun Staf = dua menu terpisah (kanvas); tab dipilih dari URL, tanpa tombol pindah. -->

		<div class="flex w-full min-w-0 flex-wrap items-center gap-2 md:ml-auto md:w-auto md:flex-nowrap">
			<label class="flex min-h-11 min-w-0 flex-1 items-center gap-2 rounded-xl border border-line-strong bg-surface px-3 focus-within:border-primary md:min-h-10 md:w-64 md:flex-none">
				<span class="sr-only">{t('Search')}</span>
				<Icon name="search" class="size-4 text-ink-3" />
				<input
					type="search"
					bind:value={query}
					placeholder={tab === 'staff' ? t('Name or email') : t('Name, email or customer ID')}
					class="min-w-0 flex-1 self-stretch bg-transparent text-sm text-ink placeholder:text-ink-3 focus:outline-none"
				/>
			</label>
			{#if tab === 'staff' && canStaff}
				<Button icon="plus" onclick={openAdd} class="max-md:flex-1">{t('Add Staff')}</Button>
			{:else if tab === 'customers' && canCustomers && view !== 'archived'}
				<Button icon="plus" onclick={openAdd} class="max-md:flex-1">{t('Invite Client')}</Button>
			{/if}
		</div>
	</div>

	{#if tab === 'customers'}
		<div class="flex flex-wrap items-center gap-3">
			<Segmented options={viewOptions} bind:value={view} label={t('Customers')} onchange={onView} />
			<span class="text-[12.5px] text-ink-3">{count} {view === 'invites' ? t('invitations') : t('customers')}</span>
		</div>
		{#if view === 'active'}<Segmented options={vfOptions} bind:value={vfilter} label={t('Verification')} />{/if}
	{:else if data}
		<p class="text-[12.5px] text-ink-3">{count} {t('accounts')}</p>
	{/if}

	<!-- List -->
	{#if loading}
		<ul class="flex flex-col gap-2" aria-busy="true" aria-label={t('Loading')}>
			{#each Array(5) as _, i (i)}
				<li class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-4 gap-y-2 rounded-2xl border border-line bg-surface-2 px-4 py-3">
					<div class="h-5 w-28 animate-pulse rounded-full bg-hover"></div>
					<div class="h-5 w-24 animate-pulse justify-self-end rounded bg-hover"></div>
					<div class="h-4 w-48 max-w-full animate-pulse rounded bg-hover"></div>
					<div class="row-span-2 h-8 w-40 animate-pulse self-end justify-self-end rounded-lg bg-hover max-md:hidden"></div>
					<div class="h-3 w-36 animate-pulse rounded bg-hover"></div>
				</li>
			{/each}
		</ul>
	{:else if failed}
		<EmptyState icon="alert-triangle" title={t('Could not load this list')} text={t('Check your connection and try again.')}>
			{#snippet action()}<Button variant="outline" icon="refresh" onclick={() => load()}>{t('Try Again')}</Button>{/snippet}
		</EmptyState>
	{:else if tab === 'staff'}
		{#if staff.length === 0}
			<EmptyState icon={q ? 'search' : 'users'} title={q ? t('No staff match your search') : t('No staff yet')} text={q ? t('Try another name or email.') : t('Add the first staff account.')} />
		{:else}
			<ul class="flex flex-col gap-2">
				{#each staff as s (s.id)}
					{@const editable = isSuper || ['MANAGER', 'STAFF'].includes(s.staff_level ?? '')}
					<PersonRow name={s.full_name || s.email} email={s.email} muted={s.disabled}>
						{#snippet tags()}
							<Badge tone="info">{t(LEVEL_SHORT[s.staff_level ?? ''] ?? s.staff_level ?? '')}</Badge>
							{#each s.divisions as d (d)}<Badge tone={DIVISION_TONE[d] ?? 'neutral'}>{t(DIVISION_SHORT[d] ?? d)}</Badge>{/each}
						{/snippet}
						{#snippet sub()}
							{s.last_sign_in_at ? `${t('Last sign-in')} ${dateTime(s.last_sign_in_at)}` : t('Never signed in')}
							{#if s.disabled}<span class="font-semibold text-danger"> · {t('Disabled')}</span>{/if}
							{#if s.totp}<span class="font-semibold text-success"> · 2FA</span>{/if}
						{/snippet}
						{#snippet actions()}
							<Button variant="link" size="sm" icon="key" onclick={() => openPassword(s.id, s.email, s.totp, '/backend/users?tab=staff')}>{t('Password')}</Button>
							{#if editable}<Button variant="link" size="sm" icon="users" onclick={() => openLevel(s)}>{t('Level')}</Button>{/if}
							{#if editable && s.staff_level !== 'ADMINISTRATOR' && s.id !== data?.me}
								{#if s.disabled}
									<Button variant="link" size="sm" loading={busy === `act-${s.id}`} onclick={() => run(`act-${s.id}`, `/backend/users/${s.id}/active`, { active: 'true' })}>{t('Enable')}</Button>
								{:else}
									<Button variant="danger-link" size="sm" icon="ban"
										onclick={() => askConfirm({ title: t('Disable this account?'), text: `${s.email} — ${t('They are signed out immediately.')}`, action: t('Disable'), url: `/backend/users/${s.id}/active`, data: { active: 'false' }, danger: true })}>{t('Disable')}</Button>
								{/if}
							{/if}
						{/snippet}
					</PersonRow>
				{/each}
			</ul>
		{/if}
	{:else if view === 'invites'}
		{#if invitations.length === 0}
			<EmptyState icon={q ? 'search' : 'mail'} title={q ? t('No invitations match your search') : t('No invitations yet')} text={q ? '' : t('Invite a client to register on the portal.')} />
		{:else}
			<ul class="flex flex-col gap-2">
				{#each invitations as i (i.id)}
					<PersonRow name={i.display_name} email={i.email} muted={i.state === 'Revoked'}>
						{#snippet tags()}
							<Badge tone={inviteTone(i.state)}>{t(i.state)}</Badge>
							<span class="text-[12.5px] font-semibold text-ink-2">{i.customer_type}</span>
						{/snippet}
						{#snippet sub()}{t('Sent')} {dateTime(i.created_at)}{#if i.earlier} · {i.earlier} {t('earlier invitation(s) replaced')}{/if}{/snippet}
						{#snippet actions()}
							{#if i.state === 'Awaiting sign-up'}
								<Button variant="danger-link" size="sm" icon="x"
									onclick={() => askConfirm({ title: t('Revoke this invitation?'), text: i.email, action: t('Revoke'), url: `/backend/invitations/${i.id}/revoke`, data: {}, danger: true })}>{t('Revoke')}</Button>
							{/if}
						{/snippet}
					</PersonRow>
				{/each}
			</ul>
		{/if}
	{:else}
		{#if customers.length === 0}
			<EmptyState
				icon={q ? 'search' : view === 'archived' ? 'archive' : 'users'}
				title={q ? t('No customers match your search') : view === 'archived' ? t('No archived customers') : t('No customers yet')}
				text={q ? '' : view === 'archived' ? '' : t('Customers appear here after they register.')}
			/>
		{:else}
			<ul class="flex flex-col gap-2">
				{#each customers as c (c.id)}
					<PersonRow name={c.name} email={c.verified_email} muted={!!c.archived_at}>
						{#snippet tags()}
							{#if c.archived_at}<Badge>{t('Archived')}</Badge>{:else}<Badge tone={statusTone(c.status)}>{t(statusLabel(c.status))}</Badge>{/if}
							{#if c.verification_level && LEVEL[c.verification_level]}<Badge tone={c.verification_level === 'ADVANCED' ? 'success' : 'info'}>{t(LEVEL[c.verification_level])}</Badge>{/if}
							{#if c.advanced_pending}<Badge tone="warning">{t('Documents to review')}</Badge>{/if}
							<a class="text-[13px] font-semibold text-ink-2 hover:underline" href="/backend/customers/{c.id}" data-sveltekit-reload>{c.customer_code}</a>
						{/snippet}
						{#snippet sub()}
							{#if c.archived_at}{t('Archived')} {dateTime(c.archived_at)}{:else if c.last_sign_in_at}{t('Last sign-in')} {dateTime(c.last_sign_in_at)}{:else}{t('Never signed in')}{/if}
						{/snippet}
						{#snippet actions()}
							{#if c.archived_at}
								<Button variant="outline" size="sm" icon="refresh"
									onclick={() => askConfirm({ title: t('Restore this customer?'), text: `${c.customer_code} — ${t('Login is re-enabled; suspended services stay suspended.')}`, action: t('Restore'), url: `/backend/customers/${c.id}/archive`, data: { archive: 'false' }, danger: false })}>{t('Restore')}</Button>
							{:else}
								<Button variant="link" size="sm" icon="key" onclick={() => openPassword(c.user_id, c.verified_email, true, '/backend/users?tab=customers')}>{t('Password')}</Button>
								<Button variant="danger-link" size="sm" icon="archive" onclick={() => { archiveFor = c; archiveCode = ''; }}>{t('Archive')}</Button>
							{/if}
						{/snippet}
					</PersonRow>
				{/each}
			</ul>
		{/if}
	{/if}
</section>

<!-- Password -->
<Dialog open={!!pwFor} title={t('Password')} description={pwFor?.email} onclose={() => (pwFor = null)}>
	{#if pwFor}
		{@const f = pwFor}
		<form class="flex flex-col gap-2" onsubmit={(e) => { e.preventDefault(); run('pw', `/backend/users/${f.userId}/password`, { password: pwValue, back: f.back }, () => (pwFor = null)); }}>
			<label for="pw-new" class="text-[13px] font-semibold">{t('Set a New Password')}</label>
			<div class="flex min-w-0 gap-2">
				<input id="pw-new" bind:value={pwValue} minlength="8" maxlength="72" required autocomplete="off" spellcheck="false"
					class="min-h-11 min-w-0 flex-1 rounded-xl border border-line-strong bg-surface px-3 font-mono text-sm focus:border-primary focus:outline-none md:min-h-10" />
				<Button variant="outline" icon="copy" onclick={() => copy(pwValue)}>{t('Copy')}</Button>
			</div>
			<p class="text-[12.5px] text-ink-3">{t('Generated to meet the password rule. Share it securely.')}</p>
			<div class="flex justify-end"><Button type="submit" icon="check" loading={busy === 'pw'}>{t('Set Password')}</Button></div>
		</form>
		<div class="mt-5 flex flex-col gap-2 border-t border-line pt-4">
			<p class="text-[13px] font-semibold">{t('Or let them choose')}</p>
			<div class="flex flex-wrap gap-2">
				<Button variant="outline" icon="mail" loading={busy === 'link'} onclick={() => run('link', `/backend/users/${f.userId}/reset-link`, { back: f.back }, () => (pwFor = null))}>{t('Email Reset Link')}</Button>
				{#if f.totp}
					<Button variant="danger-ghost" icon="shield-lock" loading={busy === '2fa'} onclick={() => run('2fa', `/backend/users/${f.userId}/reset-2fa`, { back: f.back }, () => (pwFor = null))}>{t('Reset 2FA')}</Button>
				{/if}
			</div>
		</div>
	{/if}
</Dialog>

<!-- Level -->
<Dialog open={!!levelFor} title={t('Level')} description={levelFor?.email} onclose={() => (levelFor = null)}>
	{#if levelFor}
		{@const s = levelFor}
		<form id="level-form" class="flex flex-col gap-4" onsubmit={(e) => {
			e.preventDefault();
			if (needsDivisions(levelValue) && divisionsValue.length === 0) { toast(t('Managers and staff need at least one division; access adds up.'), 'error'); return; }
			run('level', `/backend/users/${s.id}/roles`, { level: levelValue, divisions: needsDivisions(levelValue) ? divisionsValue : [] }, () => (levelFor = null));
		}}>
			<fieldset class="flex flex-col gap-1.5">
				<legend class="mb-1 text-[13px] font-semibold">{t('Level')}</legend>
				{#each levelOptions as l (l.code)}
					<label class="flex min-h-11 cursor-pointer items-center gap-3 rounded-xl border border-line px-3 has-checked:border-primary has-checked:bg-primary-soft md:min-h-10">
						<input type="radio" name="level" value={l.code} bind:group={levelValue} class="size-4 accent-[var(--primary)]" />
						<span class="min-w-0 truncate text-[13.5px]">{l.label}</span>
					</label>
				{/each}
			</fieldset>
			{#if needsDivisions(levelValue)}
				<fieldset class="flex flex-col gap-1.5">
					<legend class="mb-1 text-[13px] font-semibold">{t('Divisions')}</legend>
					<div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
						{#each data?.divisions ?? [] as d (d.code)}
							<label class="flex min-h-11 cursor-pointer items-center gap-3 rounded-xl border border-line px-3 has-checked:border-primary has-checked:bg-primary-soft md:min-h-10">
								<input type="checkbox" value={d.code} bind:group={divisionsValue} class="size-4 accent-[var(--primary)]" />
								<span class="min-w-0 truncate text-[13.5px]">{d.label}</span>
							</label>
						{/each}
					</div>
					<p class="text-[12.5px] text-ink-3">{t('Managers and staff need at least one division; access adds up.')}</p>
				</fieldset>
			{/if}
		</form>
	{/if}
	{#snippet footer()}
		<Button variant="outline" onclick={() => (levelFor = null)}>{t('Cancel')}</Button>
		<Button type="submit" form="level-form" icon="check" loading={busy === 'level'}>{t('Save Level')}</Button>
	{/snippet}
</Dialog>

<!-- Confirm (disable, revoke, restore) -->
<Dialog open={!!confirmFor} title={confirmFor?.title ?? ''} onclose={() => (confirmFor = null)}>
	<p class="text-[13.5px] break-words text-ink-2">{confirmFor?.text}</p>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (confirmFor = null)}>{t('Cancel')}</Button>
		<Button variant={confirmFor?.danger ? 'danger' : 'primary'} loading={busy === 'confirm'}
			onclick={() => { const c = confirmFor; if (c) run('confirm', c.url, c.data, () => (confirmFor = null)); }}>{confirmFor?.action}</Button>
	{/snippet}
</Dialog>

<!-- Archive customer (type the code to confirm) -->
<Dialog open={!!archiveFor} title={t('Archive this customer?')} description={archiveFor ? `${archiveFor.customer_code} · ${archiveFor.name}` : ''} onclose={() => (archiveFor = null)}>
	<form id="archive-form" class="flex flex-col gap-3" onsubmit={(e) => { e.preventDefault(); const c = archiveFor; if (c) run('archive', `/backend/customers/${c.id}/archive`, { archive: 'true', confirm: archiveCode }, () => (archiveFor = null)); }}>
		<p class="text-[13.5px] text-ink-2">{t('Login is blocked and active services are suspended. Invoices, documents and history are kept.')}</p>
		<label for="arch-code" class="text-[13px] font-semibold">{t('Type')} {archiveFor?.customer_code} {t('to confirm')}</label>
		<input id="arch-code" bind:value={archiveCode} autocomplete="off" required
			class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10" />
	</form>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (archiveFor = null)}>{t('Cancel')}</Button>
		<Button type="submit" form="archive-form" variant="danger" icon="archive" disabled={archiveCode.trim() !== archiveFor?.customer_code} loading={busy === 'archive'}>{t('Archive')}</Button>
	{/snippet}
</Dialog>

<!-- Add staff (side panel on desktop) -->
<Dialog bind:open={addOpen} side title={t('Add Staff')} description={t('The account is active immediately.')}>
	<form id="staff-form" class="flex flex-col gap-4" onsubmit={submitStaff}>
		<label class="flex flex-col gap-1.5"><span class="text-[13px] font-semibold">{t('Full Name')}</span>
			<input bind:value={form.name} minlength="2" maxlength="100" required class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10" /></label>
		<label class="flex flex-col gap-1.5"><span class="text-[13px] font-semibold">{t('Email')}</span>
			<input type="email" bind:value={form.email} required class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10" /></label>
		<label class="flex flex-col gap-1.5"><span class="text-[13px] font-semibold">{t('Level')}</span>
			<select bind:value={form.level} required class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10">
				<option value="" disabled>{t('Choose a level…')}</option>
				{#each levelOptions as l (l.code)}<option value={l.code}>{l.label}</option>{/each}
			</select></label>
		{#if needsDivisions(form.level)}
			<fieldset class="flex flex-col gap-1.5">
				<legend class="mb-1 text-[13px] font-semibold">{t('Divisions')}</legend>
				<div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
					{#each data?.divisions ?? [] as d (d.code)}
						<label class="flex min-h-11 cursor-pointer items-center gap-3 rounded-xl border border-line px-3 has-checked:border-primary has-checked:bg-primary-soft md:min-h-10">
							<input type="checkbox" value={d.code} bind:group={form.divisions} class="size-4 accent-[var(--primary)]" /><span class="min-w-0 truncate text-[13.5px]">{d.label}</span>
						</label>
					{/each}
				</div>
			</fieldset>
		{/if}
		<div class="flex flex-col gap-1.5">
			<label for="staff-pw" class="text-[13px] font-semibold">{t('Initial Password')}</label>
			<div class="flex min-w-0 gap-2">
				<input id="staff-pw" bind:value={form.password} minlength="8" maxlength="72" required autocomplete="off" spellcheck="false"
					class="min-h-11 min-w-0 flex-1 rounded-xl border border-line-strong bg-surface px-3 font-mono text-sm focus:border-primary focus:outline-none md:min-h-10" />
				<Button variant="outline" icon="copy" onclick={() => copy(form.password)}>{t('Copy')}</Button>
			</div>
			<p class="text-[12.5px] text-ink-3">{t('Generated to meet the password rule. Share it securely.')}</p>
		</div>
		{#if formError}<p class="rounded-xl border border-danger/40 bg-danger/10 px-3 py-2 text-[13px] text-danger" role="alert">{formError}</p>{/if}
	</form>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (addOpen = false)}>{t('Cancel')}</Button>
		<Button type="submit" form="staff-form" icon="check" loading={busy === 'add'}>{t('Create Account')}</Button>
	{/snippet}
</Dialog>

<!-- Invite client -->
<Dialog bind:open={inviteOpen} side title={t('Invite Client')} description={t('The client sets a password and completes KYC from a one-time link (valid 14 days).')}>
	{#if inviteLink}
		<div class="flex flex-col gap-3">
			<p class="rounded-xl border border-success/40 bg-success/10 px-3 py-2 text-[13px] text-success">{t('Invitation created. The link is shown only once.')}</p>
			<div class="flex min-w-0 gap-2">
				<input readonly value={inviteLink} class="min-h-11 min-w-0 flex-1 truncate rounded-xl border border-line-strong bg-surface-2 px-3 font-mono text-[12.5px] md:min-h-10" />
				<Button variant="outline" icon="copy" onclick={() => copy(inviteLink ?? '')}>{t('Copy')}</Button>
			</div>
		</div>
	{:else}
		<form id="invite-form" class="flex flex-col gap-4" onsubmit={submitInvite}>
			<label class="flex flex-col gap-1.5"><span class="text-[13px] font-semibold">{t('Account Type')}</span>
				<select bind:value={form.customer_type} class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10">
					<option value="ENT">{t('Corporate (ENT)')}</option><option value="IND">{t('Individual (IND)')}</option>
				</select></label>
			<label class="flex flex-col gap-1.5"><span class="text-[13px] font-semibold">{t('Company / Full Name')}</span>
				<input bind:value={form.display_name} maxlength="200" required class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10" /></label>
			<label class="flex flex-col gap-1.5"><span class="text-[13px] font-semibold">{t('Email')}</span>
				<input type="email" bind:value={form.email} required class="min-h-11 rounded-xl border border-line-strong bg-surface px-3 text-sm focus:border-primary focus:outline-none md:min-h-10" /></label>
			{#if formError}<p class="rounded-xl border border-danger/40 bg-danger/10 px-3 py-2 text-[13px] text-danger" role="alert">{formError}</p>{/if}
		</form>
	{/if}
	{#snippet footer()}
		{#if inviteLink}
			<Button onclick={() => (inviteOpen = false)}>{t('Done')}</Button>
		{:else}
			<Button variant="outline" onclick={() => (inviteOpen = false)}>{t('Cancel')}</Button>
			<Button type="submit" form="invite-form" icon="send" loading={busy === 'invite'}>{t('Create Invitation Link')}</Button>
		{/if}
	{/snippet}
</Dialog>
