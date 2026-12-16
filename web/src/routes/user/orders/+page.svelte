<script lang="ts">
	/*
	 * KONTRAK LAYOUT — Pesan layanan
	 * Mobile (<768): form pesanan di atas (field 1 kolom, 44px), daftar pesanan di bawah; tombol kirim lebar penuh.
	 * Tablet (768–1023): form dan daftar tetap bertumpuk, tetapi Jumlah + Siklus jadi 2 kolom; gap-5.
	 * Desktop (≥1024): grid 3 kolom: form 1 kolom (sticky di atas), daftar 2 kolom.
	 * Overlap diantisipasi: nama produk + harga panjang di select (w-full min-w-0), catatan review panjang (break-words).
	 */
	import { onMount } from 'svelte';
	import { t } from '$lib/i18n.svelte';
	import { idr, date, label } from '$lib/format';
	import { orderStatus } from '$lib/status';
	import { postForm } from '$lib/api';
	import { toast } from '$lib/toast.svelte';
	import { PageData } from '$lib/page.svelte';
	import { inputCls, textareaCls, labelCls } from '$lib/ui';
	import Card from '$lib/components/Card.svelte';
	import Badge from '$lib/components/Badge.svelte';
	import Banner from '$lib/components/Banner.svelte';
	import Button from '$lib/components/Button.svelte';
	import ListRow from '$lib/components/ListRow.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import SkeletonList from '$lib/components/SkeletonList.svelte';
	import LoadError from '$lib/components/LoadError.svelte';

	type Product = { id: string; name: string; unit_price: number; setup_fee: number };
	type Order = { product_name: string; quantity: number; billing_cycle: string; created_at: string; review_note: string | null; doc_number: string | null; status: string };
	const pd = new PageData<{ products: Product[]; orders: Order[]; verified: boolean }>(() => '/user/orders');
	onMount(() => pd.load());

	let form = $state({ product_id: '', quantity: '1', billing_cycle: 'MONTHLY', notes: '' });
	let busy = $state(false);
	const verified = $derived(pd.data?.verified ?? true);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		const res = await postForm('/user/orders', form);
		busy = false;
		toast(res.message ?? (res.ok ? t('Order submitted.') : t('Something went wrong. Try again.')), res.ok ? 'success' : 'error');
		if (res.ok) { form = { product_id: '', quantity: '1', billing_cycle: 'MONTHLY', notes: '' }; pd.load(true); }
	}
</script>

<div class="grid grid-cols-1 items-start gap-4 md:gap-5 lg:grid-cols-3">
	<Card title={t('New Order')} class="lg:sticky lg:top-20">
		{#if pd.data && !verified}<Banner tone="warning">{t('Ordering opens once your account is verified.')}</Banner>{/if}
		<form class="flex flex-col gap-4" onsubmit={submit}>
			<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Service')}</span>
				<select bind:value={form.product_id} required disabled={!verified || pd.loading} class={inputCls}>
					<option value="">{t('Choose a service…')}</option>
					{#each pd.data?.products ?? [] as p (p.id)}
						<option value={p.id}>{p.name} · {idr(p.unit_price)}{t('/mo')}{#if p.setup_fee} {t('+ setup')} {idr(p.setup_fee)}{/if}</option>
					{/each}
				</select>
			</label>
			<div class="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-1 xl:grid-cols-2">
				<label class="flex min-w-0 flex-col gap-1.5"><span class={labelCls}>{t('Quantity')}</span>
					<input type="number" min="1" max="1000" bind:value={form.quantity} required disabled={!verified} class={inputCls} /></label>
				<label class="flex min-w-0 flex-col gap-1.5"><span class={labelCls}>{t('Billing Cycle')}</span>
					<select bind:value={form.billing_cycle} disabled={!verified} class={inputCls}>
						<option value="MONTHLY">{t('Monthly')}</option><option value="QUARTERLY">{t('Quarterly')}</option><option value="ANNUALLY">{t('Annually')}</option>
					</select></label>
			</div>
			<label class="flex flex-col gap-1.5"><span class={labelCls}>{t('Notes')}</span>
				<textarea rows="3" maxlength="1000" bind:value={form.notes} disabled={!verified} class={textareaCls}></textarea></label>
			<p class="text-[12px] text-ink-3">{t('Final prices, VAT and setup fees appear on the quotation.')}</p>
			<Button type="submit" icon="send" loading={busy} disabled={!verified || pd.loading} class="w-full md:ml-auto md:w-auto">{t('Submit Order')}</Button>
		</form>
	</Card>

	<Card title={t('My Orders')} sub={pd.data ? `${pd.data.orders.length} ${t('orders')}` : ''} class="lg:col-span-2">
		{#if pd.loading}
			<SkeletonList rows={3} />
		{:else if pd.failed}
			<LoadError retry={() => pd.load()} />
		{:else if pd.data && pd.data.orders.length === 0}
			<EmptyState icon="shopping-cart" title={t('No orders yet')} text={t('Order a service with the form.')} />
		{:else if pd.data}
			<ul class="flex flex-col gap-2">
				{#each pd.data.orders as o, i (i)}
					{@const st = orderStatus(o.status)}
					<li>
						<ListRow title="{o.product_name} × {o.quantity}">
							{#snippet meta()}{t(label(o.billing_cycle))} · {date(o.created_at)}{#if o.doc_number} {t('· quotation')} <span class="font-mono">{o.doc_number}</span>{/if}{#if o.review_note} · {o.review_note}{/if}{/snippet}
							{#snippet end()}<Badge tone={st[0]}>{t(st[1])}</Badge>{/snippet}
						</ListRow>
					</li>
				{/each}
			</ul>
		{/if}
	</Card>
</div>
