<script lang="ts">
	/*
	 * Work Order Colocation: tab Perangkat, Data Teknis, Daftar Periksa. Data dari NOC baru bisa diubah setelah tekan Edit.
	 * Password tidak ikut data halaman; dibuka satu per satu dan tercatat di log audit.
	 */
	import { t } from '$lib/i18n.svelte';
	import { getJson, postForm, postMultipart } from '$lib/api.svelte';
	import { toast } from '$lib/toast.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import CardHead from '$lib/wz/CardHead.svelte';
	import Badge from '$lib/wz/Badge.svelte';
	import Tabs from '$lib/wz/Tabs.svelte';
	import WzDialog from '$lib/wz/WzDialog.svelte';

	type Dev = Record<string, any> & { id: string; no: number };
	type Colo = {
		job_type: string | null; info: Record<string, any>; devices: Dev[]; team: { name: string; code: string; phone: string; role: string; key: string | null; has_photo: boolean }[];
		checked: string[]; checklist: string[]; customer_code: string; private_ip: string; private_confirmed: boolean;
		vr_user: string; has_vr_pass: boolean; noc: boolean; job_types: string[];
	};
	let { id, colo, site, photos, canEdit, onsaved, tab = $bindable('devices') }: { id: string; colo: Colo; site: { pic: string; phone: string }; photos: { id: string; item: string | null; original_name: string }[]; canEdit: boolean; onsaved: () => void; tab?: string } = $props();

	let edit = $state('');
	let form = $state<Record<string, string>>({});
	let busy = $state(false);
	let picked = $state('');
	let shown = $state<Record<string, string>>({});
	let removing = $state<Dev | null>(null);
	let removeOpen = $state(false);
	let labelsFor = $state('');
	let opened = $state('');

	const info = $derived(colo.info);
	const vrouter = $derived(info.access_type === 'VROUTER');
	const dev = $derived(colo.devices.find((x) => x.id === picked) ?? colo.devices[0]);
	const complete = (d: Dev) => ['brand', 'serial', 'u_pos'].every((k) => d[k]);
	const kind = (d: Dev) => (d.kind === 'Lainnya' ? d.kind_other || '-' : d.kind || '-');

	const PLACE: [string, string, string][] = [['location', 'Location', 'IDC'], ['room_row', 'Room / row', 'Lantai 3, baris C'], ['rack', 'Rack number', 'R-02'], ['rack_side', 'Rack side', 'Depan'], ['pdu', 'PDU / outlet', 'PDU-A 12 - 15'], ['power', 'Power', '1 A']];
	const NET: [string, string, string][] = [['bmc_vlan', 'BMC VLAN', '917'], ['bmc_gateway', 'BMC gateway', '10.20.217.1'], ['dns', 'DNS', '203.0.113.2, 203.0.113.3'], ['bandwidth', 'Bandwidth', '1 Gbps']];
	// Dengan vRouter perangkat hanya dicatat switch dan portnya; dengan P2P tiap perangkat punya IP sendiri.
	const PORT = $derived<[string, string, string][]>([['sw_access', 'Access switch', 'SW-DC-02'], ['port', 'Port', 'Gi1/0/17'], ...(vrouter ? [] : [['vlan', 'VLAN ID', '217'], ['ip', 'IP', '203.0.113.18/30'], ['ipv6', 'IPv6', '2001:db8:217:1::2/64'], ['gateway', 'Gateway', '203.0.113.17']] as [string, string, string][])]);
	const PUBLIC: [string, string, string][] = [['pub_vlan', 'VLAN ID', '217'], ['vr_ip', 'IP', '203.0.113.18/30'], ['pub_gateway', 'Gateway', '203.0.113.17']];
	const BMC: [string, string, string][] = [['sw_bmc', 'BMC switch', 'SW-OOB-01'], ['bmc_port', 'BMC port', 'Gi1/0/18'], ['bmc_ip', 'BMC IP', '10.20.217.5/24']];

	function open(key: string, src: Record<string, any>, keys: string[]) {
		edit = key;
		form = Object.fromEntries(keys.map((k) => [k, String(src[k] ?? '')]));
	}
	async function send(url: string, body: Record<string, string | string[]>) {
		busy = true;
		const res = await postForm(`/backend/wo/${id}/colo${url}`, body);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { edit = ''; shown = {}; onsaved(); }
	}
	const save = (url: string) => (e: SubmitEvent) => { e.preventDefault(); send(url, form); };
	// Foto kamera ponsel sering di atas 2 MB, jadi diperkecil dulu sebelum dikirim.
	async function shrink(file: File): Promise<Blob> {
		if (file.size <= 1.5 * 1024 * 1024) return file;
		const img = await createImageBitmap(file);
		const k = Math.min(1, 1600 / Math.max(img.width, img.height));
		const c = document.createElement('canvas');
		c.width = Math.round(img.width * k);
		c.height = Math.round(img.height * k);
		c.getContext('2d')!.drawImage(img, 0, 0, c.width, c.height);
		return new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error('encode'))), 'image/jpeg', 0.85));
	}
	// Foto wajah teknisi untuk halaman verifikasi QR; hanya NOC.
	let stamp = $state(0);
	async function addFace(who: string, input: HTMLInputElement) {
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		busy = true;
		const body = new FormData();
		const small = await shrink(file).catch(() => file);
		body.append('photo', small, small === file ? file.name : file.name.replace(/\.\w+$/, '') + '.jpg');
		const res = await postMultipart(`/backend/wo/${id}/tech/${who}`, body);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) { stamp++; onsaved(); }
	}
	async function addPhoto(item: string, input: HTMLInputElement) {
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		busy = true;
		const body = new FormData();
		body.append('item', item);
		const small = await shrink(file).catch(() => file);
		body.append('photos', small, small === file ? file.name : file.name.replace(/\.\w+$/, '') + '.jpg');
		const res = await postMultipart(`/backend/wo/${id}/files`, body);
		busy = false;
		toast(res.message ?? '', res.ok ? 'success' : 'error');
		if (res.ok) onsaved();
	}
	function toggle(item: string, on: boolean) {
		send('/check', { items: on ? [...colo.checked, item] : colo.checked.filter((x) => x !== item) });
	}
	async function reveal(what: string) {
		try {
			const r = await getJson<{ password: string }>(`/backend/wo/${id}/colo/password/${what}`);
			shown = { ...shown, [what]: r.password };
		} catch { toast(t('This password is not available to you.'), 'error'); }
	}
	async function copy(text: string) {
		try { await navigator.clipboard.writeText(text); toast(t('Copied.')); } catch { toast(t('Copy failed - select the text and copy it.'), 'error'); }
	}

	// Label teks saja: baris pertama sama di semua label perangkat itu.
	const short = (s: string) => (s ?? '').replace(/^SW-/i, '').replaceAll('-', '');
	const gi = (s: string) => (s ?? '').replace(/^Gi/i, 'G');
	function labels(d: Dev): [string, string][] {
		const head = [colo.customer_code, String(d.no).padStart(2, '0'), d.name].filter(Boolean).join(' - ');
		const out: [string, string][] = [['Device', `${head}\n${short(info.rack) || '?'} - U${d.u_pos || '?'}`]];
		if (d.port) out.push(['Access cable', `${head}\nAKSES - ${short(d.sw_access)} ${gi(d.port)}`]);
		if (d.bmc_port) out.push(['BMC cable', `${head}\nBMC - ${short(d.sw_bmc)} ${gi(d.bmc_port)}`]);
		if (d.pdu_outlet) out.push(['Power cable', `${head}\nDAYA - ${short(String(info.pdu ?? '').split(' ')[0]) || 'PDU'} ${d.pdu_outlet}`]);
		return out;
	}
</script>

{#snippet editBtn(key: string, src: Record<string, any>, keys: string[])}
	{#if canEdit && edit !== key}<button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={() => open(key, src, keys)}>Edit</button>{/if}
{/snippet}
{#snippet kv(rows: [string, string][])}
	<dl class="kv">{#each rows as [k, v] (k)}<dt>{t(k)}</dt><dd>{v || '-'}</dd>{/each}</dl>
{/snippet}
{#snippet fields(list: [string, string, string][])}
	<div class="colo-f">{#each list as [k, l, ex] (k)}<label class="wz-field"><span class="wz-label">{t(l)}</span><input class="wz-input" maxlength="120" placeholder={ex} bind:value={form[k]} /></label>{/each}</div>
{/snippet}
{#snippet actions()}
	<div class="row-end"><button class="wz-btn wz-btn--outline" type="button" onclick={() => (edit = '')}>{t('Cancel')}</button><button class="wz-btn wz-btn--primary" type="submit" disabled={busy}><Icon name="check" class="wz-icon" />{t('Save')}</button></div>
{/snippet}

<section class="wz-card">
	<CardHead title={t('Technicians')} />
	<ul class="wz-list">
		{#each colo.team as m (m.key ?? m.name)}
			<li>
				<div class="colo-person">
					{#if m.has_photo}<img class="colo-face" src={`/files/spk/${id}/tech/${m.key}?v=${stamp}`} alt={m.name} />{/if}
					<div style="min-width: 0; flex: 1">
						<p class="wz-lrow__title" style="white-space: normal">{m.name}</p>
						<Badge text={t(m.role)} />
						<p class="wz-lrow__meta">{[m.code, m.phone].filter(Boolean).join(', ') || t('Employee ID and phone not filled in yet')}</p>
						{#if colo.noc && m.key}
							<label class="colo-face__pick"><Icon name="camera" class="wz-icon" />{m.has_photo ? t('Change Photo') : t('Upload Photo')}<input type="file" accept="image/jpeg,image/png" data-shrink hidden disabled={busy} onchange={(e) => addFace(m.key!, e.currentTarget)} /></label>
						{/if}
					</div>
				</div>
			</li>
		{/each}
	</ul>
</section>

<Tabs bind:value={tab} onchange={() => (edit = '')} items={[{ key: 'devices', label: t('Devices'), count: colo.devices.length }, { key: 'net', label: t('Technical data') }, { key: 'check', label: t('Checklist') }]} />

{#if tab === 'devices'}
	<div class="stack">
		<section class="wz-card">
			<CardHead title={t('Service details')} sub={colo.job_type ?? ''}>{@render editBtn('place', { ...info, job_type: colo.job_type }, [...PLACE.map((p) => p[0]), 'job_type'])}</CardHead>
			{#if edit === 'place'}
				<form class="stack" onsubmit={save('')}>
					<label class="wz-field"><span class="wz-label">{t('Type of work')}</span><select class="wz-input" bind:value={form.job_type}>{#each colo.job_types as j (j)}<option value={j}>{t(j)}</option>{/each}</select></label>
					{@render fields(PLACE)}{@render actions()}
				</form>
			{:else}{@render kv([...PLACE.map(([k, l]) => [l, info[k]] as [string, string]), ['Site Contact', site.pic], ['Mobile No.', site.phone]])}{/if}
		</section>
	</div>
	<section class="wz-card">
		<CardHead title={t('Devices')} sub="{colo.devices.filter(complete).length}/{colo.devices.length} {t('Complete')}" />
		<ul class="colo-rows">
			{#each colo.devices as d (d.id)}
				<li>
					<button type="button" class="colo-row" aria-expanded={opened === d.id} onclick={() => { opened = opened === d.id ? '' : d.id; edit = ''; }}>
						<span class="wz-sec__num" style="flex: none">{d.no}</span>
						<span class="colo-body"><span>{d.brand || kind(d)}</span>{#if opened !== d.id}<span class="colo-sub">{[d.brand ? kind(d) : '', d.u_pos ? `U${String(d.u_pos).replace(/^u/i, '')}` : ''].filter(Boolean).join(', ') || '-'}</span>{/if}</span>
						{#if !complete(d)}<Badge tone="warning" text={t('Incomplete')} />{/if}
						<span class="colo-chev" class:up={opened === d.id}><Icon name="chevron-down" class="wz-icon" /></span>
					</button>
					{#if opened === d.id && edit !== d.id}
						<div class="colo-more">{@render kv([['Type', kind(d)], ['SN', d.serial], ['U position', d.u_pos ? `U${String(d.u_pos).replace(/^u/i, '')}` : ''], ['Power', d.power ? `${d.power} A` : ''], ['PDU outlet', d.pdu_outlet], ['Notes', d.name]])}</div>
					{/if}
					{#if edit === d.id}
						<form class="stack" onsubmit={save(`/device/${d.id}`)}>
							<label class="wz-field"><span class="wz-label">{t('Device type')}</span><select class="wz-input" bind:value={form.kind}>{#each ['Server', 'Router', 'Switch', 'Lainnya'] as k (k)}<option value={k}>{t(k)}</option>{/each}</select></label>
							{#if form.kind === 'Lainnya'}{@render fields([['kind_other', 'Type name', 'Firewall']])}{/if}
							{@render fields([['name', 'Notes (optional)', 'Web01-server utama'], ['brand', 'Brand / model', 'Dell R650'], ['serial', 'SN', '7XK2P93'], ['u_pos', 'U position', '18'], ['power', 'Power (A)', '0,9'], ['pdu_outlet', 'PDU outlet', '12']])}
							{@render actions()}
						</form>
					{:else if opened === d.id}
						<div class="colo-acts">
							<button class="wz-btn wz-btn--link wz-btn--sm" type="button" aria-expanded={labelsFor === d.id} onclick={() => (labelsFor = labelsFor === d.id ? '' : d.id)}>{t('Labels to print')}</button>
							{#if canEdit}<button class="wz-btn wz-btn--danger-link wz-btn--sm" type="button" style="margin-left: auto" onclick={() => { removing = d; removeOpen = true; }}>{t('Remove')}</button>{@render editBtn(d.id, { kind: 'Server', ...d }, ['kind', 'kind_other', 'name', 'brand', 'serial', 'u_pos', 'power', 'pdu_outlet'])}{/if}
						</div>
						{#if labelsFor === d.id}
							{#each labels(d) as [k, v] (k)}<div class="colo-label"><div><span class="wz-hint">{t(k)}</span><pre>{v}</pre></div><button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={() => copy(v)}>{t('Copy')}</button></div>{/each}
						{/if}
					{/if}
				</li>
			{/each}
		</ul>
	</section>
	{#if canEdit}<button class="wz-btn wz-btn--outline" type="button" disabled={busy} onclick={() => send('/device', {})}><Icon name="plus" class="wz-icon" />{t('Device')}</button>{/if}
{:else if tab === 'net'}
	<div class="stack">
		<section class="wz-card">
			<CardHead title={t('Network data')} sub={vrouter ? 'Akses vRouter' : 'Akses P2P'}>{@render editBtn('netinfo', info, [...NET.map((n) => n[0]), 'access_type'])}</CardHead>
			{#if edit === 'netinfo'}
				<form class="stack" onsubmit={save('')}>
					<label class="wz-field"><span class="wz-label">{t('Access type')}</span><select class="wz-input" bind:value={form.access_type}><option value="P2P">Akses P2P</option><option value="VROUTER">Akses vRouter</option></select></label>
					{@render fields(NET)}{@render actions()}
				</form>
			{:else}{@render kv(NET.map(([k, l]) => [l, info[k]]))}{/if}
		</section>
		{#if vrouter}
			<section class="wz-card">
				<CardHead title="vRouter" sub={info.vrouter_os}>{@render editBtn('vr', { ...info, vr_user: colo.vr_user }, ['vrouter_os', 'vr_license', ...PUBLIC.map((p) => p[0]), 'lan_vlan', ...(colo.noc ? ['vr_user', 'vr_pass'] : [])])}</CardHead>
				{#if edit === 'vr'}
					<form class="stack" onsubmit={save('')}>
						<label class="wz-field"><span class="wz-label">vRouter</span><select class="wz-input" bind:value={form.vrouter_os}><option>CHR</option><option>pfSense</option><option>OPNsense</option></select></label>
						{@render fields([...(form.vrouter_os === 'CHR' ? [['vr_license', 'CHR license', 'P10'] as [string, string, string]] : [])])}
						<p class="wz-label">{t('Public access')}</p>{@render fields(PUBLIC)}
						<p class="wz-label">{t('Private access')}</p>{@render fields([['lan_vlan', 'VLAN ID', '317']])}
						{#if colo.noc}{@render fields([['vr_user', 'Username', 'admin']])}<label class="wz-field"><span class="wz-label">{t('Password')}</span><input class="wz-input" type="password" autocomplete="new-password" maxlength="200" placeholder={colo.has_vr_pass ? t('Saved - leave empty to keep') : ''} bind:value={form.vr_pass} /></label>{/if}
						{@render actions()}
					</form>
				{:else}
					{@render kv([...(info.vrouter_os === 'CHR' ? [['CHR license', info.vr_license] as [string, string]] : []), ...(colo.noc ? [['Username', colo.vr_user] as [string, string]] : [])])}
					{#if colo.noc && colo.has_vr_pass}<div class="colo-pass"><code>{shown.vrouter ?? '••••••••'}</code><button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={() => reveal('vrouter')}>{t('Show')}</button></div>{/if}
					<p class="wz-label">{t('Public access')}</p>
					{@render kv(PUBLIC.map(([k, l]) => [l, info[k]]))}
					<p class="wz-label">{t('Private access')}</p>
					{@render kv([['VLAN ID', info.lan_vlan], ['IP', colo.private_ip || t('Waiting for the customer')]])}
					{#if colo.private_confirmed}<Badge tone="success" text={t('Confirmed')} />
					{:else if canEdit && colo.private_ip}<button class="wz-btn wz-btn--outline wz-btn--sm" type="button" disabled={busy} onclick={() => send('/private', {})}>{t('Confirm with Customer')}</button>{/if}
				{/if}
			</section>
		{/if}
	</div>
	{#if dev}
		<div class="colo-chips">{#each colo.devices as d (d.id)}<button type="button" class="wz-btn wz-btn--sm {d.id === dev.id ? 'wz-btn--primary' : 'wz-btn--outline'}" onclick={() => { picked = d.id; edit = ''; }}>{d.no} - {d.brand || kind(d)}</button>{/each}</div>
		<div class="stack">
			<section class="wz-card">
				<CardHead title={t(vrouter ? 'Private access' : 'Public access')}>{@render editBtn('port', dev, PORT.map((p) => p[0]))}</CardHead>
				{#if edit === 'port'}<form class="stack" onsubmit={save(`/device/${dev.id}`)}>{@render fields(PORT)}{@render actions()}</form>
				{:else}{@render kv(PORT.map(([k, l]) => [l, dev[k]]))}{/if}
			</section>
			<section class="wz-card">
				<CardHead title={t('BMC (internal)')}>{@render editBtn('bmc', dev, [...BMC.map((b) => b[0]), 'bmc_user', 'bmc_temp', ...(colo.noc ? ['bmc_pass'] : [])])}</CardHead>
				{#if edit === 'bmc'}
					<form class="stack" onsubmit={save(`/device/${dev.id}`)}>
						{@render fields([...BMC, ['bmc_user', 'Username', 'tmp-teknisi']])}
						<label class="wz-field"><span class="wz-label">{t('Temporary password')}</span><input class="wz-input" type="password" autocomplete="new-password" maxlength="200" bind:value={form.bmc_temp} /></label>
						{#if colo.noc}<label class="wz-field"><span class="wz-label">{t('New password (NOC)')}</span><input class="wz-input" type="password" autocomplete="new-password" maxlength="200" bind:value={form.bmc_pass} /><span class="wz-hint">{t('Saving it deletes the temporary password.')}</span></label>{/if}
						{@render actions()}
					</form>
				{:else}
					{@render kv([...BMC.map(([k, l]) => [l, dev[k]] as [string, string]), ['Username', dev.bmc_user]])}
					{#if dev.has_pass && !colo.noc}<p class="wz-hint">{t('Password changed by NOC.')}</p>
					{:else if dev.has_pass || dev.has_temp}<div class="colo-pass"><Badge tone={dev.has_pass ? 'success' : 'warning'} text={t(dev.has_pass ? 'Saved by NOC' : 'Temporary')} /><code>{shown[dev.id] ?? '••••••••'}</code><button class="wz-btn wz-btn--link wz-btn--sm" type="button" onclick={() => reveal(dev.id)}>{t('Show')}</button></div>{/if}
				{/if}
			</section>
		</div>
	{/if}
{:else}
	<section class="wz-card">
		<CardHead title={t('Work Checklist')} sub="{colo.checked.length}/{colo.checklist.length}" />
		{#if canEdit}<p class="wz-hint">{t('Add a photo before ticking an item.')}</p>{/if}
		<ul class="colo-checks">
			{#each colo.checklist as c (c)}
				{@const shots = photos.filter((p) => p.item === c)}
				<li>
					<label class="check"><input type="checkbox" disabled={!canEdit || busy || !shots.length} checked={colo.checked.includes(c)} onchange={(e) => toggle(c, e.currentTarget.checked)} /> <span>{t(c)}</span></label>
					<div class="colo-shots">
						{#each shots as p (p.id)}<a href="/files/spk/{id}/f/{p.id}" target="_blank" rel="noopener"><img src="/files/spk/{id}/f/{p.id}" alt={p.original_name} loading="lazy" /></a>{/each}
						{#if canEdit}
							<label class="wz-btn wz-btn--outline wz-btn--sm colo-add" aria-label="{t('Photo')}, {t(c)}">
								<Icon name="plus" class="wz-icon" />{#if !shots.length}{t('Photo')}{/if}
								<input type="file" accept=".jpg,.jpeg,.png" data-shrink hidden disabled={busy} onchange={(e) => addPhoto(c, e.currentTarget)} />
							</label>
						{/if}
					</div>
				</li>
			{/each}
		</ul>
	</section>
	<section class="wz-card">
		<CardHead title={t('Power usage')}>{@render editBtn('usage', info, ['usage'])}</CardHead>
		{#if edit === 'usage'}<form class="stack" onsubmit={save('')}>{@render fields([['usage', 'Power usage', '2,4 A dari 4 A']])}{@render actions()}</form>
		{:else}<p style="margin: 0">{info.usage || '-'}</p>{/if}
	</section>
{/if}

<WzDialog bind:open={removeOpen} onclose={() => (removing = null)} danger title={t('Remove this device?')} desc={removing ? `${removing.no} - ${removing.brand || kind(removing)}. ${t('Its number is not used again.')}` : ''} yes={t('Remove')} busy={busy} onconfirm={async () => { const d = removing; if (d) { await send(`/device/${d.id}/delete`, {}); removeOpen = false; } }} />

<style>
	.colo-person { display: flex; flex-wrap: wrap; align-items: flex-start; gap: 12px; text-align: left; }
	.colo-face { width: 48px; height: 60px; flex: none; border-radius: 8px; object-fit: cover; }
	.colo-face__pick { display: inline-flex; align-items: center; gap: 6px; min-height: 36px; color: var(--brand, #1769e0); font-size: 13px; font-weight: 600; cursor: pointer; }
	.colo-f { display: grid; gap: 12px; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); }
	.colo-rows { margin: 0; padding: 0; list-style: none; }
	.colo-rows li { display: flex; flex-direction: column; gap: 6px; border-top: 1px solid var(--line); padding: 10px 0; }
	.colo-rows li:first-child { border-top: 0; padding-top: 0; }
	.colo-row { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 44px; border: 0; background: none; padding: 0; color: inherit; font: inherit; text-align: left; cursor: pointer; }
	.colo-checks { list-style: none; margin: 0; padding: 0; }
	.colo-checks li { display: flex; align-items: center; gap: 10px; padding: 8px 0; min-height: 52px; }
	.colo-checks li + li { border-top: 1px solid var(--line); }
	.colo-checks .check { flex: 1; min-width: 0; }
	.colo-shots { display: flex; flex-wrap: wrap; justify-content: flex-end; align-items: center; gap: 6px; max-width: 45%; }
	.colo-shots img { width: 36px; height: 36px; object-fit: cover; border-radius: 8px; display: block; }
	.colo-add { cursor: pointer; white-space: nowrap; }
	.colo-body { display: flex; flex: 1; flex-direction: column; min-width: 0; font-size: 13px; line-height: 20px; overflow-wrap: anywhere; }
	.colo-sub { color: var(--ink-3); }
	.colo-chev { display: inline-flex; flex: none; color: var(--ink-3); }
	.colo-chev.up { transform: rotate(180deg); }
	.colo-more { padding-left: 32px; }
	.colo-acts { display: flex; flex-wrap: wrap; align-items: center; gap: 16px; padding-left: 32px; }
	.colo-label { display: flex; justify-content: space-between; align-items: center; gap: 8px; border-top: 1px dashed var(--line); padding: 8px 0 0 32px; }
	.colo-label pre { margin: 0; font-size: 12.5px; white-space: pre-wrap; }
	.colo-chips { display: flex; flex-wrap: wrap; gap: 8px; }
	.colo-pass { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
</style>
