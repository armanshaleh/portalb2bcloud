<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Detail Tiket pelanggan (board kanvas c-ticket)
	 * Header: kembali · nomor tiket + lencana status · subjudul "kategori · layanan · dibuka …".
	 * Desktop: g.gmain: kiri Percakapan (gelembung pesan, staf di kanan `msg--me`) + kartu Balasan; kanan Info Tiket (kv).
	 * Tablet/HP: satu kolom. Pesan panjang membungkus (pre-line); tiket ditutup tidak bisa dibalas.
	 */
	import '$lib/pages/c-ticket.css';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { base } from '$app/paths';
	import { t } from '$lib/i18n.svelte';
	import { datetime } from '$lib/format';
	import { postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { setHead } from '$lib/head.svelte';
	import { PRIORITY, CATEGORY, ticketBadge } from '$lib/tickets';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import WzBanner from '$lib/wz/WzBanner.svelte';
	import LoadError from '$lib/wz/WzLoadError.svelte';

	type Ticket = { id: string; ticket_no: string | null; subject: string; category: string; status: string; created_at: string; description: string | null; service_code: string | null; service_name: string | null; has_attachment: boolean; priority: string; epass_code: string | null };
	type Msg = { id: string; attachment_name: string | null; body: string; is_staff: boolean; created_at: string; author: string | null };
	type Data = { ticket: Ticket; messages: Msg[]; details: [string, string][] };
	const id = $derived(page.data.id as string);
	const pd = new PageData<Data>(() => `/user/tickets/${id}`);
	onMount(() => pd.load());
	$effect(() => {
		const x = pd.data?.ticket;
		if (!x) return;
		const [tone, text] = ticketBadge(x.status);
		setHead(x.ticket_no ?? t('Ticket'), [t(CATEGORY[x.category] ?? x.category), x.service_code, `${t('opened')} ${datetime(x.created_at)}`].filter(Boolean).join(' · '), {
			back: `${base}/user/tickets`, mobileTitle: 'Ticket', badges: [{ tone, text }]
		});
	});
	const d = $derived(pd.data);
	const tk = $derived(d?.ticket);
	let body = $state('');
	let file: HTMLInputElement | undefined = $state();
	let fileName = $state('');
	let sending = $state(false);
	async function reply(e: SubmitEvent) {
		e.preventDefault();
		sending = true;
		const fd = new FormData();
		fd.set('body', body);
		if (file?.files?.[0]) fd.set('file', file.files[0]);
		const res = await postMultipart(`/user/tickets/${id}/reply`, fd);
		sending = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { body = ''; fileName = ''; if (file) file.value = ''; pd.load(true); }
	}
</script>

<div class="pg-c-ticket" style="display: contents">
	{#if pd.failed}
		<LoadError retry={() => pd.load()} />
	{:else if pd.loading && !d}
		<section class="wz-card wz-skel" style="height: 320px"></section>
	{:else if d && tk}
		{#if tk.epass_code}<WzBanner tone="success" title={t('E-pass for your visit')}><span class="code">{tk.epass_code}</span> · {t('Show this code at the data center reception.')}</WzBanner>{/if}
		<div class="g gmain">
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Conversation')} />
					<div class="stack">
						{#if tk.description && d.messages[0]?.body !== tk.description}<div class="msg"><p style="white-space: pre-line">{tk.description}</p><small>{t('Ticket opened')} · {datetime(tk.created_at)}</small></div>{/if}
						{#each d.messages as m (m.id)}
							<div class="msg" class:msg--me={m.is_staff}><p style="white-space: pre-line">{m.body}</p>{#if m.attachment_name}<a class="wz-btn wz-btn--link wz-btn--sm" style="padding: 0; min-height: 0" href="/files/ticket-reply/{m.id}" target="_blank" rel="noopener"><Icon name="paperclip" class="wz-icon" />{m.attachment_name}</a>{/if}<small>{m.is_staff ? 'NOC Wise' : (m.author ?? '')} · {datetime(m.created_at)}</small></div>
						{/each}
					</div>
				</section>
				{#if tk.status !== 'CLOSED'}
					<section class="wz-card">
						<form class="stack" onsubmit={reply}>
							<label class="wz-field"><span class="wz-label">{t('Reply')}</span><textarea class="wz-input" rows="3" maxlength="4000" placeholder={t('Write a reply…')} bind:value={body}></textarea></label>
							<div class="row" style="justify-content: space-between; flex-wrap: wrap; gap: 8px"><div class="row" style="min-width: 0; flex-wrap: nowrap"><button class="wz-btn wz-btn--outline" type="button" onclick={() => file?.click()}><Icon name="paperclip" class="wz-icon" />{t('Attach')}</button>{#if fileName}<span class="cap" style="min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{fileName}</span>{/if}<input bind:this={file} type="file" accept=".pdf,.jpg,.jpeg,.png" hidden onchange={() => (fileName = file?.files?.[0]?.name ?? '')} /></div><button class="wz-btn wz-btn--primary" type="submit" disabled={sending || (!body.trim() && !fileName)}><Icon name="send" class="wz-icon" />{t('Send Reply')}</button></div>
						</form>
					</section>
				{/if}
			</div>
			<div class="stack">
				<section class="wz-card">
					<CardHead title={t('Ticket Info')} />
					<dl class="kv">
						<dt>{t('Category')}</dt><dd>{t(CATEGORY[tk.category] ?? tk.category)}</dd>
						{#if tk.service_code}<dt>{t('Service')}</dt><dd>{tk.service_code} · {tk.service_name}</dd>{/if}
						<dt>{t('Opened')}</dt><dd>{datetime(tk.created_at)}</dd>
						<dt>{t('Priority')}</dt><dd>{t(PRIORITY[tk.priority] ?? tk.priority)}</dd>
						{#each d.details as [k, v] (k)}<dt>{t(k)}</dt><dd style="white-space: pre-line">{v}</dd>{/each}
						{#if tk.has_attachment}<dt>{t('Attachment')}</dt><dd><a href="/files/ticket/{tk.id}" target="_blank" rel="noopener">{t('Open')}</a></dd>{/if}
					</dl>
				</section>
			</div>
		</div>
	{/if}
</div>
