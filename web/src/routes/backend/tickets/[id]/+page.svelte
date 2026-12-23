<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Tiket staf (board kanvas ticket)
	 * Header: kembali · nomor tiket + lencana · "kategori · pelanggan · dibuka …".
	 * g.gmain kiri: kartu tiket (subjek + aksi Tolak / Mulai Proses / Setujui (& Terbitkan E-Pass) / menu Tutup, deskripsi,
	 *   rincian kategori, lampiran) → Percakapan (pesan staf di kanan) → Balasan. Kanan: Info Tiket + kode E-Pass.
	 */
	import '$lib/pages/ticket.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { PRIORITY, CATEGORY } from '$lib/tickets';
	import { session } from '$lib/session.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type T = { id: string; ticket_no: string | null; subject: string; category: string; status: string; created_at: string; description: string | null; customer_id: string; customer_name: string; service_id: string | null; service_code: string | null; has_attachment: boolean; priority: string; epass_code: string | null };
	type Msg = { id: string; attachment_name: string | null; body: string; is_staff: boolean; created_at: string; author: string | null };
	type Data = { ticket: T; messages: Msg[]; details: [string, string][] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/backend/tickets/${id}`);
	onMount(() => pd.load());
	const d = $derived(pd.data);
	const tk = $derived(d?.ticket);
	const NAMES: Record<string, string> = { OPEN: 'Open', IN_PROGRESS: 'In Progress', APPROVED: 'Approved', REJECTED: 'Rejected', CLOSED: 'Closed' };
	const tone = (s: string) => (['APPROVED', 'CLOSED'].includes(s) ? 'success' : s === 'REJECTED' ? 'danger' : s === 'IN_PROGRESS' ? 'info' : 'warning');
	$effect(() => {
		if (!tk) return;
		setHead(tk.ticket_no ?? t('Ticket'), [t(CATEGORY[tk.category] ?? tk.category), tk.customer_name, `${t('opened')} ${datetime(tk.created_at)}`].join(' · '), {
			back: `${base}/backend/tickets`, mobileTitle: 'Ticket', badges: [{ tone: tone(tk.status), text: NAMES[tk.status] ?? tk.status }]
		});
	});
	let busy = $state(false);
	let menu = $state(false);
	let confirmStatus = $state('');
	let confirmOpen = $state(false);
	async function setStatus(status: string) {
		busy = true;
		const res = await postForm(`/backend/tickets/${id}/status`, { status });
		busy = false;
		confirmOpen = false;
		menu = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	async function setPriority(priority: string) {
		busy = true;
		const res = await postForm(`/backend/tickets/${id}/priority`, { priority });
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		pd.load(true);
	}
	const caps = $derived(session.me?.caps ?? {});
	function ask(status: string) { confirmStatus = status; confirmOpen = true; menu = false; }
	let body = $state('');
	let file: HTMLInputElement | undefined = $state();
	let fileName = $state('');
	async function reply(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const fd = new FormData();
		fd.set('body', body);
		if (file?.files?.[0]) fd.set('file', file.files[0]);
		const res = await postMultipart(`/backend/tickets/${id}/reply`, fd);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { body = ''; fileName = ''; if (file) file.value = ''; pd.load(true); }
	}
</script>

<div class="pg-ticket" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<div class="g gmain"><section class="wz-card wz-skel" style="height: 360px"></section><section class="wz-card wz-skel" style="height: 240px"></section></div>
	{:else if d && tk}
		<div class="g gmain">
			<div class="stack">
				<section class="wz-card">
					<div class="between"><p class="wz-card__title">{tk.subject}</p>
						{#if tk.status !== 'CLOSED'}
							<div class="row">
								{#if tk.status !== 'REJECTED'}<button class="wz-btn wz-btn--danger-ghost wz-btn--sm" type="button" onclick={() => ask('REJECTED')}>{t('Reject')}</button>{/if}
								{#if tk.status === 'OPEN'}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" disabled={busy} onclick={() => setStatus('IN_PROGRESS')}>{t('Start Processing')}</button>{/if}
								{#if tk.status !== 'APPROVED'}<button class="wz-btn wz-btn--primary wz-btn--sm" type="button" disabled={busy} onclick={() => setStatus('APPROVED')}><Icon name="check" class="wz-icon" />{t(tk.category === 'VISIT_DC' ? 'Approve & Issue E-Pass' : 'Approve')}</button>{/if}
								<div class="wz-menu"><button class="wz-btn wz-btn--outline wz-btn--sm" type="button" aria-label={t('More actions')} aria-expanded={menu} onclick={() => (menu = !menu)}><Icon name="dots" class="wz-icon" /></button>
									{#if menu}<div class="wz-menu__pop"><button class="wz-menu__row wz-menu__row--danger" type="button" onclick={() => ask('CLOSED')}><Icon name="x" class="wz-icon" />{t('Close Ticket')}</button></div>{/if}
								</div>
							</div>
						{/if}
					</div>
					{#if tk.description}<p class="muted" style="white-space: pre-wrap">{tk.description}</p>{:else}<p class="cap">{t('No description.')}</p>{/if}
					{#if d.details.length}<dl class="kv">{#each d.details as [k, v] (k)}<dt>{t(k)}</dt><dd>{v || '—'}</dd>{/each}</dl>{/if}
					{#if tk.has_attachment}<div><a class="wz-btn wz-btn--outline wz-btn--sm" href="/files/ticket/{tk.id}" target="_blank" rel="noopener"><Icon name="paperclip" class="wz-icon" />{t('View Attachment')}</a></div>{/if}
				</section>
				<section class="wz-card">
					<CardHead title={t('Conversation')} />
					<div class="stack">
						{#each d.messages as m (m.id)}
							<div class="msg" class:msg--me={m.is_staff}><p style="white-space: pre-wrap">{m.body}</p>{#if m.attachment_name}<a class="wz-btn wz-btn--link wz-btn--sm" style="padding: 0; min-height: 0" href="/files/ticket-reply/{m.id}" target="_blank" rel="noopener"><Icon name="paperclip" class="wz-icon" />{m.attachment_name}</a>{/if}<small>{m.is_staff ? (m.author ?? t('Wise Zone NOC')) : (m.author ?? t('Customer'))} · {datetime(m.created_at)}</small></div>
						{:else}
							<p class="cap">{t('No replies yet.')}</p>
						{/each}
					</div>
				</section>
				{#if tk.status !== 'CLOSED'}
					<section class="wz-card">
						<form class="stack" onsubmit={reply}>
							<label class="wz-field"><span class="wz-label">{t('Reply')}</span><textarea class="wz-input" rows="3" maxlength="4000" placeholder={t('Write a reply…')} bind:value={body}></textarea></label>
							<div class="row" style="justify-content: space-between; flex-wrap: wrap; gap: 8px"><div class="row" style="min-width: 0; flex-wrap: nowrap"><button class="wz-btn wz-btn--outline" type="button" onclick={() => file?.click()}><Icon name="paperclip" class="wz-icon" />{t('Attach')}</button>{#if fileName}<span class="cap" style="min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{fileName}</span>{/if}<input bind:this={file} type="file" accept=".pdf,.jpg,.jpeg,.png" hidden onchange={() => (fileName = file?.files?.[0]?.name ?? '')} /></div><button class="wz-btn wz-btn--primary" type="submit" disabled={busy || (!body.trim() && !fileName)}><Icon name="send" class="wz-icon" />{t('Send Reply')}</button></div>
						</form>
					</section>
				{:else}
					<p class="cap">{t('This ticket is closed.')}</p>
				{/if}
			</div>
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Ticket Info')} />
					<dl class="kv">
						<dt>{t('Number')}</dt><dd class="code">{tk.ticket_no}</dd>
						<dt>{t('Customer')}</dt><dd><a href="/app/backend/customers/{tk.customer_id}">{tk.customer_name}</a></dd>
						{#if tk.service_id}<dt>{t('Service')}</dt><dd><a href="/app/backend/services/{tk.service_id}">{tk.service_code}</a></dd>{/if}
						<dt>{t('Category')}</dt><dd>{t(CATEGORY[tk.category] ?? tk.category)}</dd>
						<dt>{t('Status')}</dt><dd>{t(NAMES[tk.status] ?? tk.status)}</dd>
						<dt>{t('Opened')}</dt><dd>{datetime(tk.created_at)}</dd>
						<dt>{t('Priority')}</dt><dd>{#if caps.noc && tk.status !== 'CLOSED'}<select class="wz-input" style="min-height: 34px; height: 34px; width: auto; display: inline-block" aria-label={t('Priority')} value={tk.priority} disabled={busy} onchange={(e) => setPriority((e.currentTarget as HTMLSelectElement).value)}>{#each Object.entries(PRIORITY) as [k, l] (k)}<option value={k}>{t(l)}</option>{/each}</select>{:else}{t(PRIORITY[tk.priority] ?? tk.priority)}{/if}</dd>
					</dl>
				</section>
				{#if tk.epass_code && tk.status === 'APPROVED'}
					<section class="wz-card"><p class="cap">{t('E-Pass code (show at DC security)')}</p><p class="code" style="font-size: 28px; letter-spacing: .12em">{tk.epass_code}</p></section>
				{/if}
			</div>
		</div>
	{/if}
</div>

<WzDialog bind:open={confirmOpen} danger title={t(confirmStatus === 'CLOSED' ? 'Close this ticket? Closed tickets accept no replies.' : 'Reject this ticket?')} yes={t(confirmStatus === 'CLOSED' ? 'Close Ticket' : 'Reject')} busy={busy} onconfirm={() => setStatus(confirmStatus)} />
