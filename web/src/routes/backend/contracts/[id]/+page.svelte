<script lang="ts">
	import { page } from '$app/state';
	import ContractViewer from '$lib/wz/ContractViewer.svelte';
</script>

<ContractViewer id={page.data.id as string} area="backend" />
