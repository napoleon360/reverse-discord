<script lang="ts">
	import DocLayout from '#lib/components/DocLayout.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<DocLayout doc={data.doc} nav={data.nav} widgets={data.widgets} section={{ label: 'Guides serveur', href: '/guides' }} domainBar />
