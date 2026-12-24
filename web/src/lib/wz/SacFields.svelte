<script module lang="ts">
	// Isian teknis SAC: titik A/B (Network) atau rack (Cloud), lalu hasil tes. Kosong = tidak dicetak.
	const POINTS = [['address', 'Address', 'Jl. Contoh 1'], ['coords', 'Coordinates', '-6.40000, 106.80000'], ['room', 'Building / room', 'Lt. 3, ruang server'], ['device', 'Device', 'Router'], ['sn', 'SN', 'SN123456'], ['port', 'Port / interface', 'ether1'], ['connector', 'Media / connector', 'FO SM SC/UPC'], ['odp', 'ODP / core', 'ODP-07 core 3'], ['ip', 'IP address', '10.0.0.1/30'], ['pic', 'Site contact', 'John Doe']];
	const RACK = [['rack_dc', 'Data center', 'Data Center Wise Cloud'], ['rack_room', 'Room / row', 'Hall 2, row C'], ['rack_no', 'Rack number', 'C-07'], ['rack_u', 'U position', 'U21-U22'], ['rack_side', 'Rack side', 'Front'], ['power_port', 'Power (PDU port)', 'PDU A 5, PDU B 5'], ['power_capacity', 'Power capacity', '1.000 VA'], ['uplink', 'Uplink', 'TOR port 14, 1 Gbps'], ['access_list', 'Registered access', '2 orang']];
	const TESTS = [['test_optic', 'Optical attenuation', '>= -25 dBm', '-18,6 dBm'], ['test_down', 'Download speed', '>= 95%', '100,4 Mbps'], ['test_up', 'Upload speed', '>= 95%', '99,8 Mbps'], ['test_latency', 'Latency to IIX', '<= 10 ms', '3 ms'], ['test_loss', 'Packet loss', '<= 0,5%', '0%']];
	const CLOUD_TESTS = [['test_power', 'Power A and B', 'On', 'On'], ['test_link', 'Uplink', 'Up', '1 Gbps'], ['test_temp', 'Rack temperature', '18-27 C', '22 C'], ['test_ping', 'Ping to IIX', '<= 10 ms', '2 ms']];
	export const SAC_KEYS: string[] = [
		'cable_length', 'rack_devices', 'work_type', 'media', 'interface', 'capacity', 'route', 'customer_po', 'loaned_devices', 'cpe_signal',
		...POINTS.flatMap(([k]) => [`a_${k}`, `b_${k}`]),
		...RACK.map(([k]) => k),
		...CLOUD_TESTS.map(([k]) => k),
		...[...TESTS, ...CLOUD_TESTS].flatMap(([k]) => [`${k}_std`, `${k}_ok`])
	];
</script>

<script lang="ts">
	import { t } from '$lib/i18n.svelte';
	let { f = $bindable(), cloud = false }: { f: Record<string, string>; cloud?: boolean } = $props();
</script>

<div class="f2">
	<label class="wz-field"><span class="wz-label">{t('Type of work')}</span><select class="wz-input" bind:value={f.work_type}><option value="">—</option>{#each ['New installation', 'Upgrade', 'Relocation'] as o (o)}<option value={t(o)}>{t(o)}</option>{/each}</select></label>
	<label class="wz-field"><span class="wz-label">{t('Customer PO number')}</span><input class="wz-input" maxlength="80" placeholder="PO-001/2026" bind:value={f.customer_po} /></label>
	<label class="wz-field"><span class="wz-label">{t('Media')}</span><input class="wz-input" maxlength="80" placeholder={t('Optical fibre')} bind:value={f.media} /></label>
	<label class="wz-field"><span class="wz-label">{t('Interface')}</span><input class="wz-input" maxlength="80" placeholder="1000BASE-LX" bind:value={f.interface} /></label>
	<label class="wz-field"><span class="wz-label">{t('Capacity')}</span><input class="wz-input" maxlength="80" placeholder="100 Mbps" bind:value={f.capacity} /></label>
	<label class="wz-field"><span class="wz-label">{t('Route')}</span><input class="wz-input" maxlength="160" placeholder={t('POP to customer site')} bind:value={f.route} /></label>
</div>
<label class="wz-field"><span class="wz-label">{t('Signal at customer device')}</span><input class="wz-input" maxlength="80" placeholder="-19,2 dBm" bind:value={f.cpe_signal} /></label>
<label class="wz-field"><span class="wz-label">{t('Loaned devices')}</span><textarea class="wz-input" rows="3" maxlength="500" placeholder={t('One per line: Device | SN | Qty | Location')} bind:value={f.loaned_devices}></textarea></label>

{#if cloud}
	<div class="wz-field">
		<span class="wz-label">{t('Rack')}</span>
		<div class="g g3">
			{#each RACK as [k, l, ph] (k)}
				<label class="wz-field"><span class="wz-hint">{t(l)}</span><input class="wz-input" maxlength="200" placeholder={ph} bind:value={f[k]} /></label>
			{/each}
		</div>
	</div>
	<label class="wz-field"><span class="wz-label">{t('Hosted Devices')}</span><textarea class="wz-input" rows="3" maxlength="500" placeholder={t('One per line: Device | U | SN')} bind:value={f.rack_devices}></textarea></label>
{:else}
	<div class="f2">
		{#each [['a', 'Point A'], ['b', 'Point B']] as [side, title] (side)}
			<div class="stack">
				<span class="wz-label">{t(title)}</span>
				{#each POINTS as [k, l, ph] (k)}
					<label class="wz-field"><span class="wz-hint">{t(l)}</span><input class="wz-input" maxlength="200" placeholder={ph} bind:value={f[`${side}_${k}`]} /></label>
				{/each}
			</div>
		{/each}
	</div>
	<label class="wz-field"><span class="wz-label">{t('Cable Length')}</span><input class="wz-input" maxlength="80" placeholder="1.250 m" bind:value={f.cable_length} /></label>
{/if}
<div class="wz-field">
	<span class="wz-label">{t('Activation Test Results (Optional)')}</span>
	{#each cloud ? CLOUD_TESTS : TESTS as [k, l, std, ph] (k)}
		<div class="g g3">
			<label class="wz-field"><span class="wz-hint">{t(l)}</span><input class="wz-input" maxlength="80" placeholder={ph} bind:value={f[k]} /></label>
			<label class="wz-field"><span class="wz-hint">{t('Standard')}</span><input class="wz-input" maxlength="80" placeholder={std} bind:value={f[`${k}_std`]} /></label>
			<label class="wz-field"><span class="wz-hint">Status</span><select class="wz-input" bind:value={f[`${k}_ok`]}><option value="">—</option><option value="PASS">{t('Pass')}</option><option value="FAIL">{t('Fail')}</option></select></label>
		</div>
	{/each}
	<p class="wz-hint">{t('Printed on the activation report. Leave empty if not tested.')}</p>
</div>
