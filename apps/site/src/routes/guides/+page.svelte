<script lang="ts">
	import DomainBar from '#lib/components/DomainBar.svelte';
	import IndexList from '#lib/components/IndexList.svelte';
	import { link } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const path = [
		{ href: '/guides/raspberry-pi', label: 'Installer', note: 'Pi 4, Docker, Linux ou local' },
		{ href: '/guides/caddy-https', label: 'Passer en HTTPS', note: 'Caddy et votre domaine' },
		{ href: '/guides/premier-admin', label: 'Créer l’administrateur', note: 'par la machine' },
		{ href: '/guides/vocal-turn-pare-feu', label: 'Ouvrir le vocal', note: '443 et 50000/udp' },
		{ href: '/guides/sauvegardes', label: 'Sauvegarder', note: 'avant d’inviter du monde' }
	];
</script>

<svelte:head>
	<title>Guides serveur · rcord</title>
	<meta name="description" content="Installer, configurer et exploiter une instance rcord : chaque guide suit la même trame, avec les variables exactes du code." />
</svelte:head>

<IndexList
	title="Guides serveur"
	intro="Chaque guide suit la même trame : prérequis, étapes numérotées, variables exactes, vérification, erreurs fréquentes. Saisissez votre adresse une fois : toutes les commandes s’y adaptent."
	groups={data.groups}
>
	<div class="context">
		<DomainBar />
		<p class="echo">
			Exemple en direct : l’adresse de retour GitHub sera
			<code data-testid="domain-echo">{site.domain.origin}/api/v1/connections/github/callback</code>
		</p>
	</div>
	<section class="path" aria-labelledby="path-title">
		<h2 id="path-title">Première installation, dans l’ordre</h2>
		<ol>
			{#each path as step (step.href)}
				<li>
					<a href={link(step.href)}><span class="label">{step.label}</span><span class="note">{step.note}</span></a>
				</li>
			{/each}
		</ol>
	</section>
</IndexList>

<style>
	.context {
		margin-top: 32px;
		max-width: 980px;
	}

	.echo {
		margin-top: 10px;
		font-size: 0.875rem;
		color: var(--ink-2);
	}

	.echo code {
		overflow-wrap: anywhere;
		color: var(--ink);
	}

	.path {
		margin-top: 48px;
	}

	.path h2 {
		font-size: 1.1rem;
		letter-spacing: -0.015em;
	}

	ol {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 0;
		margin: 14px 0 0;
		padding: 0;
		list-style: none;
		counter-reset: step;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius);
		background: var(--surface);
		overflow: hidden;
	}

	li {
		counter-increment: step;
	}

	li + li {
		border-left: 1px solid var(--rule);
	}

	.path a {
		display: flex;
		flex-direction: column;
		gap: 2px;
		height: 100%;
		padding: 14px 16px 16px;
		color: var(--ink);
		text-decoration: none;
		transition: background-color 0.2s ease;
	}

	.path a::before {
		content: counter(step, decimal-leading-zero);
		font-family: var(--font-mono);
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--accent);
	}

	.path a:hover {
		background: var(--surface-2);
	}

	.label {
		font-family: var(--font-display);
		font-weight: 620;
		letter-spacing: -0.02em;
		font-size: 1.05rem;
	}

	.note {
		font-size: 0.8125rem;
		color: var(--ink-2);
	}

	@media (max-width: 860px) {
		ol {
			grid-template-columns: 1fr;
		}

		li + li {
			border-left: 0;
			border-top: 1px solid var(--rule);
		}
	}
</style>
