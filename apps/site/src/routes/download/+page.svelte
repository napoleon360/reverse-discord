<script lang="ts">
	import Download from '@lucide/svelte/icons/download';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import Globe from '@lucide/svelte/icons/globe';
	import { onMount } from 'svelte';
	import { enhance, glow, scrollable, slider } from '#lib/actions.ts';
	import Calculator from '#lib/components/Calculator.svelte';
	import { link } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';
	import { siteConfig } from '#lib/siteConfig.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Os = 'windows' | 'macos' | 'linux' | 'android' | 'ios' | 'inconnu';
	type TabId = 'docker' | 'pi' | 'linux' | 'sources';

	const OS_LABEL: Record<Os, string> = { windows: 'Windows', macos: 'macOS', linux: 'Linux', android: 'Android', ios: 'iOS', inconnu: 'votre système' };
	const TABS: Array<{ id: TabId; label: string; status: string; guide: string; guideLabel: string; intro: string; after: string }> = [
		{
			id: 'docker',
			label: 'Docker',
			status: 'Fichier Compose écrit, jamais construit en conditions réelles',
			guide: '/guides/docker',
			guideLabel: 'Guide Docker complet',
			intro: 'Deux conteneurs, rcord-server et rcord-voice, sur un pont privé. Le serveur n’écoute que sur 127.0.0.1:8080 : Caddy reste sur l’hôte.',
			after: 'Renseignez .env avant le démarrage, puis installez le Caddyfile sur l’hôte.'
		},
		{
			id: 'pi',
			label: 'Pi 4',
			status: 'Scripts écrits, jamais exécutés sur un vrai Raspberry Pi',
			guide: '/guides/raspberry-pi',
			guideLabel: 'Guide Raspberry Pi complet',
			intro: 'Le script compile pour ARM64 depuis votre poste, copie le tout sur le Pi et y installe les services systemd, Caddy, le pare-feu, Nex et Stockfish.',
			after: 'Le premier passage crée /etc/rcord/rcord.env et s’arrête : complétez-le, puis lancez le second.'
		},
		{
			id: 'linux',
			label: 'Linux',
			status: 'Mêmes chemins que le script du Pi, à la main',
			guide: '/guides/linux',
			guideLabel: 'Guide Linux x86_64 complet',
			intro: 'Compilez les trois binaires et l’interface, puis installez-les dans /opt/rcord avec les unités systemd du dépôt.',
			after: 'Il faut Rust stable, Node 22 et les outils de compilation de votre distribution.'
		},
		{
			id: 'sources',
			label: 'Sources',
			status: 'Le chemin le plus essayé : Windows, en local',
			guide: '/guides/installation-locale',
			guideLabel: 'Guide d’installation locale',
			intro: 'Pour essayer rcord sur votre machine : le script tire des secrets de développement, prépare Nex et lance l’instance sur le port 8080.',
			after: 'Ouvrez ensuite http://localhost:8080 et créez un compte.'
		}
	];

	let os = $state<Os>('inconnu');
	let tab = $state<TabId>('docker');

	const current = $derived(TABS.find((entry) => entry.id === tab) ?? TABS[0]);

	function detect(): Os {
		const agent = navigator.userAgent.toLowerCase();
		if (/android/.test(agent)) return 'android';
		if (/iphone|ipad|ipod/.test(agent)) return 'ios';
		if (/windows/.test(agent)) return 'windows';
		if (/mac os x|macintosh/.test(agent)) return navigator.maxTouchPoints > 1 ? 'ios' : 'macos';
		if (/linux|x11|cros/.test(agent)) return 'linux';
		return 'inconnu';
	}

	onMount(() => {
		os = detect();
	});

	function keys(event: KeyboardEvent): void {
		const index = TABS.findIndex((entry) => entry.id === tab);
		let next = index;
		if (event.key === 'ArrowRight') next = (index + 1) % TABS.length;
		else if (event.key === 'ArrowLeft') next = (index - 1 + TABS.length) % TABS.length;
		else if (event.key === 'Home') next = 0;
		else if (event.key === 'End') next = TABS.length - 1;
		else return;
		event.preventDefault();
		const target = TABS[next];
		if (!target) return;
		tab = target.id;
		document.getElementById(`tab-${target.id}`)?.focus();
	}
</script>

<svelte:head>
	<title>Télécharger et installer · rcord</title>
	<meta name="description" content="Installer l’application Windows de rcord, vérifier son empreinte SHA-256, et déployer rcord-server sous Docker, sur un Raspberry Pi 4 ou sous Linux." />
</svelte:head>

<div class="wrap page" use:enhance={{ domain: site.domain, key: 'download' }}>
	<header class="top">
		<h1>Télécharger rcord</h1>
		<p class="intro">
			L’application de bureau est pour les membres. Le serveur est pour la personne qui héberge. Sans rien installer, rcord s’utilise aussi dans un navigateur, à l’adresse de votre instance.
		</p>
		<p class="detected" data-os={os} data-testid="os-detected" aria-live="polite">
			{#if os === 'windows'}
				Vous êtes sous Windows : l’installateur ci-dessous est fait pour votre machine.
			{:else if os === 'inconnu'}
				L’application de bureau existe pour Windows 10 et 11, en 64 bits.
			{:else}
				Vous êtes sous {OS_LABEL[os]} : il n’existe pas d’application pour ce système. Utilisez rcord dans votre navigateur.
			{/if}
		</p>
	</header>

	<section class="split" aria-labelledby="app-title">
		<div class="card primary" use:glow class:dim={os !== 'windows' && os !== 'inconnu'}>
			<p class="kind">Application de bureau</p>
			<h2 id="app-title">rcord pour Windows</h2>
			<p class="about">Windows 10 et 11, 64 bits. Installation pour vous seul, dans <code>%LOCALAPPDATA%\rcord</code>, sans droit d’administrateur.</p>
			<div class="actions">
				<a class="btn btn-primary" href={siteConfig.releasesUrl} target="_blank" rel="noopener noreferrer" data-testid="download-exe">
					<Download size={18} strokeWidth={1.75} aria-hidden="true" />Télécharger l’installateur
				</a>
				<a class="btn" href={siteConfig.allReleasesUrl} target="_blank" rel="noopener noreferrer">Toutes les versions<ExternalLink size={15} strokeWidth={1.75} aria-hidden="true" /></a>
			</div>
			<ul class="files">
				<li><code>{siteConfig.release.installer}</code><span>installateur</span></li>
				<li><code>{siteConfig.release.portable}</code><span>version portable</span></li>
				<li><code>{siteConfig.release.checksums}</code><span>empreintes</span></li>
			</ul>
			<p class="fine">Si la page des versions répond 404, le dépôt n’est pas encore public : demandez l’installateur à la personne qui héberge votre instance.</p>
		</div>
		<div class="card">
			<p class="kind">Sans installation</p>
			<h2>Dans le navigateur</h2>
			<p class="about">Ouvrez l’adresse de votre instance. Le serveur sert lui-même l’interface complète : messages, voix, vidéo, partage d’écran, fichiers et réglages.</p>
			<p class="url"><Globe size={16} strokeWidth={1.75} aria-hidden="true" /><span class="dyn" data-dyn="origin">{siteConfig.defaultDomain}</span></p>
			<p class="fine">Le micro, la caméra et le partage d’écran exigent une adresse en <code>https://</code>. Seul Chrome a été essayé.</p>
		</div>
	</section>

	<section class="block" aria-labelledby="install-title">
		<div class="lead">
			<h2 id="install-title">Installer</h2>
			<p>Quatre étapes, en français.</p>
		</div>
		<ol class="steps">
			<li>
				<h3>Lancez l’installateur</h3>
				<p>Double-cliquez sur <code>{siteConfig.release.installer}</code>. L’assistant demande « Suivant », « Installer », puis « Fermer ».</p>
			</li>
			<li>
				<h3>Passez SmartScreen</h3>
				<p>L’installateur n’est pas signé. Windows peut afficher « Windows a protégé votre ordinateur » : vérifiez d’abord l’empreinte, puis « Informations complémentaires » et « Exécuter quand même ».</p>
			</li>
			<li>
				<h3>Saisissez l’adresse du serveur</h3>
				<p>Au premier lancement, entrez l’adresse HTTPS de votre instance. Elle reste mémorisée sur le poste.</p>
			</li>
			<li>
				<h3>Autorisez le micro</h3>
				<p>Au premier appel, WebView2 demande l’accès au micro, puis à la caméra. Sur Windows 10 et 11 à jour, WebView2 est déjà présent.</p>
			</li>
		</ol>
		<div class="extra">
			<p>Installation sans aucune question, raccourcis compris :</p>
			{@html data.silent}
			<p>La version portable se lance sans installation, mais Windows n’affiche alors pas ses notifications de façon fiable, et les liens <code>rcord://</code> ne sont pas associés.</p>
		</div>
	</section>

	<section class="block" id="verifier" aria-labelledby="verify-title">
		<div class="lead">
			<h2 id="verify-title">Vérifier le téléchargement</h2>
			<p>Chaque version publie ses empreintes SHA-256 dans <code>{siteConfig.release.checksums}</code>. Téléchargez ce fichier à côté de l’installateur, puis comparez dans PowerShell.</p>
		</div>
		<div class="extra">
			{@html data.verify}
			<p>La dernière ligne doit afficher <code>True</code>. Si elle affiche <code>False</code>, supprimez le fichier et téléchargez-le de nouveau.</p>
			<aside class="callout callout-warning">
				<p class="callout-title">Ce que SmartScreen veut dire ici</p>
				<p>
					L’installateur n’a pas de signature de code : Windows ne peut pas dire qui l’a produit. L’empreinte prouve seulement que le fichier est celui de la page des versions. Si vous ne faites pas confiance à cette page, compilez
					l’application depuis les sources.
				</p>
			</aside>
		</div>
	</section>

	<section class="block" aria-labelledby="diff-title">
		<div class="lead">
			<h2 id="diff-title">Application ou navigateur</h2>
			<p>La même interface, le même serveur. L’application ajoute ce qu’un onglet ne peut pas faire.</p>
		</div>
		<div class="table-wrap" use:scrollable role="region" aria-label="Différences entre le navigateur et l’application Windows">
			<table>
				<thead><tr><th scope="col">Fonction</th><th scope="col">Navigateur</th><th scope="col">Application Windows</th></tr></thead>
				<tbody>
					<tr><td>Messages, vocal, vidéo, mini-jeux</td><td>Oui</td><td>Oui</td></tr>
					<tr><td>Passkeys</td><td>Celles du navigateur</td><td>Windows Hello, par <code>webauthn.dll</code></td></tr>
					<tr><td>Partage d’écran</td><td>Sélecteur du navigateur</td><td>Capture native de l’écran ou d’une fenêtre, avec le son</td></tr>
					<tr><td>Notifications</td><td>Celles du navigateur, après autorisation</td><td>Celles de Windows, sans autorisation à donner</td></tr>
					<tr><td>Raccourcis pendant un appel</td><td>Fenêtre au premier plan</td><td>Dans tout Windows</td></tr>
					<tr><td>Zone de notification, démarrage avec Windows</td><td>Non</td><td>Oui</td></tr>
					<tr><td>Mini-overlay vocal, activité en cours</td><td>Non</td><td>Oui</td></tr>
					<tr><td>Liens <code>rcord://</code></td><td>Non</td><td>Oui, une fois installée</td></tr>
				</tbody>
			</table>
		</div>
		<p class="after"><a href={link('/fonctionnalites/bureau-windows')}>Tout ce que fait l’application Windows</a></p>
	</section>

	<section class="block" id="serveur" aria-labelledby="server-title">
		<div class="lead">
			<h2 id="server-title">Déployer rcord-server</h2>
			<p>
				Une instance, ce sont trois programmes : <code>rcord-server</code> (API, temps réel, interface), <code>rcord-voice</code> (relais vocal) et <code>rcord-cli</code> (administration), plus une base SQLite. Il n’existe pas encore de binaires
				publiés pour le serveur : chaque chemin compile depuis les sources.
			</p>
		</div>
		<div class="deploy">
			<div class="tabs" role="tablist" aria-label="Chemin de déploiement" tabindex="-1" onkeydown={keys} use:slider={tab}>
				{#each TABS as entry (entry.id)}
					<button
						type="button"
						role="tab"
						id="tab-{entry.id}"
						aria-selected={tab === entry.id}
						aria-controls="panel-deploy"
						tabindex={tab === entry.id ? 0 : -1}
						data-active={tab === entry.id}
						data-testid="deploy-{entry.id}"
						onclick={() => (tab = entry.id)}>{entry.label}</button
					>
				{/each}
				<span class="bar" data-slider aria-hidden="true"></span>
			</div>
			{#if current}
				{#key current.id}
					<div class="panel" role="tabpanel" id="panel-deploy" aria-labelledby="tab-{current.id}" tabindex="0">
						<p class="status">{current.status}</p>
						<p>{current.intro}</p>
						{@html data.tabs[current.id]}
						<p>{current.after}</p>
						<p>Vérifiez ensuite que l’instance répond :</p>
						{@html data.tabs.health}
						<a class="btn" href={link(current.guide)}>{current.guideLabel}</a>
					</div>
				{/key}
			{/if}
		</div>
	</section>

	<section class="block" id="calculateur" aria-labelledby="calc-title">
		<div class="lead">
			<h2 id="calc-title">De quelle machine avez-vous besoin ?</h2>
			<p>Une estimation à partir des mesures du dépôt, faites sur Windows. Le Raspberry Pi lui-même reste à mesurer : lisez ces chiffres comme un ordre de grandeur.</p>
		</div>
		<Calculator />
	</section>
</div>

<style>
	.page {
		padding-top: 56px;
	}

	h1 {
		font-size: clamp(2.4rem, 1.5rem + 3.4vw, 4rem);
	}

	.intro {
		margin-top: 18px;
		max-width: 62ch;
		font-size: 1.15rem;
		line-height: 1.5;
		color: var(--ink-2);
	}

	.detected {
		display: inline-block;
		margin-top: 20px;
		padding: 8px 14px;
		border: 1px solid var(--rule-strong);
		border-left: 3px solid var(--accent-fill);
		border-radius: var(--radius);
		background: var(--surface);
		font-size: 0.95rem;
	}

	.detected[data-os='windows'] {
		border-left-color: var(--ok);
	}

	.split {
		display: grid;
		grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
		gap: 20px;
		margin-top: 36px;
	}

	.card {
		padding: 26px;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg);
		background: var(--surface);
	}

	.card.primary {
		border-color: var(--ink);
	}

	.card.dim {
		border-color: var(--rule-strong);
	}

	.kind {
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
	}

	.card h2 {
		margin-top: 8px;
		font-size: 1.9rem;
	}

	.about {
		margin-top: 10px;
		color: var(--ink-2);
		max-width: 52ch;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 20px;
	}

	.files {
		list-style: none;
		margin: 22px 0 0;
		padding: 0;
		border-top: 1px solid var(--rule);
	}

	.files li {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 4px 12px;
		padding: 8px 0;
		border-bottom: 1px solid var(--rule);
		font-size: 0.85rem;
	}

	.files code {
		overflow-wrap: anywhere;
	}

	.files span {
		color: var(--ink-2);
	}

	.fine {
		margin-top: 14px;
		font-size: 0.85rem;
		color: var(--ink-2);
	}

	.url {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 20px;
		padding: 12px 14px;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface-2);
		font-family: var(--font-mono);
		font-size: 0.9rem;
		overflow-wrap: anywhere;
	}

	.block {
		display: grid;
		grid-template-columns: 300px minmax(0, 1fr);
		gap: 20px 40px;
		margin-top: 72px;
		padding-top: 22px;
		border-top: 1px solid var(--ink);
	}

	.lead h2 {
		font-size: 1.7rem;
	}

	.lead p {
		margin-top: 10px;
		color: var(--ink-2);
		font-size: 0.98rem;
	}

	#serveur,
	#calculateur {
		grid-template-columns: minmax(0, 1fr);
	}

	#serveur .lead,
	#calculateur .lead {
		max-width: 78ch;
	}

	.steps {
		grid-column: 2;
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0;
		margin: 0;
		padding: 0;
		list-style: none;
		counter-reset: step;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface);
	}

	.steps li {
		counter-increment: step;
		padding: 18px 20px;
		border-bottom: 1px solid var(--rule);
	}

	.steps li:nth-child(odd) {
		border-right: 1px solid var(--rule);
	}

	.steps li:nth-last-child(-n + 2) {
		border-bottom: 0;
	}

	.steps li::before {
		content: counter(step, decimal-leading-zero);
		font-family: var(--font-mono);
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--accent);
	}

	.steps h3 {
		margin-top: 4px;
		font-size: 1.1rem;
		letter-spacing: -0.02em;
	}

	.steps p {
		margin-top: 6px;
		font-size: 0.92rem;
		color: var(--ink-2);
	}

	.extra {
		grid-column: 2;
		display: grid;
		gap: 12px;
		min-width: 0;
		font-size: 0.95rem;
	}

	.extra :global(figure.code) {
		margin: 0;
	}

	.block > .table-wrap,
	.after {
		grid-column: 2;
	}

	.deploy {
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg);
		background: var(--surface);
		overflow: hidden;
		min-width: 0;
	}

	.tabs {
		position: relative;
		display: flex;
		border-bottom: 1px solid var(--rule);
		background: var(--surface-2);
		overflow-x: auto;
	}

	.tabs button {
		flex: none;
		min-height: 48px;
		padding: 0 22px;
		border: 0;
		background: transparent;
		color: var(--ink-2);
		font-family: var(--font-display);
		font-weight: 620;
		font-size: 1rem;
		letter-spacing: -0.015em;
		cursor: pointer;
		transition: color 0.2s ease;
	}

	.tabs button[aria-selected='true'] {
		color: var(--ink);
	}

	.bar {
		position: absolute;
		left: 0;
		bottom: 0;
		height: 2px;
		width: 0;
		background: var(--accent-fill);
		transition:
			transform 0.45s var(--ease),
			width 0.45s var(--ease);
		pointer-events: none;
	}

	.panel {
		display: grid;
		gap: 12px;
		justify-items: start;
		padding: 22px 24px 26px;
		animation: panel-in 0.4s var(--ease);
	}

	.panel > p {
		max-width: 76ch;
	}

	.panel :global(figure.code) {
		width: 100%;
		margin: 0;
	}

	.status {
		padding: 3px 10px;
		border: 1px solid var(--warn);
		border-radius: 999px;
		color: var(--warn);
		font-size: 0.8rem;
	}

	@keyframes panel-in {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}

	@media (max-width: 980px) {
		.split {
			grid-template-columns: 1fr;
		}

		.block {
			grid-template-columns: minmax(0, 1fr);
			margin-top: 52px;
		}

		.steps,
		.extra,
		.block > .table-wrap,
		.after {
			grid-column: 1;
		}
	}

	@media (max-width: 640px) {
		.page {
			padding-top: 32px;
		}

		.steps {
			grid-template-columns: 1fr;
		}

		.steps li:nth-child(odd) {
			border-right: 0;
		}

		.steps li:nth-last-child(-n + 2) {
			border-bottom: 1px solid var(--rule);
		}

		.steps li:last-child {
			border-bottom: 0;
		}

		.card,
		.panel {
			padding: 18px;
		}

		.tabs button {
			padding: 0 16px;
		}

		.actions .btn {
			width: 100%;
		}
	}
</style>
