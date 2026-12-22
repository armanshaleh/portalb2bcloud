<script lang="ts">
	let { tone = 'neutral', text }: { tone?: string; text: string } = $props();
</script>

<span class="wz-badge wz-badge--{tone}">{text}</span>
