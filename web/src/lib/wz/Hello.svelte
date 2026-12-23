<script lang="ts">
	/*
	 * Kartu sambutan di atas Ringkasan (72px; di HP 96px kalau ada badge verifikasi, latar aurora ikut tema): inisial · sapaan (diketik tiap halaman dibuka) · nama + badge.
	 * Sapaan: login pertama habis registrasi "bergabung", login pertama lain "datang", berikutnya "datang kembali";
	 * setelah pindah menu lalu balik = sapaan jam. Refresh tanpa pindah menu tetap sapaan login. Badge verifikasi hanya untuk Terverifikasi Lanjutan (hijau) dan yang sedang diperiksa (kuning).
	 */
	import { onMount } from 'svelte';
	import { session } from '$lib/session.svelte';
	import { t } from '$lib/i18n.svelte';
	import { LEVEL_SHORT } from '$lib/users';

	const me = $derived(session.me);
	const g = $derived(me?.greeting ?? null);
	const name = $derived(g?.name || me?.user.name || me?.user.email || '');
	const initials = $derived(name.replace(/^(PT|CV)\.?\s+/i, '').split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join('').toUpperCase());
	const role = $derived.by(() => {
		if (!me || !g) return '';
		if (me.user.is_staff) return t(LEVEL_SHORT[me.user.level ?? ''] ?? (me.user.is_superuser ? 'Administrator' : 'Staff'));
		return g.position ? t(g.position) : '';
	});
	const verified = $derived(g?.verification === 'ADVANCED' ? t('Advanced Verified') : g?.verification === 'REVIEW' ? t('Under Review') : '');

	function byHour() {
		const h = new Date().getHours();
		return h >= 4 && h < 11 ? 'Good morning!' : h >= 11 && h < 15 ? 'Good day!' : h >= 15 && h < 18 ? 'Good afternoon!' : 'Good evening!';
	}
	let text = $state('');
	let typing = $state(false);

	onMount(() => {
		if (!me || !g) return;
		const id = `${me.user.id}:${g.login}`;
		let away = false;
		try { away = sessionStorage.getItem('wz-hello-away') === id; } catch { /* private mode */ }
		const full = t(away ? byHour() : g.kind === 'join' ? 'Welcome aboard!' : g.kind === 'first' ? 'Welcome!' : 'Welcome back!');
		let timer = 0;
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) text = full;
		else {
			typing = true;
			let n = 0;
			const step = () => {
				text = full.slice(0, ++n);
				timer = window.setTimeout(n < full.length ? step : () => (typing = false), n < full.length ? 70 : 1600);
			};
			timer = window.setTimeout(step, 250);
		}
		// onDestroy tidak jalan saat refresh, jadi hanya pindah menu yang dihitung "sudah pergi".
		return () => {
			clearTimeout(timer);
			try { sessionStorage.setItem('wz-hello-away', id); } catch { /* private mode */ }
		};
	});
</script>

{#if me && g}
	<section class="wz-hello">
		<span class="wz-hello__av" aria-hidden="true">{initials}</span>
		<div class="wz-hello__in">
			<p class="wz-hello__s">{text}{#if typing}<i class="wz-hello__c" aria-hidden="true"></i>{/if}</p>
			<p class="wz-hello__n"><b>{name}</b>{#if role}<span class="wz-hello__tag">{role}</span>{/if}</p>
			{#if verified}<span class="wz-hello__tag wz-hello__ver" class:wait={g.verification === 'REVIEW'}>{g.verification === 'ADVANCED' ? '✓ ' : ''}{verified}</span>{/if}
		</div>
	</section>
{/if}
