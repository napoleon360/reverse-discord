<script lang="ts">
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import BookOpen from '@lucide/svelte/icons/book-open';
	import Download from '@lucide/svelte/icons/download';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import { enhance, glow, reveal, scrollable } from '#lib/actions.ts';
	import Architecture from '#lib/components/Architecture.svelte';
	import Demonstrator from '#lib/components/Demonstrator.svelte';
	import { link } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';
	import { siteConfig } from '#lib/siteConfig.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const FACTS = [
		{ value: '2,3', unit: 'ms', label: 'pour livrer un message', condition: '95e centile, 100 connexions actives' },
		{ value: '0,6', unit: 'ms', label: 'de traversée du relais vocal', condition: '95e centile, 6 participants, 0 % de perte' },
		{ value: '131', unit: 'Mio', label: 'de mémoire au plus', condition: 'serveur et relais vocal réunis, sous charge' },
		{ value: '48', unit: 'ms', label: 'pour une recherche', condition: '95e centile, 100 000 messages en base' }
	];

	const MESSAGING = [
		{ term: 'Types de salons', value: 'textuel, vocal, forum, annonces, Conférence' },
		{ term: 'Mise en forme', value: 'Markdown, blocs de code colorés, contenu masqué' },
		{ term: 'Message éphémère', value: '5 minutes, 1 heure ou 24 heures' },
		{ term: 'Mode lent', value: 'de 5 secondes à 6 heures' },
		{ term: 'Pièces jointes', value: '10 par message, 10 Mio par défaut, jusqu’à 500 Mio' },
		{ term: 'Recherche', value: 'cinq filtres : de:, dans:, contient:, avant:, après:' }
	];

	const PATHS = [
		{ name: 'Relais média de l’instance', when: 'Par défaut, en UDP sur le port 50000', guard: 'DTLS-SRTP jusqu’au serveur' },
		{ name: 'Pair-à-pair', when: 'Quand le relais média est injoignable', guard: 'DTLS-SRTP entre les navigateurs' },
		{ name: 'Relais WebSocket', when: 'Quand aucun chemin UDP ne passe', guard: 'HTTPS seulement' }
	];

	const GAMES = [
		{ name: 'Échecs', detail: '2 joueurs, ou 1 contre un bot de 400 à 2400 Elo' },
		{ name: 'Puissance 4', detail: '2 joueurs, ou 1 contre l’ordinateur, quatre niveaux' },
		{ name: 'Poker Texas Hold’em', detail: '2 à 8 places, bots au choix de l’hôte' },
		{ name: 'Mots Codés', detail: '4 à 12 joueurs, en équipes Rouge et Bleue' },
		{ name: 'Téléphone Arabe Dessiné', detail: '3 à 12 joueurs' },
		{ name: 'Petit Bac', detail: '3 à 8 manches de 7 catégories' },
		{ name: 'Sketch & Guess', detail: '1 à 12 joueurs, 572 mots' },
		{ name: 'Quiz', detail: '150 questions en français, 6 catégories' }
	];

	const COMPARE = [
		{ topic: 'Où vivent les messages', own: 'Dans une base SQLite, sur votre machine', hosted: 'Sur les serveurs de l’éditeur' },
		{ topic: 'Qui administre', own: 'Vous, par rcord-cli et le Panneau Admin', hosted: 'L’éditeur' },
		{ topic: 'Créer un compte', own: 'Un nom d’utilisateur et un mot de passe ; e-mail facultatif', hosted: 'Une adresse e-mail ou un téléphone, le plus souvent' },
		{ topic: 'Fonctions payantes', own: 'Aucune : ni abonnement ni achat', hosted: 'Souvent un abonnement pour la qualité vidéo ou les gros fichiers' },
		{ topic: 'Télémétrie', own: 'Aucune : rien n’est envoyé à un tiers par défaut', hosted: 'Selon la politique de l’éditeur' },
		{ topic: 'Disponibilité', own: 'Celle de votre machine, de votre ligne et de vos sauvegardes', hosted: 'Assurée par l’éditeur' },
		{ topic: 'Taille visée', own: 'Une communauté : la cible est de 200 connexions sur un Raspberry Pi 4', hosted: 'Des millions de comptes' },
		{ topic: 'Applications', own: 'Navigateur et Windows ; pas d’application mobile native', hosted: 'Toutes les plateformes' },
		{ topic: 'Entretien', own: 'Mises à jour, certificat, pare-feu et sauvegardes à votre charge', hosted: 'Aucun' }
	];

	const MATURITY = [
		{ area: 'Serveur, base et protocole', tone: 'ok', state: 'Testé en continu', text: 'Plus de 1 000 tests unitaires et des suites d’intégration rejouées à chaque poussée.' },
		{ area: 'Interface web', tone: 'ok', state: 'Testée en continu', text: '513 tests et un scénario Chrome par jalon. Seul Chrome a été essayé.' },
		{ area: 'Application Windows', tone: 'ok', state: 'Construite sous Windows 11', text: 'L’installateur n’est pas signé : SmartScreen peut l’annoncer.' },
		{ area: 'Raspberry Pi, Docker, systemd', tone: 'warn', state: 'Jamais exécuté', text: 'Les scripts de déploiement sont écrits, mais n’ont tourné sur aucun matériel cible.' },
		{ area: 'Jeux, musique de Nex, passkeys, e-mail', tone: 'warn', state: 'Pas essayé par un humain', text: 'Couverts par des tests automatiques, pas encore par un usage réel.' },
		{ area: 'Sécurité', tone: 'warn', state: 'Audit interne seulement', text: '46 constats corrigés sur 66. Aucun audit externe indépendant.' }
	];
</script>

<svelte:head>
	<title>rcord · {siteConfig.tagline}</title>
	<meta name="description" content={siteConfig.description} />
</svelte:head>

<div class="home" use:enhance={{ domain: site.domain, key: 'home' }}>
	<section class="hero wrap" aria-labelledby="hero-title">
		<div class="pitch">
			<h1 id="hero-title">
				<span class="line"><span>Messages, voix,</span></span>
				<span class="line"><span>partage d’écran.</span></span>
				<span class="line"><span>Sur votre machine.</span></span>
			</h1>
			<p class="lede">
				rcord est une plateforme de discussion que vous hébergez vous-même : salons, fils, appels, partage d’écran, mini-jeux et un bot officiel. Trois programmes Rust et une base SQLite, pensés pour un Raspberry Pi 4. Ni abonnement, ni
				télémétrie.
			</p>
			<div class="cta">
				<a class="btn btn-primary" href={link('/download')} data-testid="cta-download"><Download size={18} strokeWidth={1.75} aria-hidden="true" />Télécharger rcord</a>
				<a class="btn" href={link('/guides')} data-testid="cta-guides"><BookOpen size={18} strokeWidth={1.75} aria-hidden="true" />Guides serveur</a>
			</div>
			<a class="repo" href={siteConfig.repoUrl} target="_blank" rel="noopener noreferrer"><GitBranch size={16} strokeWidth={1.75} aria-hidden="true" />Code source sur GitHub, licence MIT</a>
		</div>
		<div class="stage">
			<Demonstrator />
		</div>
	</section>

	<section class="facts" aria-labelledby="facts-title">
		<div class="wrap">
			<h2 id="facts-title">Relevé de mesures</h2>
			<dl>
				{#each FACTS as fact (fact.label)}
					<div>
						<dt>{fact.label}</dt>
						<dd><span class="value">{fact.value}</span><span class="unit">{fact.unit}</span></dd>
						<dd class="condition">{fact.condition}</dd>
					</div>
				{/each}
			</dl>
			<p class="source">
				Mesures faites sous Windows, en boucle locale, avec les exécutables réels (<code>docs/benchmarks.md</code>). Rien n’a encore été mesuré sur un Raspberry Pi.
			</p>
		</div>
	</section>

	<section class="domain d-split wrap" id="messagerie" aria-labelledby="d1-title">
		<div class="text" use:reveal>
			<p class="marker"><b>01</b> — MESSAGERIE</p>
			<h2 id="d1-title">Des salons qui tiennent la conversation</h2>
			<p>
				Serveurs, catégories, rôles et permissions par salon. Fils et forums pour ranger les discussions, messages silencieux ou éphémères, rappels, sondages, et une recherche qui ne montre que les salons que vous voyez.
			</p>
			<a class="more" href={link('/fonctionnalites/messagerie')}>Messagerie et salons<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
		</div>
		<dl class="specs" use:reveal>
			{#each MESSAGING as row (row.term)}
				<div><dt>{row.term}</dt><dd>{row.value}</dd></div>
			{/each}
		</dl>
	</section>

	<section class="domain d-voice wrap" id="vocal" aria-labelledby="d2-title">
		<div class="routes" use:reveal>
			<ol>
				{#each PATHS as path (path.name)}
					<li>
						<span class="route-name">{path.name}</span>
						<span class="route-when">{path.when}</span>
						<span class="route-guard">{path.guard}</span>
					</li>
				{/each}
			</ol>
			<p class="fine">rcord essaie ces trois chemins dans cet ordre. La voix et la vidéo ne sont pas chiffrées de bout en bout : le relais de votre instance les déchiffre pour les redistribuer.</p>
		</div>
		<div class="text" use:reveal>
			<p class="marker"><b>02</b> — VOCAL ET PARTAGE D’ÉCRAN</p>
			<h2 id="d2-title">Un appel qui passe, quel que soit le réseau</h2>
			<p>
				Partage d’écran en 720p, 1080p ou 1440p, à 30 ou 60 images par seconde, avec le son. Volume de 0 à 200 % par personne, appuyer-pour-parler, filtre de bruit calculé sur l’appareil, soundboard, Watch Together et tableau blanc.
			</p>
			<a class="more" href={link('/fonctionnalites/vocal-video')}>Vocal, vidéo et partage d’écran<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
		</div>
	</section>

	<section class="domain d-security" id="securite" aria-labelledby="d3-title">
		<div class="wrap">
			<div class="head" use:reveal>
				<p class="marker"><b>03</b> — SÉCURITÉ ET VIE PRIVÉE</p>
				<h2 id="d3-title">Audité de l’intérieur, limites écrites noir sur blanc</h2>
			</div>
			<div class="audit" use:reveal>
				<p class="audit-title">Audit en boîte blanche de tout le dépôt : 66 constats, aucun critique</p>
				<div class="bar" role="img" aria-label="46 constats corrigés, 20 constats faibles ou informationnels encore ouverts">
					<span class="fixed">46 corrigés et verrouillés par des tests</span>
					<span class="open">20 ouverts</span>
				</div>
				<p class="fine">Les 2 constats de sévérité haute et les 16 de sévérité moyenne sont corrigés. Les 20 ouverts sont faibles ou informationnels. Aucun audit externe n’a encore eu lieu.</p>
			</div>
			<div class="pillars">
				<div use:reveal>
					<h3>Comptes</h3>
					<p>Argon2id, verrouillage progressif, double authentification TOTP, passkeys, connexion par QR Code, jetons de session rotatifs avec détection de vol.</p>
				</div>
				<div use:reveal>
					<h3>Administration</h3>
					<p>Aucune promotion par l’interface : l’administrateur se nomme sur la machine. Double authentification obligatoire et mode sudo de 10 minutes.</p>
				</div>
				<div use:reveal>
					<h3>Conversations secrètes</h3>
					<p>Messages privés à deux chiffrés sur l’appareil, en ECDH P-256 et AES-256-GCM. Sans confidentialité persistante : c’est dit, et expliqué.</p>
				</div>
			</div>
			<a class="more" href={link('/securite')}>Sécurité et chiffrement, en détail<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
		</div>
	</section>

	<section class="domain d-games wrap" id="jeux" aria-labelledby="d4-title">
		<div class="text" use:reveal>
			<p class="marker"><b>04</b> — MINI-JEUX ET ACTIVITÉS</p>
			<h2 id="d4-title">Huit jeux, arbitrés par le serveur</h2>
			<p>Les parties se lancent depuis un salon vocal ou la barre de saisie. Le serveur tient les règles, les minuteurs et les cartes cachées : un client ne reçoit jamais la main d’un autre joueur.</p>
			<a class="more" href={link('/fonctionnalites/mini-jeux')}>Mini-jeux et activités<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
		</div>
		<ul class="games" use:reveal>
			{#each GAMES as game (game.name)}
				<li><span class="game-name">{game.name}</span><span class="game-detail">{game.detail}</span></li>
			{/each}
		</ul>
	</section>

	<section class="domain d-bot wrap" id="nex" aria-labelledby="d5-title">
		<div class="text" use:reveal>
			<p class="marker"><b>05</b> — BOT NEX ET SDK</p>
			<h2 id="d5-title">Un bot officiel, et de quoi écrire le vôtre</h2>
			<p>
				Nex arrive avec l’instance : {data.nex.commands} commandes slash en {data.nex.roots.length} groupes, pour la modération, la musique, les niveaux, l’économie et les tickets.
			</p>
			<p class="roots" aria-label="Groupes de commandes de Nex">
				{#each data.nex.roots as root (root)}<code>/{root}</code>{/each}
			</p>
			<a class="more" href={link('/guides/nex-commandes')}>Toutes les commandes de Nex<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
		</div>
		<div class="sdk" use:reveal>
			{@html data.bot}
			<p class="fine">
				Deux SDK officiels, à parité : <code>rcord-bot</code> pour TypeScript (Node 22 ou plus) et <code>rcord_bot</code> pour Python (3.11 ou plus), sans aucune dépendance d’exécution.
				<a href={link('/guides/sdk-bots')}>Écrire un bot</a>
			</p>
		</div>
	</section>

	<section class="domain d-theme wrap" id="personnalisation" aria-labelledby="d6-title">
		<div class="theme" use:reveal>
			{@html data.theme}
			<dl class="counts">
				<div><dt>Thèmes fournis</dt><dd>6</dd></div>
				<div><dt>Sons d’interface</dt><dd>90</dd></div>
				<div><dt>JavaScript exécuté par un thème</dt><dd>0</dd></div>
			</dl>
		</div>
		<div class="text" use:reveal>
			<p class="marker"><b>06</b> — PERSONNALISATION</p>
			<h2 id="d6-title">Votre CSS, sur votre appareil</h2>
			<p>
				Importez une feuille de style, éditez-la en direct : elle redéfinit les jetons <code>--rcord-*</code> de l’interface. Un assainisseur refuse tout ce qui chargerait une ressource tierce ou lirait un secret, et le signale ligne par ligne.
			</p>
			<a class="more" href={link('/fonctionnalites/personnalisation')}>Personnalisation, thèmes et sons<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
		</div>
	</section>

	<section class="plan" id="architecture" aria-labelledby="plan-title">
		<div class="wrap">
			<div class="plan-head">
				<h2 id="plan-title">Ce qui tourne sur votre machine</h2>
				<p>Cliquez sur un composant : son rôle, ses ports exacts, ses variables et le guide qui l’installe. Les composants en pointillés sont facultatifs.</p>
			</div>
			<Architecture />
		</div>
	</section>

	<section class="compare wrap" id="comparatif" aria-labelledby="compare-title">
		<div class="compare-head" use:reveal>
			<h2 id="compare-title">Héberger soi-même, ce que cela change</h2>
			<p>Ce que vous gagnez, et ce que vous prenez à votre charge.</p>
		</div>
		<div class="table-wrap" use:scrollable role="region" aria-label="Comparaison entre rcord et une plateforme centralisée">
			<table>
				<thead>
					<tr><th scope="col"></th><th scope="col">rcord, chez vous</th><th scope="col">Plateforme centralisée</th></tr>
				</thead>
				<tbody>
					{#each COMPARE as row (row.topic)}
						<tr><th scope="row">{row.topic}</th><td>{row.own}</td><td>{row.hosted}</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</section>

	<section class="maturity wrap" id="maturite" aria-labelledby="maturity-title">
		<div class="maturity-head" use:reveal>
			<h2 id="maturity-title">Où en est le projet</h2>
			<p>Tiré de la fiche d’état du dépôt, sans arrondir. Ce qui n’a été vérifié que par un test automatique n’est pas compté comme essayé.</p>
		</div>
		<ul>
			{#each MATURITY as row (row.area)}
				<li use:reveal>
					<span class="area">{row.area}</span>
					<span class="state" data-tone={row.tone}>{row.state}</span>
					<span class="why">{row.text}</span>
				</li>
			{/each}
		</ul>
	</section>

	<section class="closing wrap" aria-labelledby="closing-title">
		<div class="closing-card" use:glow>
			<h2 id="closing-title">Commencez par l’installation</h2>
			<p>Cinq étapes, dans l’ordre : installer, passer en HTTPS, créer l’administrateur, ouvrir le vocal, sauvegarder.</p>
			<div class="cta">
				<a class="btn btn-primary" href={link('/guides')}><BookOpen size={18} strokeWidth={1.75} aria-hidden="true" />Suivre les guides</a>
				<a class="btn" href={link('/download')}><Download size={18} strokeWidth={1.75} aria-hidden="true" />Télécharger</a>
			</div>
		</div>
	</section>
</div>

<style>
	.hero {
		display: grid;
		grid-template-columns: minmax(0, 0.92fr) minmax(0, 1.08fr);
		gap: 48px;
		align-items: start;
		padding-top: 64px;
		padding-bottom: 72px;
	}

	.pitch {
		padding-top: 58px;
	}

	h1 {
		font-size: clamp(2.4rem, 1rem + 3vw, 3.45rem);
		line-height: 1.02;
	}

	.line {
		display: block;
		padding-bottom: 0.08em;
	}

	.line > span {
		display: inline-block;
		animation: line-in 0.9s var(--ease) both;
	}

	.line:nth-child(2) > span {
		animation-delay: 0.07s;
	}

	.line:nth-child(3) > span {
		animation-delay: 0.14s;
	}

	.lede {
		margin-top: 24px;
		max-width: 46ch;
		font-size: 1.12rem;
		line-height: 1.55;
		color: var(--ink-2);
		animation: rise 0.8s var(--ease) 0.22s both;
	}

	.cta {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 28px;
	}

	.hero .cta {
		animation: rise 0.8s var(--ease) 0.29s both;
	}

	.repo {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		margin-top: 20px;
		min-height: 32px;
		font-size: 0.9rem;
		color: var(--ink-2);
		animation: rise 0.8s var(--ease) 0.36s both;
	}

	.repo:hover {
		color: var(--ink);
	}

	.stage {
		min-width: 0;
		animation: rise 1s var(--ease) 0.2s both;
	}

	.facts {
		border-top: 1px solid var(--ink);
		border-bottom: 1px solid var(--rule-strong);
		background: var(--surface);
	}

	.facts .wrap {
		padding-top: 22px;
		padding-bottom: 22px;
	}

	.facts h2 {
		font-family: var(--font-mono);
		font-size: 0.78rem;
		font-weight: 500;
		letter-spacing: 0;
		color: var(--ink-2);
	}

	.facts dl {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		margin: 14px 0 0;
	}

	.facts dl div {
		display: flex;
		flex-direction: column;
		padding: 4px 22px 6px;
		border-left: 1px solid var(--rule);
	}

	.facts dl div:first-child {
		padding-left: 0;
		border-left: 0;
	}

	.facts dt {
		order: 2;
		margin-top: 6px;
		font-weight: 560;
	}

	.facts dd {
		margin: 0;
	}

	.value {
		font-family: var(--font-display);
		font-weight: 700;
		font-size: clamp(2.2rem, 1.4rem + 2.2vw, 3.4rem);
		letter-spacing: -0.045em;
		line-height: 1;
		font-variant-numeric: tabular-nums;
	}

	.unit {
		margin-left: 6px;
		font-family: var(--font-mono);
		font-size: 0.9rem;
		color: var(--ink-2);
	}

	.condition {
		order: 3;
		font-size: 0.85rem;
		color: var(--ink-2);
	}

	.source {
		margin-top: 18px;
		padding-top: 12px;
		border-top: 1px solid var(--rule);
		font-size: 0.85rem;
		color: var(--ink-2);
	}

	.domain {
		padding-top: 96px;
	}

	.domain h2 {
		margin-top: 12px;
		font-size: clamp(1.8rem, 1.2rem + 1.9vw, 2.7rem);
		max-width: 18ch;
	}

	.text p:not(.marker) {
		margin-top: 16px;
		max-width: 54ch;
		color: var(--ink-2);
		font-size: 1.04rem;
	}

	.more {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-top: 18px;
		min-height: 32px;
		font-weight: 560;
	}

	.more :global(svg) {
		transition: transform 0.35s var(--ease);
	}

	.more:hover :global(svg) {
		transform: translateX(4px);
	}

	.fine {
		margin-top: 12px;
		font-size: 0.875rem;
		color: var(--ink-2);
		max-width: 70ch;
	}

	.d-split {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 6fr);
		gap: 56px;
		align-items: start;
	}

	.specs {
		margin: 6px 0 0;
		border-top: 1px solid var(--ink);
	}

	.specs div {
		display: grid;
		grid-template-columns: 170px minmax(0, 1fr);
		gap: 16px;
		padding: 12px 0;
		border-bottom: 1px solid var(--rule);
	}

	.specs dt {
		font-family: var(--font-mono);
		font-size: 0.8rem;
		color: var(--ink-2);
		padding-top: 2px;
	}

	.specs dd {
		margin: 0;
	}

	.d-voice {
		display: grid;
		grid-template-columns: minmax(0, 7fr) minmax(0, 5fr);
		gap: 56px;
		align-items: center;
	}

	.routes ol {
		margin: 0;
		padding: 0;
		list-style: none;
		counter-reset: route;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg);
		background: var(--surface);
	}

	.routes li {
		counter-increment: route;
		display: grid;
		grid-template-columns: 44px minmax(0, 1.1fr) minmax(0, 1.2fr);
		gap: 2px 14px;
		align-items: baseline;
		padding: 16px 18px;
	}

	.routes li + li {
		border-top: 1px solid var(--rule);
	}

	.routes li::before {
		content: counter(route);
		grid-row: 1 / span 2;
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 2rem;
		line-height: 1;
		letter-spacing: -0.04em;
		color: var(--accent);
	}

	.route-name {
		font-family: var(--font-display);
		font-weight: 640;
		font-size: 1.1rem;
		letter-spacing: -0.02em;
	}

	.route-when {
		color: var(--ink-2);
		font-size: 0.92rem;
	}

	.route-guard {
		grid-column: 2 / -1;
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ok);
	}

	.d-security {
		margin-top: 96px;
		padding: 72px 0 76px;
		border-top: 1px solid var(--rule-strong);
		border-bottom: 1px solid var(--rule-strong);
		background: var(--surface);
	}

	.d-security h2 {
		max-width: 22ch;
	}

	.audit {
		margin-top: 32px;
	}

	.audit-title {
		font-weight: 560;
	}

	.bar {
		display: flex;
		margin-top: 10px;
		border: 1px solid var(--ink);
		border-radius: var(--radius);
		overflow: hidden;
		font-family: var(--font-mono);
		font-size: 0.8rem;
	}

	.bar span {
		padding: 12px 14px;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.fixed {
		flex: 46 1 0;
		background: var(--ok-soft);
		color: var(--ink);
		border-right: 1px solid var(--ink);
	}

	.open {
		flex: 20 1 0;
		background: var(--warn-soft);
		color: var(--ink);
	}

	.pillars {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0;
		margin-top: 36px;
		border-top: 1px solid var(--rule-strong);
	}

	.pillars > div {
		padding: 20px 28px 4px 0;
	}

	.pillars > div + div {
		padding-left: 28px;
		border-left: 1px solid var(--rule);
	}

	.pillars h3 {
		font-size: 1.2rem;
	}

	.pillars p {
		margin-top: 8px;
		color: var(--ink-2);
		font-size: 0.95rem;
	}

	.d-security .more {
		margin-top: 28px;
	}

	.d-games .text {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0 56px;
		align-items: end;
	}

	.d-games .marker,
	.d-games h2 {
		grid-column: 1;
	}

	.d-games .text p:not(.marker) {
		grid-column: 2;
		grid-row: 1 / span 2;
		margin-top: 0;
	}

	.d-games .more {
		grid-column: 2;
	}

	.games {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0 56px;
		margin: 36px 0 0;
		padding: 0;
		list-style: none;
		counter-reset: game;
		border-top: 1px solid var(--ink);
	}

	.games li {
		counter-increment: game;
		display: grid;
		grid-template-columns: 34px minmax(0, 1fr);
		gap: 0 8px;
		padding: 13px 0;
		border-bottom: 1px solid var(--rule);
	}

	.games li::before {
		content: counter(game);
		grid-row: 1 / span 2;
		font-family: var(--font-mono);
		font-size: 0.8rem;
		color: var(--ink-3);
		padding-top: 4px;
	}

	.game-name {
		font-family: var(--font-display);
		font-weight: 640;
		font-size: 1.15rem;
		letter-spacing: -0.02em;
	}

	.game-detail {
		grid-column: 2;
		color: var(--ink-2);
		font-size: 0.92rem;
	}

	.d-bot {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 7fr);
		gap: 48px;
		align-items: start;
	}

	.roots {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}

	.roots code {
		padding: 2px 7px;
		border: 1px solid var(--rule-strong);
		border-radius: 4px;
		background: var(--surface);
		font-size: 0.78rem;
		color: var(--ink);
	}

	.sdk :global(figure.code),
	.theme :global(figure.code) {
		margin: 0;
	}

	.d-theme {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 6fr);
		gap: 64px;
		align-items: center;
		padding-bottom: 96px;
	}

	.counts {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		margin: 14px 0 0;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface);
	}

	.counts div {
		display: flex;
		flex-direction: column-reverse;
		padding: 12px 14px;
	}

	.counts div + div {
		border-left: 1px solid var(--rule);
	}

	.counts dt {
		font-size: 0.8rem;
		color: var(--ink-2);
		line-height: 1.3;
	}

	.counts dd {
		margin: 0;
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 1.9rem;
		letter-spacing: -0.04em;
		line-height: 1.1;
	}

	.plan {
		padding: 72px 0 80px;
		border-top: 1px solid var(--ink);
		border-bottom: 1px solid var(--ink);
		background: var(--surface-2);
	}

	.plan .wrap {
		max-width: 1360px;
	}

	.plan-head {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 40px;
		align-items: end;
		margin-bottom: 28px;
	}

	.plan-head h2,
	.compare-head h2,
	.maturity-head h2 {
		font-size: clamp(1.8rem, 1.2rem + 1.9vw, 2.7rem);
	}

	.plan-head p,
	.compare-head p,
	.maturity-head p {
		color: var(--ink-2);
		max-width: 56ch;
	}

	.compare {
		padding-top: 96px;
	}

	.compare-head {
		margin-bottom: 24px;
	}

	.compare-head p,
	.maturity-head p {
		margin-top: 10px;
	}

	.compare table {
		width: 100%;
		min-width: 720px;
		border-collapse: collapse;
		font-size: 0.95rem;
	}

	.compare .table-wrap {
		overflow-x: auto;
		border-top: 1px solid var(--ink);
	}

	.compare th,
	.compare td {
		padding: 12px 18px 12px 0;
		border-bottom: 1px solid var(--rule);
		text-align: left;
		vertical-align: top;
	}

	.compare thead th {
		font-family: var(--font-display);
		font-weight: 660;
		font-size: 1.05rem;
		letter-spacing: -0.02em;
	}

	.compare tbody th {
		width: 24%;
		font-family: var(--font-mono);
		font-size: 0.8rem;
		font-weight: 500;
		color: var(--ink-2);
		padding-top: 15px;
	}

	.compare td:nth-child(2) {
		width: 40%;
		font-weight: 520;
	}

	.compare td:nth-child(3) {
		color: var(--ink-2);
	}

	.maturity {
		display: grid;
		grid-template-columns: minmax(0, 4fr) minmax(0, 8fr);
		gap: 56px;
		padding-top: 96px;
		align-items: start;
	}

	.maturity-head {
		position: sticky;
		top: calc(var(--nav-h) + 24px);
	}

	.maturity ul {
		margin: 0;
		padding: 0;
		list-style: none;
		border-top: 1px solid var(--ink);
	}

	.maturity li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 4px 16px;
		padding: 16px 0;
		border-bottom: 1px solid var(--rule);
	}

	.area {
		font-family: var(--font-display);
		font-weight: 640;
		font-size: 1.15rem;
		letter-spacing: -0.02em;
	}

	.state {
		align-self: center;
		padding: 2px 10px;
		border: 1px solid var(--ok);
		border-radius: 999px;
		color: var(--ok);
		font-size: 0.8rem;
		white-space: nowrap;
	}

	.state[data-tone='warn'] {
		border-color: var(--warn);
		color: var(--warn);
	}

	.why {
		grid-column: 1 / -1;
		color: var(--ink-2);
		font-size: 0.95rem;
	}

	.closing {
		padding-top: 96px;
		padding-bottom: 40px;
	}

	.closing-card {
		padding: 44px 40px;
		border: 1px solid var(--ink);
		border-radius: var(--radius-lg);
		background: var(--surface);
	}

	.closing-card h2 {
		font-size: clamp(1.8rem, 1.2rem + 2.2vw, 3rem);
		max-width: 20ch;
	}

	.closing-card p {
		margin-top: 12px;
		color: var(--ink-2);
		font-size: 1.05rem;
	}

	@keyframes line-in {
		from {
			clip-path: inset(0 0 100% 0);
			transform: translateY(0.5em);
		}
		to {
			clip-path: inset(-0.1em -0.1em -0.2em -0.1em);
			transform: none;
		}
	}

	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(14px);
		}
	}

	@media (max-width: 1080px) {
		.hero {
			grid-template-columns: minmax(0, 1fr);
			gap: 36px;
			padding-top: 40px;
			padding-bottom: 56px;
		}

		.pitch {
			padding-top: 0;
		}

		.d-split,
		.d-voice,
		.d-bot,
		.d-theme,
		.maturity {
			grid-template-columns: minmax(0, 1fr);
			gap: 28px;
		}

		.d-voice .text,
		.d-theme .text {
			order: -1;
		}

		.maturity-head {
			position: static;
		}

		.plan-head {
			grid-template-columns: minmax(0, 1fr);
			gap: 12px;
		}
	}

	@media (max-width: 760px) {
		.domain {
			padding-top: 64px;
		}

		.d-security {
			margin-top: 64px;
			padding: 48px 0 52px;
		}

		.facts dl {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 18px 0;
		}

		.facts dl div {
			padding: 0 14px;
		}

		.facts dl div:nth-child(odd) {
			padding-left: 0;
			border-left: 0;
		}

		.specs div {
			grid-template-columns: minmax(0, 1fr);
			gap: 2px;
		}

		.routes li {
			grid-template-columns: 34px minmax(0, 1fr);
		}

		.route-when,
		.route-guard {
			grid-column: 2;
		}

		.bar {
			flex-direction: column;
		}

		.fixed {
			border-right: 0;
			border-bottom: 1px solid var(--ink);
		}

		.bar span {
			white-space: normal;
		}

		.pillars {
			grid-template-columns: minmax(0, 1fr);
		}

		.pillars > div,
		.pillars > div + div {
			padding: 16px 0 4px;
			border-left: 0;
		}

		.pillars > div + div {
			border-top: 1px solid var(--rule);
			margin-top: 12px;
		}

		.d-games .text {
			grid-template-columns: minmax(0, 1fr);
		}

		.d-games .text p:not(.marker),
		.d-games .more {
			grid-column: 1;
			grid-row: auto;
			margin-top: 16px;
		}

		.games {
			grid-template-columns: minmax(0, 1fr);
		}

		.counts {
			grid-template-columns: minmax(0, 1fr);
		}

		.counts div + div {
			border-left: 0;
			border-top: 1px solid var(--rule);
		}

		.plan {
			padding: 48px 0 56px;
		}

		.compare,
		.maturity,
		.closing {
			padding-top: 64px;
		}

		.maturity li {
			grid-template-columns: minmax(0, 1fr);
		}

		.state {
			justify-self: start;
		}

		.closing-card {
			padding: 28px 20px;
		}

		.hero .cta .btn,
		.closing .cta .btn {
			width: 100%;
		}
	}
</style>
