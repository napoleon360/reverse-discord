<script lang="ts">
	import { link } from '#lib/paths.ts';
	import { siteConfig } from '#lib/siteConfig.ts';
</script>

<footer>
	<div class="wrap grid">
		<div class="about">
			<p class="name">rcord</p>
			<p class="note">
				Logiciel libre sous licence MIT. Ce site est statique : aucun cookie, aucune mesure d’audience, aucune requête vers un tiers.
			</p>
		</div>
		<nav aria-label="Pied de page, produit">
			<p class="head">Produit</p>
			<a href={link('/fonctionnalites')}>Fonctionnalités</a>
			<a href={link('/download')}>Télécharger</a>
			<a href={link('/securite')}>Sécurité & E2EE</a>
			<a href={link('/faq')}>FAQ</a>
		</nav>
		<nav aria-label="Pied de page, hébergement">
			<p class="head">Héberger</p>
			<a href={link('/guides')}>Guides serveur</a>
			<a href={link('/guides/variables')}>Variables et générateur</a>
			<a href={link('/guides/nex')}>Bot Nex</a>
			<a href={link('/depannage')}>Dépannage</a>
		</nav>
		<nav aria-label="Pied de page, projet">
			<p class="head">Projet</p>
			<a href={siteConfig.repoUrl} target="_blank" rel="noopener noreferrer">Code source</a>
			<a href={siteConfig.allReleasesUrl} target="_blank" rel="noopener noreferrer">Versions</a>
			<a href={siteConfig.issuesUrl} target="_blank" rel="noopener noreferrer">Signaler un problème</a>
		</nav>
	</div>
</footer>

<style>
	footer {
		margin-top: 96px;
		border-top: 1px solid var(--rule);
		background: var(--surface-2);
		padding: 44px 0 52px;
	}

	.grid {
		display: grid;
		grid-template-columns: 1.6fr 1fr 1fr 1fr;
		gap: 32px;
	}

	.name {
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 1.25rem;
		letter-spacing: -0.045em;
	}

	.note {
		margin-top: 8px;
		max-width: 44ch;
		color: var(--ink-2);
		font-size: 0.875rem;
	}

	nav {
		display: flex;
		flex-direction: column;
		gap: 2px;
		font-size: 0.9rem;
	}

	.head {
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
		margin-bottom: 6px;
	}

	nav a {
		display: inline-flex;
		align-items: center;
		min-height: 32px;
		color: var(--ink);
		text-decoration: none;
	}

	nav a:hover {
		text-decoration: underline;
	}

	@media (max-width: 760px) {
		.grid {
			grid-template-columns: 1fr 1fr;
		}

		.about {
			grid-column: 1 / -1;
		}

		nav a {
			min-height: 44px;
		}
	}
</style>
