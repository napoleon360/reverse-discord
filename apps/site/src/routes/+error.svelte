<script lang="ts">
	import { page } from '$app/state';
	import { link } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';
</script>

<svelte:head>
	<title>Page introuvable · rcord</title>
</svelte:head>

<section class="wrap lost">
	<p class="marker">Erreur {page.status}</p>
	<h1>Cette page n’existe pas.</h1>
	<p>L’adresse a peut-être changé. Cherchez ce qu’il vous faut, ou repartez d’un sommaire.</p>
	<div class="row">
		<button type="button" class="btn btn-primary" onclick={() => (site.paletteOpen = true)}>Rechercher dans le site</button>
		<a class="btn" href={link('/guides')}>Guides serveur</a>
		<a class="btn" href={link('/')}>Accueil</a>
	</div>
</section>

<style>
	.lost {
		padding-top: 96px;
		padding-bottom: 96px;
	}

	h1 {
		margin-top: 12px;
		font-size: clamp(2.2rem, 1.4rem + 3vw, 3.6rem);
	}

	p {
		margin-top: 14px;
		color: var(--ink-2);
		max-width: 56ch;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 28px;
	}
</style>
