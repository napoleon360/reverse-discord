<script lang="ts">
	import IndexList from '#lib/components/IndexList.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>Fonctionnalités · rcord</title>
	<meta name="description" content="Le guide utilisateur de rcord : messagerie, profils, vocal, sécurité du compte, mini-jeux, personnalisation et application Windows." />
</svelte:head>

<IndexList
	title="Tout ce que fait rcord"
	intro="Le guide utilisateur, domaine par domaine, avec les limites exactes de chaque fonction et ce qui n’a pas encore été essayé en conditions réelles."
	groups={data.groups}
/>
