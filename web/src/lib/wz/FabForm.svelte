<script lang="ts">
	/** Formulir SOF (kanvas c-doc kolom kanan): lokasi instalasi + peta, PIC, jadwal, cara bayar OTC, lalu Kelengkapan Teknis (Network/Transit).
	 * Dipakai pelanggan (/user/docs) dan staf (/backend/docs) dengan field yang sama. */
	import { t } from '$lib/i18n.svelte';
	import { idr } from '$lib/format';
	import CardHead from '$lib/wz/CardHead.svelte';
	import MapPicker from '$lib/wz/MapPicker.svelte';
	let { f = $bindable(), variant, serviceLine, otc, colo = false, staff = false, peeringAsn = '' }: { f: Record<string, string>; variant: string; serviceLine: string | null; otc: number; colo?: boolean; staff?: boolean; peeringAsn?: string } = $props();
	// [key, label, teks bawaan yang tercetak bila kosong]
	const ours = $derived<[string, string, string][]>(
		!(variant === 'NETWORK' || variant === 'TRANSIT')
			? []
			: variant === 'TRANSIT'
			? [['tech_type', 'Service Type', 'IP Transit'], ['tech_routing', 'Routing', 'BGP'], ['tech_capacity', 'Capacity', ''], ['tech_media', 'Transmission Media', 'Cross-connect'], ['tech_p2p', 'IP P2P', '103.0.2.0/30'], ['tech_iface', 'Interface', '10GBASE-LR'], ['tech_vlan', 'VLAN', '100'], ['tech_port', 'Port Mode', 'Access'], ['term_ix', 'Interconnection Point', ''], ['term_port', 'Port', 'xe-0/0/1'], ['sla', 'Service level (SLA) %', '99,5']]
			: [...(f.flow === 'PARTNERSHIP' ? ([['bhp_pct', 'BHP %', ''], ['uso_pct', 'USO %', '']] as [string, string, string][]) : []), ['tech_type', 'Service Type', 'Fiber Optik Internet'], ['tech_routing', 'Routing', 'Static'], ['tech_capacity', 'Capacity', ''], ['tech_media', 'Transmission Media', 'Serat optik'], ['tech_p2p', 'IP P2P', '10.0.0.0/30'], ['tech_public', 'Public IP', '103.0.2.10/29'], ['tech_vlan', 'VLAN', '100'], ['tech_port', 'Port Mode', 'Access'], ['tech_iface', 'Interface', '1000BASE-T'], ['term_pop', 'POP', ''], ['term_path', 'Cable Route', '']]
	);
	const network = $derived(variant === 'NETWORK' || variant === 'TRANSIT');
	const d = $derived({ variant });
	const doc = $derived({ service_line: serviceLine });
	const sel = (_k: string, opts: string[]) => opts;
</script>

<section class="wz-card">
	<CardHead title={t('Fill In the Form')} sub={t('Used for the work order schedule and the installation invoice')} />
	<div class="stack">
		{#if doc.service_line === 'CLOUD'}
			<dl class="kv"><dt>{t('Data Center Location')}</dt><dd>Data Center Wise Cloud</dd></dl>
			{#if colo}<label class="wz-field"><span class="wz-label">{t('Device List')}</span><textarea class="wz-input" rows="3" maxlength="1000" bind:value={f.device_list} placeholder="Dell R740, SN ABC123, 2U"></textarea><p class="wz-hint">{t('One device per line: brand/model, serial number, U size.')}</p></label>{/if}
		{:else}
			<label class="wz-field"><span class="wz-label">{t('Installation Address')}</span><textarea placeholder={t('Jl. Contoh No. 1, South Jakarta')} class="wz-input" rows="3" maxlength="400" bind:value={f.install_address}></textarea></label>
			<div class="wz-field">
				<span class="wz-label">{t('Coordinates')}</span>
				<MapPicker bind:value={f.site_coords} />
				<p class="cap" style="margin: 6px 0 0">{t('Click the map or drag the pin to the installation point.')} <span class="code">{f.site_coords || '—'}</span></p>
			</div>
		{/if}
		<div class="f2">
			<label class="wz-field"><span class="wz-label">{t(doc.service_line !== 'CLOUD' ? 'Site Contact (Name)' : colo ? 'Person Bringing the Device (Name)' : 'Technical Contact (Name)')}</span><input placeholder="John Doe" class="wz-input" maxlength="120" bind:value={f.site_pic} /></label>
			<label class="wz-field"><span class="wz-label">{t(doc.service_line !== 'CLOUD' ? 'Site Contact Phone' : 'Phone')}</span><input placeholder="+62 812-0000-0000" class="wz-input" type="tel" maxlength="32" bind:value={f.site_phone} /></label>
		</div>
		<div class="f2">
			<label class="wz-field"><span class="wz-label">{doc.service_line !== 'CLOUD' ? t('Requested Installation Date') : colo ? t('Device Drop-off Date') : t('Preferred Activation Date')}</span><input data-empty={f.install_date ? undefined : ''} class="wz-input" type="date" bind:value={f.install_date} /></label>
			<label class="wz-field"><span class="wz-label">{t('Time')} ({t('Optional')})</span><input data-empty={f.install_time ? undefined : ''} class="wz-input" type="time" bind:value={f.install_time} /></label>
		</div>
		{#if otc > 0 && (doc.service_line === 'NETWORK' || f.flow === 'PROJECT')}
			<div class="wz-field">
				<span class="wz-label">{t('NRC Payment')}</span>
				<div style="display: flex; flex-direction: column; gap: 8px" role="radiogroup">
					{#each [['FULL', t('Paid in full'), `${idr(otc)} ${t('billed before installation')}`], f.flow === 'PARTNERSHIP' ? ['STAGED', t('Instalments 50 · 30 · 20'), `DP ${idr(Math.round(otc / 2))} · ${t('30% at the internal work order · 20% after SAC')}`] : f.flow === 'PROJECT' ? ['STAGED', t('Instalments 50 · 30 · 20'), `DP ${idr(Math.round(otc / 2))} · ${t('30% at the work order · 20% after SHC')}`] : ['DP70', t('DP 70% + 30%'), `DP ${idr(Math.round(otc * 0.7))} · ${t('30% after SHC')}`]] as [val, b, c] (val)}
						<label style="display: flex; gap: 10px; align-items: center; padding: 10px 12px; border-radius: 12px; border: 1px solid {(f.otc_terms || 'FULL') === val ? 'var(--primary)' : 'var(--line)'}; background: {(f.otc_terms || 'FULL') === val ? 'var(--primary-soft)' : 'transparent'}">
							<input type="radio" name="otc" value={val} bind:group={f.otc_terms} style="margin: 0; flex: none" />
							<span style="min-width: 0"><b style="display: block; font-size: 13.5px">{b}</b><span class="cap">{c}</span></span>
						</label>
					{/each}
				</div>
			</div>
		{/if}
	</div>
</section>
{#if staff && variant !== 'MANAGED'}
	<section class="wz-card">
		<CardHead title={t('Filled In by Our Team')} sub={t('Printed on the subscription form. Empty fields print the default.')} />
		<div class="stack">
			<div class="f2">
				{#each ours as [k, l, ph] (k)}
					<label class="wz-field"><span class="wz-label">{t(l)}</span><input class="wz-input" maxlength="120" placeholder={ph || t(k.endsWith('_pct') ? 'From Settings' : 'Set by the package')} bind:value={f[k]} /></label>
				{/each}
				<label class="wz-field"><span class="wz-label">{t('Contract Length (Months)')}</span><input class="wz-input" type="number" min="1" max="120" placeholder="12" bind:value={f.contract_months} /></label>
			</div>
			{#if variant === 'TRANSIT'}<dl class="kv"><dt>{t('Our Peering ASN')}</dt><dd>{peeringAsn || t('Set in Settings')}</dd></dl>{/if}
		</div>
	</section>
{/if}
{#if network}
	<section class="wz-card">
		<CardHead title={t('Technical Requirements')} sub={t('Filled in by you; our team sets the rest according to the package')} />
		<div class="stack">
			<div class="f2">
				{#if d.variant === 'NETWORK'}
					<label class="wz-field"><span class="wz-label">{t('IP Mode')}</span><select class="wz-input" bind:value={f.tech_ip_mode}>{#each sel('ip', ['Routing', 'Bridge']) as o (o)}<option>{o}</option>{/each}</select></label>
				{/if}
				<label class="wz-field"><span class="wz-label">IPv6</span><select class="wz-input" bind:value={f.tech_ipv6}>{#each ['Tidak', 'Ya'] as o (o)}<option value={o}>{o === 'Ya' ? t('Yes') : t('No')}</option>{/each}</select></label>
				<label class="wz-field"><span class="wz-label">Jumbo Frame</span><select class="wz-input" bind:value={f.tech_jumbo}>{#each ['Tidak', 'Ya'] as o (o)}<option value={o}>{o === 'Ya' ? t('Yes') : t('No')}</option>{/each}</select></label>
				<label class="wz-field"><span class="wz-label">MTU</span><input class="wz-input" inputmode="numeric" maxlength="5" bind:value={f.tech_mtu} placeholder="1500" /></label>
			</div>
			<label class="wz-field"><span class="wz-label">{t('Point B (your device)')} ({t('Optional')})</span><input class="wz-input" maxlength="160" bind:value={f.point_b} placeholder="APJII E7" /><p class="wz-hint">{t('For bandwidth internet and IP transit.')}</p></label>
			{#if d.variant === 'NETWORK'}
				<label class="wz-field"><span class="wz-label">Reverse DNS (PTR)</span><textarea class="wz-input" rows="3" maxlength="600" bind:value={f.tech_rdns} placeholder="103.255.255.254 mail.example.co.id"></textarea><p class="wz-hint">{t('One per line: IP address, space, host name. At most 5.')}</p></label>
				<div class="f2">
					{#each [['site_name', 'Location Name', 'Head Office'], ['site_building', 'Building / Floor / Room', 'Gedung A, Lt. 2, R. Server'], ['site_device', 'Device Placement', 'Rack 19", ruang server'], ['site_backup', 'Backup Contact', 'Jane Doe · 812-0000-0000'], ['site_bm', 'Building Management', 'John Doe · 812-0000-0000'], ['site_hours', 'Site Access Hours', '09:00–17:00 WIB']] as [k, l, ph] (k)}
						<label class="wz-field"><span class="wz-label">{t(l)}</span><input class="wz-input" placeholder={ph} maxlength="160" bind:value={f[k]} /></label>
					{/each}
				</div>
				<label class="wz-field"><span class="wz-label">{t('Building Requirements')}</span><input placeholder={t('Example: ID card required, weekdays only')} class="wz-input" maxlength="200" bind:value={f.site_rules} /></label>
			{:else}
				<div class="f2">
					<label class="wz-field"><span class="wz-label">ASN</span><input class="wz-input" maxlength="20" bind:value={f.bgp_asn} placeholder="AS64500" /></label>
					<label class="wz-field"><span class="wz-label">AS-SET</span><input placeholder="AS-EXAMPLE" class="wz-input" maxlength="80" bind:value={f.bgp_asset} /></label>
				</div>
				<label class="wz-field"><span class="wz-label">{t('Prefix Address')}</span><textarea placeholder="192.0.2.0/24" class="wz-input" rows="2" maxlength="600" bind:value={f.bgp_prefix}></textarea></label>
				<div class="f2">
					<label class="wz-field"><span class="wz-label">{t('Downstream ASN')}</span><input placeholder="AS64501, AS64502" class="wz-input" maxlength="200" bind:value={f.bgp_down_asn} /></label>
					<label class="wz-field"><span class="wz-label">{t('Downstream Prefixes')}</span><input placeholder="198.51.100.0/24" class="wz-input" maxlength="600" bind:value={f.bgp_down_prefix} /></label>
				</div>
				<p class="wz-hint">{t('ASN, AS-SET and every prefix (downstream included) must be registered to their owner at an RIR/NIR with valid route objects and RPKI.')}</p>
			{/if}
		</div>
	</section>
{/if}
