<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Ringkasan klien
	 * Mobile (<768): banner status (bila ada) → 4 angka grid 2 kolom → grafik → tiket per kategori → profil → kontak →
	 *   dokumen → layanan; semua 1 kolom; form kontak di sheet bawah.
	 * Tablet (768–1023): angka 4 kolom; grafik dan kategori bertumpuk; profil|kontak dan dokumen|layanan 2 kolom; gap-5.
	 * Desktop (≥1024): grafik 2/3 + kategori 1/3; kartu lain 2 kolom; form kontak sebagai panel kanan.
	 * Overlap diantisipasi: nominal besar di kartu angka (truncate + tabular-nums), nilai profil panjang (kv grid minmax(0,1fr)),
	 *   label kategori panjang di bar (truncate), nama file dokumen (truncate), tombol unggah vs badge (flex-wrap).
	 */
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, label, filesize } from '$lib/format';
	import { customerStatus, statusText } from '$lib/status';
	import { postForm, postMultipart } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { session } from '$lib/session.svelte';
	import { PageData } from '$lib/page.svelte';
	import { inputCls, labelCls } from '$lib/ui';
	import Card from '$lib/components/Card.svelte';
	import Stat from '$lib/components/Stat.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Banner from '$lib/components/Banner.svelte';
	import Button from '$lib/components/Button.svelte';
	import Dialog from '$lib/components/Dialog.svelte';
	import Segmented from '$lib/components/Segmented.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import LoadError from '$lib/components/LoadError.svelte';

	type Contact = { contact_type: string; name: string; position: string | null; email: string | null; phone: string | null };
	type Customer = { customer_code: string; customer_type: string; status: string; company_name: string | null; full_name: string | null; npwp_number: string | null; nib_number: string | null; kemenkumham_sk: string | null; director_name: string | null; ktp_number: string | null; rejection_reason: string | null; created_at: string };
	type Doc = { id: string; doc_type: string; original_name: string; file_size: number; status: string; review_note: string | null };
	type Svc = { service_code: string; service_name: string; billing_cycle: string; unit_price: number; activated_at: string | null; status: string; rack?: string | null; u_position?: string | null; ip_addresses?: string | null; vlan?: string | null };
	type Ov = { outstanding: number; paid_total: number; invoice_count: number; open_tickets: number; ticket_total: number; monitors_total: number; monitors_up: number; months: { label: string; invoiced: number; paid: number; invoiced_pct: number; paid_pct: number }[]; ticket_categories: [string, number][] };
	type Data = { customer: Customer | null; contacts: Contact[]; billing: Contact | null; technical: Contact | null; documents: Doc[]; services: Svc[]; ov: Ov | null };

	const pd = new PageData<Data>(() => '/user/dashboard');
	onMount(() => pd.load());

	const d = $derived(pd.data);
	const c = $derived(d?.customer ?? null);
	const ov = $derived(d?.ov ?? null);
	const hasChart = $derived(!!ov?.months.some((m) => m.invoiced || m.paid));
	const maxCat = $derived(Math.max(1, ...(ov?.ticket_categories ?? []).map((x) => x[1])));
	const profile = $derived(
		!c ? [] : c.customer_type === 'ENT'
			? [[t('Company'), c.company_name], [t('NPWP'), c.npwp_number], [t('NIB'), c.nib_number], [t('Kemenkumham SK'), c.kemenkumham_sk], [t('Director'), c.director_name], [t('Registered'), date(c.created_at)]]
			: [[t('Full Name'), c.full_name], [t('KTP'), c.ktp_number], [t('Registered'), date(c.created_at)]]
	);

	// Contacts editor
	let editOpen = $state(false);
	let cf = $state({ billing_name: '', billing_position: '', billing_email: '', billing_phone: '', technical_name: '', technical_position: '', technical_email: '', technical_phone: '' });
	let saving = $state(false);
	function openEdit() {
		const b = d?.billing, tc = d?.technical;
		cf = { billing_name: b?.name ?? '', billing_position: b?.position ?? '', billing_email: b?.email ?? '', billing_phone: b?.phone ?? '', technical_name: tc?.name ?? '', technical_position: tc?.position ?? '', technical_email: tc?.email ?? '', technical_phone: tc?.phone ?? '' };
		editOpen = true;
	}
	async function saveContacts(e: SubmitEvent) {
		e.preventDefault();
		saving = true;
		const res = await postForm('/user/contacts', cf);
		saving = false;
		toast(res.message ?? (res.ok ? t('Contacts saved.') : t('Something went wrong. Try again.')), res.ok ? 'success' : 'error');
		if (res.ok) { editOpen = false; pd.load(true); }
	}

	// Document re-upload
	let uploading = $state<string | null>(null);
	async function upload(id: string, e: SubmitEvent) {
		e.preventDefault();
		uploading = id;
		const res = await postMultipart(`/user/documents/${id}`, new FormData(e.currentTarget as HTMLFormElement));
		uploading = null;
		toast(res.message ?? (res.ok ? t('File uploaded.') : t('Something went wrong. Try again.')), res.ok ? 'success' : 'error');
		if (res.ok) pd.load(true);
	}
	// My Services: active ones first, the rest (pending, suspended, terminated) in their own tab.
	const CYCLE: Record<string, string> = { MONTHLY: '/ month', QUARTERLY: '/ quarter', ANNUALLY: '/ year' };
	let svcTab = $state('active');
	const activeServices = $derived((d?.services ?? []).filter((s) => s.status === 'ACTIVE'));
	const otherServices = $derived((d?.services ?? []).filter((s) => s.status !== 'ACTIVE'));
	const shownServices = $derived(svcTab === 'active' ? activeServices : otherServices);
	const svcTabs = $derived([{ value: 'active', label: t('Active'), count: activeServices.length }, { value: 'other', label: t('Other'), count: otherServices.length }]);
	const serviceStatus = (s: string): [ 'success' | 'warning' | 'danger' | 'neutral', string] => [s === 'ACTIVE' ? 'success' : s === 'SUSPENDED' ? 'danger' : s === 'PENDING_ACTIVATION' ? 'warning' : 'neutral', statusText(s)];
	const docTone = (s: string) => (s === 'VERIFIED' ? 'success' : s === 'REJECTED' ? 'danger' : 'warning');
</script>

{#snippet contactCard(ct: Contact)}
	<div class="flex min-w-0 flex-col gap-0.5 rounded-2xl border border-line bg-surface-2 px-4 py-3">
		<p class="text-[11.5px] font-semibold tracking-wide text-ink-3">{t(ct.contact_type === 'BILLING' ? 'Billing' : ct.contact_type === 'TECHNICAL' ? 'Technical' : label(ct.contact_type))}</p>
		<p class="text-[13.5px] font-semibold break-words">{ct.name}{#if ct.position} <span class="font-normal text-ink-3">· {ct.position}</span>{/if}</p>
		<div class="flex flex-wrap gap-x-4 gap-y-1 text-[13px]">
			{#if ct.email}<a href="mailto:{ct.email}" class="inline-flex min-h-9 min-w-0 items-center gap-1.5 text-primary-text hover:underline"><Icon name="mail" class="size-4 shrink-0" /><span class="truncate">{ct.email}</span></a>{/if}
			{#if ct.phone}<a href="tel:{ct.phone.replaceAll(' ', '')}" class="inline-flex min-h-9 items-center gap-1.5 text-primary-text hover:underline"><Icon name="phone" class="size-4" />{ct.phone}</a>{/if}
		</div>
	</div>
{/snippet}

<div class="flex flex-col gap-4 md:gap-5">
	{#if pd.failed}
		<Card><LoadError retry={() => pd.load()} /></Card>
	{:else if d && !c}
		<Card><EmptyState icon="user-circle" title={t('No customer profile is linked to this account.')} text={t('If you just registered, wait a moment and refresh. Otherwise contact Wise Zone support.')} /></Card>
	{:else}
		{#if c?.status === 'PENDING_VERIFICATION'}
			<Banner tone="warning" title={t('Your account is under verification')}>{t('Customer ID')} {c.customer_code} {t('— our team verifies your documents manually. This usually takes 1 business day. Full portal access opens once verification completes.')}</Banner>
		{:else if c?.status === 'REJECTED'}
			<Banner tone="danger" title={t('Registration rejected')}>{t('Reason:')} {c.rejection_reason || '—'} {t('· Customer ID')} {c.customer_code}{t('. Open a General ticket if you need help.')}</Banner>
		{:else if c?.status === 'SUSPENDED'}
			<Banner tone="danger" title={t('Account suspended')}>{t('Services are paused and overdue invoices block re-activation. Raise a')} <a href="{base}/user/tickets/new">{t('re-activation ticket')}</a> {t('or contact')} {session.me?.brand} {t('support.')}</Banner>
		{/if}

		{#if pd.loading || c?.status === 'VERIFIED'}
			<div class="grid grid-cols-2 gap-3 md:grid-cols-4 md:gap-5">
				<Stat loading={pd.loading} k={t('Outstanding')} v={idr(ov?.outstanding)} h={t('Unpaid invoices')} />
				<Stat loading={pd.loading} k={t('Total Paid')} v={idr(ov?.paid_total)} h="{ov?.invoice_count ?? 0} {t('invoices')}" />
				<Stat loading={pd.loading} k={t('Open Tickets')} v={String(ov?.open_tickets ?? 0)} h="{ov?.ticket_total ?? 0} {t('tickets total')}" />
				<Stat loading={pd.loading} k={t('Network')} v={ov?.monitors_total ? `${ov.monitors_up}/${ov.monitors_total} ${t('up')}` : '—'} h={ov?.monitors_total ? `${Math.round((ov.monitors_up / ov.monitors_total) * 100)}${t('% healthy')}` : t('No monitors assigned')} />
			</div>

			<div class="grid grid-cols-1 gap-4 md:gap-5 lg:grid-cols-3">
				<Card title={t('Your spending')} sub={t('Last 6 months · IDR')} class="lg:col-span-2">
					{#snippet end()}
						<div class="flex flex-wrap gap-3 text-[12px] text-ink-2">
							<span class="inline-flex items-center gap-1.5"><i class="size-2.5 rounded-sm bg-primary/35"></i>{t('Invoiced')}</span>
							<span class="inline-flex items-center gap-1.5"><i class="size-2.5 rounded-sm bg-primary"></i>{t('Paid')}</span>
						</div>
					{/snippet}
					{#if pd.loading}
						<div class="h-44 animate-pulse rounded-2xl bg-hover"></div>
					{:else if !hasChart}
						<p class="py-10 text-center text-[13px] text-ink-3">{t('No data yet.')}</p>
					{:else if ov}
						<div class="grid h-44 grid-cols-6 items-end gap-2 md:gap-4">
							{#each ov.months as m (m.label)}
								<div class="flex h-full min-w-0 flex-col items-center gap-2">
									<div class="flex w-full flex-1 items-end justify-center gap-1">
										<div class="w-full max-w-5 rounded-t-md bg-primary/35 transition-[height] duration-300" style="height: {Math.max(m.invoiced ? 3 : 0, m.invoiced_pct)}%" title="{t('Invoiced')} {idr(m.invoiced)}"></div>
										<div class="w-full max-w-5 rounded-t-md bg-primary transition-[height] duration-300" style="height: {Math.max(m.paid ? 3 : 0, m.paid_pct)}%" title="{t('Paid')} {idr(m.paid)}"></div>
									</div>
									<span class="text-[11.5px] text-ink-3">{t(m.label)}</span>
								</div>
							{/each}
						</div>
					{/if}
				</Card>
				<Card title={t('Tickets by Category')}>
					{#if pd.loading}
						<div class="flex flex-col gap-3">{#each [0, 1, 2] as i (i)}<div class="h-4 animate-pulse rounded bg-hover"></div>{/each}</div>
					{:else if !ov?.ticket_categories.length}
						<p class="py-6 text-center text-[13px] text-ink-3">{t('No tickets yet.')}</p>
					{:else}
						<ul class="flex flex-col gap-3">
							{#each ov.ticket_categories as [name, n] (name)}
								<li class="grid grid-cols-[minmax(0,7rem)_minmax(0,1fr)_auto] items-center gap-3 text-[12.5px]">
									<span class="truncate text-ink-2">{t(name)}</span>
									<span class="h-2 overflow-hidden rounded-full bg-hover"><span class="block h-full rounded-full bg-primary" style="width: {(n / maxCat) * 100}%"></span></span>
									<span class="font-semibold tabular-nums">{n}</span>
								</li>
							{/each}
						</ul>
					{/if}
				</Card>
			</div>
		{/if}

		{#if c}
			{@const cs = customerStatus(c.status)}
			<div class="grid grid-cols-1 gap-4 md:grid-cols-2 md:gap-5">
				<Card title={t(c.customer_type === 'ENT' ? 'Company Profile' : 'Personal Profile')} sub="{t('Customer ID')} {c.customer_code}">
					{#snippet end()}<Badge tone={cs[0]}>{t(cs[1])}</Badge>{/snippet}
					<dl class="grid grid-cols-[minmax(0,8rem)_minmax(0,1fr)] gap-x-4 gap-y-2 text-[13px]">
						{#each profile as [k, v] (k)}<dt class="text-ink-3">{k}</dt><dd class="font-medium break-words">{v || '—'}</dd>{/each}
					</dl>
				</Card>
				<Card title={t('Contacts')}>
					{#snippet end()}{#if c.customer_type === 'ENT'}<Button variant="outline" size="sm" icon="pencil" onclick={openEdit}>{t('Edit')}</Button>{/if}{/snippet}
					{#if d?.contacts.length}
						<div class="grid grid-cols-1 gap-2">{#each d.contacts as ct (ct.contact_type)}{@render contactCard(ct)}{/each}</div>
					{:else}<p class="text-[13px] text-ink-3">{t('No contacts recorded.')}</p>{/if}
				</Card>

				<Card title={t('Verification Documents')} sub={t('Files you submitted during registration.')}>
					{#if d?.documents.length}
						<ul class="flex flex-col gap-2">
							{#each d.documents as doc (doc.id)}
								<li class="flex min-w-0 flex-col gap-2 rounded-2xl border border-line bg-surface-2 px-4 py-3">
									<div class="flex min-w-0 flex-wrap items-center justify-between gap-2">
										<a href="/files/legal/{doc.id}" target="_blank" rel="noopener" class="flex min-h-9 min-w-0 flex-1 items-center gap-2 hover:underline">
											<Icon name="file-text" class="size-4 shrink-0 text-ink-3" />
											<span class="min-w-0 truncate text-[13.5px] font-semibold">{t(label(doc.doc_type))}</span>
											<span class="shrink-0 text-[12px] text-ink-3 max-md:hidden">{filesize(doc.file_size)}</span>
										</a>
										<Badge tone={docTone(doc.status)}>{statusText(doc.status)}</Badge>
									</div>
									<p class="truncate text-[12px] text-ink-3">{doc.original_name}</p>
									{#if doc.review_note}<p class="text-[12.5px] text-danger break-words">{doc.review_note}</p>{/if}
									{#if doc.status === 'REJECTED' || ['PENDING_VERIFICATION', 'REJECTED'].includes(c.status)}
										<form class="flex flex-wrap items-center gap-2" onsubmit={(e) => upload(doc.id, e)}>
											<input type="file" name="file" accept=".jpg,.jpeg,.png,.pdf" required class="min-h-11 min-w-0 flex-1 text-[12.5px] file:mr-2 file:min-h-9 file:rounded-lg file:border file:border-line-strong file:bg-surface file:px-2.5 file:font-semibold md:min-h-10" />
											<Button type="submit" size="sm" variant={doc.status === 'REJECTED' ? 'primary' : 'outline'} icon="upload" loading={uploading === doc.id}>{t(doc.status === 'REJECTED' ? 'Upload New File' : 'Replace')}</Button>
										</form>
									{/if}
								</li>
							{/each}
						</ul>
					{:else}<p class="text-[13px] text-ink-3">{t('No documents on file.')}</p>{/if}
				</Card>

				<Card title={t('My Services')} sub={d?.services.length ? `${d.services.length} ${t('services')}` : ''}>
					{#if d?.services.length}
						<Segmented options={svcTabs} bind:value={svcTab} label={t('My Services')} />
						{#if shownServices.length === 0}
							<p class="py-6 text-center text-[13px] text-ink-3">{svcTab === 'active' ? t('No active services.') : t('No other services.')}</p>
						{:else}
							<ul class="flex flex-col gap-2">
								{#each shownServices as s (s.service_code)}
									{@const tech = [[t('Rack'), s.rack], ['U', s.u_position], [t('IP'), s.ip_addresses], ['VLAN', s.vlan]].filter((x) => x[1])}
									<li class="flex min-w-0 flex-col gap-2 rounded-2xl border border-line bg-surface-2 px-4 py-3">
										<div class="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-start gap-x-4">
											<div class="min-w-0">
												<p class="text-[13.5px] font-semibold leading-6 break-words">{s.service_name}</p>
												<p class="font-mono text-[11.5px] text-ink-3">{s.service_code}</p>
											</div>
											<div class="text-right">
												<p class="text-[13.5px] font-bold leading-6 whitespace-nowrap tabular-nums">{idr(s.unit_price)}</p>
												<p class="text-[11.5px] whitespace-nowrap text-ink-3">{t(CYCLE[s.billing_cycle] ?? label(s.billing_cycle))}</p>
											</div>
										</div>
										<div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] text-ink-3">
											{#if svcTab === 'other'}{@const st = serviceStatus(s.status)}<Badge tone={st[0]}>{t(st[1])}</Badge>{/if}
											{#if s.activated_at}<span>{t('Since')} {date(s.activated_at)}</span>{/if}
										</div>
										{#if tech.length}
											<div class="flex flex-wrap gap-1.5">
												{#each tech as [k, v] (k)}<span class="inline-flex max-w-full items-center gap-1 rounded-lg bg-hover px-2 py-0.5 text-[11.5px] text-ink-2"><span class="shrink-0">{k}</span><b class="min-w-0 truncate font-semibold text-ink">{v}</b></span>{/each}
											</div>
										{/if}
									</li>
								{/each}
							</ul>
						{/if}
					{:else}<p class="text-[13px] text-ink-3">{t('No services yet. Once your account is verified, our sales team provisions your colocation, dedicated internet or cloud services here.')}</p>{/if}
				</Card>
			</div>
		{/if}
	{/if}
</div>

<Dialog bind:open={editOpen} side title={t('Contacts')} description={t('Keep your billing and technical contacts current so invoices and alerts reach the right people.')}>
	<form id="contacts-form" class="flex flex-col gap-5" onsubmit={saveContacts}>
		{#each [['billing', 'Billing PIC'], ['technical', 'Technical PIC']] as [it, legend] (it)}
			<fieldset class="grid grid-cols-1 gap-3 sm:grid-cols-2">
				<legend class="mb-2 text-[13px] font-bold">{t(legend)}</legend>
				<label class="flex min-w-0 flex-col gap-1.5"><span class={labelCls}>{t('Name')}</span><input bind:value={cf[`${it}_name` as keyof typeof cf]} maxlength="120" required class={inputCls} /></label>
				<label class="flex min-w-0 flex-col gap-1.5"><span class={labelCls}>{t('Position')}</span><input bind:value={cf[`${it}_position` as keyof typeof cf]} maxlength="100" class={inputCls} /></label>
				<label class="flex min-w-0 flex-col gap-1.5"><span class={labelCls}>{t('Email')}</span><input type="email" bind:value={cf[`${it}_email` as keyof typeof cf]} maxlength="200" required class={inputCls} /></label>
				<label class="flex min-w-0 flex-col gap-1.5"><span class={labelCls}>{t('Phone')}</span><input type="tel" inputmode="tel" bind:value={cf[`${it}_phone` as keyof typeof cf]} maxlength="30" class={inputCls} /></label>
			</fieldset>
		{/each}
	</form>
	{#snippet footer()}
		<Button variant="outline" onclick={() => (editOpen = false)}>{t('Cancel')}</Button>
		<Button type="submit" form="contacts-form" icon="check" loading={saving}>{t('Save Contacts')}</Button>
	{/snippet}
</Dialog>
