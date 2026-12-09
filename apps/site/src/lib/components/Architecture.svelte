<script lang="ts">
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import { scrollable } from '#lib/actions.ts';
	import { link } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';

	type NodeId = 'client' | 'caddy' | 'server' | 'voice' | 'nex' | 'smtp' | 'oauth' | 'stockfish';

	type Node = {
		id: NodeId;
		name: string;
		sub: string;
		optional: boolean;
		role: string;
		ports: string[];
		vars: string[];
		guide: { href: string; label: string };
		flow: string[];
	};

	const NODES: Node[] = [
		{
			id: 'client',
			name: 'Client',
			sub: 'navigateur ou rcord.exe',
			optional: false,
			role: 'Un navigateur ou l’application Windows. Tout passe par une seule adresse HTTPS. La voix ouvre en plus un flux UDP direct vers le relais média.',
			ports: ['443/tcp vers Caddy : HTTPS et WebSocket', '50000/udp vers rcord-voice', '3478/udp ou 5349/tcp si un TURN est configuré'],
			vars: ['RCORD_PUBLIC_URL', 'RCORD_ALLOWED_ORIGINS'],
			guide: { href: '/download', label: 'Télécharger et installer' },
			flow: ['l1', 'l2', 'l3']
		},
		{
			id: 'caddy',
			name: 'Caddy',
			sub: '443 · TLS 1.3',
			optional: false,
			role: 'Termine TLS, obtient et renouvelle le certificat, puis transmet à rcord-server sur la boucle locale en prouvant son identité par un secret partagé.',
			ports: ['443/tcp et 443/udp (HTTP/3), ouverts sur Internet', '80/tcp facultatif : redirection vers HTTPS', 'vers 127.0.0.1:8080'],
			vars: ['RCORD_PROXY_SECRET', 'RCORD_TRUSTED_PROXIES', 'RCORD_TLS_MODE', 'RCORD_PUBLIC_HOST'],
			guide: { href: '/guides/caddy-https', label: 'Caddy et HTTPS' },
			flow: ['l1', 'l2']
		},
		{
			id: 'server',
			name: 'rcord-server',
			sub: '127.0.0.1:8080 · SQLite',
			optional: false,
			role: 'L’API, le temps réel par WebSocket, les fichiers et l’interface web, dans un seul binaire. Les données vivent dans une base SQLite et un dossier de pièces jointes.',
			ports: ['127.0.0.1:8080, jamais ouvert sur Internet', 'aucune autre écoute'],
			vars: ['RCORD_HTTP_BIND', 'DATABASE_URL', 'RCORD_DATA_DIR', 'RCORD_ENV'],
			guide: { href: '/guides/variables', label: 'Toutes les variables' },
			flow: ['l2', 'l4', 'l5', 'l6', 'l7', 'l8']
		},
		{
			id: 'voice',
			name: 'rcord-voice + TURN',
			sub: '50000/udp · 3478',
			optional: false,
			role: 'rcord-voice relaie la voix, la caméra et les partages d’écran, chiffrés en DTLS-SRTP. Un serveur TURN (coturn) est facultatif, pour les réseaux qui bloquent l’UDP direct.',
			ports: ['50000/udp, ouvert sur Internet', '127.0.0.1:50001 : canal de contrôle, boucle locale', '3478 et 5349 : coturn, seulement avec TURN'],
			vars: ['RCORD_VOICE_PUBLIC_ADDR', 'RCORD_VOICE_TOKEN_SECRET', 'RCORD_VOICE_CONTROL_ADDR', 'RCORD_TURN_URLS', 'RCORD_TURN_SECRET'],
			guide: { href: '/guides/vocal-turn-pare-feu', label: 'Vocal, TURN et pare-feu' },
			flow: ['l3', 'l4']
		},
		{
			id: 'nex',
			name: 'Bot Nex',
			sub: 'Python · 176 commandes',
			optional: true,
			role: 'Le bot officiel : modération, musique, niveaux, économie, tickets. Il se connecte à l’instance comme n’importe quel robot, et rcord-server le crée et le lance lui-même.',
			ports: ['aucun port en écoute', 'sortant vers l’adresse de NEX_INSTANCE_URL'],
			vars: ['NEX_TOKEN', 'NEX_INSTANCE_URL', 'RCORD_OFFICIAL_BOT_PROVISION', 'RCORD_OFFICIAL_BOT_AUTOSTART', 'RCORD_NEX_DIR'],
			guide: { href: '/guides/nex', label: 'Installer et piloter Nex' },
			flow: ['l5', 'l4']
		},
		{
			id: 'smtp',
			name: 'Relais SMTP',
			sub: '587 ou 465',
			optional: true,
			role: 'Sert à vérifier une adresse e-mail et à réinitialiser un mot de passe oublié. Sans relais, l’instance ne demande ni ne garde aucune adresse.',
			ports: ['587 en STARTTLS ou 465 en TLS direct, en sortie', 'le port 25 est refusé au démarrage'],
			vars: ['RCORD_SMTP_HOST', 'RCORD_SMTP_PORT', 'RCORD_SMTP_USER', 'RCORD_SMTP_PASS', 'RCORD_SMTP_FROM', 'RCORD_SMTP_TLS'],
			guide: { href: '/guides/smtp', label: 'E-mail et SMTP' },
			flow: ['l6']
		},
		{
			id: 'oauth',
			name: 'Fournisseurs OAuth',
			sub: 'GitHub, Spotify, Twitch, Steam, Riot',
			optional: true,
			role: 'Un membre peut afficher sur son profil un compte externe prouvé par le service lui-même. Les jetons reçus sont chiffrés en base.',
			ports: ['443/tcp en sortie vers chaque fournisseur', 'retour sur /api/v1/connections/<fournisseur>/callback'],
			vars: ['RCORD_OAUTH_ENC_KEY', 'RCORD_OAUTH_GITHUB_CLIENT_ID', 'RCORD_OAUTH_SPOTIFY_CLIENT_ID', 'RCORD_OAUTH_TWITCH_CLIENT_ID', 'RCORD_OAUTH_RIOT_CLIENT_ID'],
			guide: { href: '/guides/oauth', label: 'Connexions de comptes tiers' },
			flow: ['l7', 'l1', 'l2']
		},
		{
			id: 'stockfish',
			name: 'Stockfish',
			sub: 'programme séparé',
			optional: true,
			role: 'Moteur d’échecs libre que rcord lance comme un programme séparé pour les bots de 1350 à 2400 Elo. Sans lui, les bots à 400 et 800 Elo restent disponibles.',
			ports: ['aucun port : dialogue UCI avec rcord-server'],
			vars: ['RCORD_STOCKFISH_PATH'],
			guide: { href: '/guides/stockfish', label: 'Stockfish' },
			flow: ['l8']
		}
	];

	const LINKS: Array<{ id: string; d: string; label: string; x: number; y: number; anchor: 'start' | 'middle' | 'end' }> = [
		{ id: 'l1', d: 'M220 230 C268 230 262 115 310 115', label: 'HTTPS · 443', x: 258, y: 150, anchor: 'end' },
		{ id: 'l2', d: 'M480 115 L570 115', label: '8080', x: 525, y: 104, anchor: 'middle' },
		{ id: 'l3', d: 'M220 270 C268 270 262 405 310 405', label: 'DTLS-SRTP · 50000/udp', x: 258, y: 372, anchor: 'end' },
		{ id: 'l4', d: 'M620 210 C620 300 420 270 420 350', label: 'contrôle · 50001', x: 508, y: 268, anchor: 'middle' },
		{ id: 'l5', d: 'M710 370 L710 210', label: 'API de robots', x: 722, y: 296, anchor: 'start' },
		{ id: 'l6', d: 'M800 100 C850 100 850 80 900 80', label: 'SMTP', x: 850, y: 72, anchor: 'middle' },
		{ id: 'l7', d: 'M800 140 C850 140 850 210 900 210', label: 'HTTPS sortant', x: 852, y: 160, anchor: 'start' },
		{ id: 'l8', d: 'M800 180 C846 180 846 340 900 340', label: 'UCI', x: 858, y: 290, anchor: 'start' }
	];

	let selected = $state<NodeId>('server');
	let armed = $state(false);
	let traced = $state(false);

	let plan = $state<HTMLElement>();

	function pick(id: NodeId): void {
		selected = id;
		const target = plan?.querySelector<HTMLElement>(`.n-${id}`);
		if (!plan || !target || plan.scrollWidth <= plan.clientWidth) return;
		const left = target.offsetLeft - (plan.clientWidth - target.offsetWidth) / 2;
		const calm = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
		plan.scrollTo({ left, behavior: calm ? 'instant' : 'smooth' });
	}

	function trace(host: HTMLElement) {
		armed = true;
		const watcher = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					traced = true;
					watcher.disconnect();
				}
			},
			{ threshold: 0.2 }
		);
		watcher.observe(host);
		const guard = window.setTimeout(() => (traced = true), 4000);
		return {
			destroy() {
				window.clearTimeout(guard);
				watcher.disconnect();
			}
		};
	}

	const node = $derived(NODES.find((entry) => entry.id === selected) ?? NODES[2]);
	const active = $derived(new Set(node?.flow ?? []));
</script>

<div class="arch" class:armed class:traced use:trace data-testid="architecture" data-selected={selected}>
	<div class="chips" role="group" aria-label="Composants de l’instance">
		{#each NODES as entry (entry.id)}
			<button type="button" class="chip" aria-pressed={selected === entry.id} data-testid="arch-chip-{entry.id}" onclick={() => pick(entry.id)}>{entry.name}</button>
		{/each}
	</div>
	<div class="plan" bind:this={plan} use:scrollable role="region" aria-label="Schéma d’architecture d’une instance rcord">
		<div class="canvas">
			<svg viewBox="0 0 1120 500" aria-hidden="true" focusable="false">
				<rect class="zone" x="290" y="30" width="530" height="450" rx="10" />
				<text class="zone-label" x="304" y="52">votre machine</text>
				{#each LINKS as entry, index (entry.id)}
					<g class="link" class:on={active.has(entry.id)} data-link={entry.id}>
						<path class="base d{index}" d={entry.d} pathLength="1" />
						<path class="pulse" d={entry.d} pathLength="1" />
						<text x={entry.x} y={entry.y} text-anchor={entry.anchor}>{entry.label}</text>
					</g>
				{/each}
			</svg>
			{#each NODES as entry (entry.id)}
				<button
					type="button"
					class="node n-{entry.id}"
					class:optional={entry.optional}
					aria-pressed={selected === entry.id}
					data-testid="arch-{entry.id}"
					onclick={() => (selected = entry.id)}
				>
					<span class="name">{entry.name}</span>
					<span class="sub">{entry.sub}</span>
				</button>
			{/each}
		</div>
	</div>
	{#if node}
		{#key node.id}
			<div class="detail" aria-live="polite" data-testid="arch-detail">
				<div class="col role">
					<h3>{node.name}{#if node.optional}<span class="opt">facultatif</span>{/if}</h3>
					<p>{node.role}</p>
					<a class="guide" href={link(node.guide.href)}>{node.guide.label}<ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" /></a>
				</div>
				<div class="col">
					<h4>Ports et flux</h4>
					<ul>
						{#each node.ports as port (port)}<li>{port}</li>{/each}
						{#if node.id === 'oauth'}<li class="origin">{site.domain.origin}/api/v1/connections/github/callback</li>{/if}
					</ul>
				</div>
				<div class="col">
					<h4>Variables clés</h4>
					<ul class="vars">
						{#each node.vars as name (name)}
							<li>
								{#if name.startsWith('NEX_')}
									<a href={link('/guides/variables#nex')}><code>{name}</code></a>
								{:else}
									<a href={link(`/guides/variables#var-${name}`)}><code>{name}</code></a>
								{/if}
							</li>
						{/each}
					</ul>
				</div>
			</div>
		{/key}
	{/if}
</div>

<style>
	.arch {
		min-width: 0;
	}

	.chips {
		display: none;
		flex-wrap: wrap;
		gap: 6px;
		margin-bottom: 12px;
	}

	.plan {
		overflow-x: auto;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg) var(--radius-lg) 0 0;
		background-color: var(--surface);
		background-image:
			linear-gradient(var(--rule) 1px, transparent 1px),
			linear-gradient(90deg, var(--rule) 1px, transparent 1px);
		background-size: 28px 28px;
		background-position: -1px -1px;
	}

	.canvas {
		position: relative;
		container-type: inline-size;
		min-width: 900px;
		aspect-ratio: 1120 / 500;
	}

	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}

	.zone {
		fill: var(--bg);
		fill-opacity: 0.82;
		stroke: var(--rule-strong);
		stroke-dasharray: 5 5;
	}

	.zone-label {
		fill: var(--ink-2);
		font-family: var(--font-mono);
		font-size: 12px;
	}

	.link path {
		fill: none;
		stroke-linecap: round;
	}

	.base {
		stroke: var(--ink-3);
		stroke-width: 1.5;
		stroke-dasharray: 1;
		stroke-dashoffset: 0;
		transition: stroke 0.3s ease;
	}

	.armed .base {
		stroke-dashoffset: 1;
	}

	.armed.traced .base {
		animation: trace 1.1s var(--ease) both;
	}

	.armed.traced .d1 {
		animation-delay: 0.07s;
	}

	.armed.traced .d2 {
		animation-delay: 0.14s;
	}

	.armed.traced .d3 {
		animation-delay: 0.21s;
	}

	.armed.traced .d4 {
		animation-delay: 0.28s;
	}

	.armed.traced .d5 {
		animation-delay: 0.35s;
	}

	.armed.traced .d6 {
		animation-delay: 0.42s;
	}

	.armed.traced .d7 {
		animation-delay: 0.49s;
	}

	.pulse {
		stroke: var(--accent-fill);
		stroke-width: 3.5;
		stroke-dasharray: 0.07 0.93;
		stroke-dashoffset: 1;
		opacity: 0;
	}

	.link.on .base {
		stroke: var(--accent);
		stroke-width: 2;
	}

	.link.on .pulse {
		opacity: 1;
		animation: flow 1.9s linear infinite;
	}

	.link text {
		fill: var(--ink-2);
		font-family: var(--font-mono);
		font-size: 12px;
		transition: fill 0.3s ease;
	}

	.link.on text {
		fill: var(--ink);
		font-weight: 600;
	}

	.node {
		position: absolute;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 0.25em;
		padding: 0 1.1em;
		border: 1px solid var(--ink);
		border-radius: 8px;
		background: var(--surface);
		color: var(--ink);
		font-size: clamp(11px, 1.3cqw, 16px);
		text-align: left;
		cursor: pointer;
		transition:
			transform 0.4s var(--ease),
			background-color 0.25s ease,
			color 0.25s ease,
			border-color 0.25s ease;
	}

	.node.optional {
		border-style: dashed;
		border-color: var(--ink-3);
	}

	.node:hover {
		transform: translateY(-2px);
	}

	.node[aria-pressed='true'] {
		border-style: solid;
		border-color: var(--accent-fill);
		background: var(--accent-fill);
		color: var(--on-accent);
	}

	.name {
		font-family: var(--font-display);
		font-weight: 680;
		font-size: 1.12em;
		letter-spacing: -0.02em;
		line-height: 1.1;
	}

	.sub {
		font-family: var(--font-mono);
		font-size: 0.74em;
		line-height: 1.25;
		color: var(--ink-2);
	}

	.node[aria-pressed='true'] .sub {
		color: var(--on-accent);
	}

	.n-client {
		left: 2.68%;
		top: 38%;
		width: 16.96%;
		height: 24%;
	}

	.n-caddy {
		left: 27.68%;
		top: 14%;
		width: 15.18%;
		height: 18%;
	}

	.n-server {
		left: 50.89%;
		top: 12%;
		width: 20.54%;
		height: 30%;
	}

	.n-voice {
		left: 27.68%;
		top: 70%;
		width: 19.64%;
		height: 22%;
	}

	.n-nex {
		left: 54.46%;
		top: 74%;
		width: 16.96%;
		height: 18%;
	}

	.n-smtp {
		left: 80.36%;
		top: 8%;
		width: 16.96%;
		height: 16%;
	}

	.n-oauth {
		left: 80.36%;
		top: 34%;
		width: 16.96%;
		height: 16%;
	}

	.n-stockfish {
		left: 80.36%;
		top: 60%;
		width: 16.96%;
		height: 16%;
	}

	.detail {
		display: grid;
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr) minmax(0, 1fr);
		border: 1px solid var(--rule-strong);
		border-top: 0;
		border-radius: 0 0 var(--radius-lg) var(--radius-lg);
		background: var(--surface);
		animation: detail-in 0.4s var(--ease);
	}

	.col {
		padding: 22px 24px 24px;
		min-width: 0;
	}

	.col + .col {
		border-left: 1px solid var(--rule);
	}

	h3 {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 10px;
		font-size: 1.5rem;
	}

	.opt {
		padding: 1px 8px;
		border: 1px dashed var(--ink-3);
		border-radius: 999px;
		font-family: var(--font-mono);
		font-size: 0.7rem;
		font-weight: 500;
		letter-spacing: 0;
		color: var(--ink-2);
	}

	.role p {
		margin-top: 10px;
		color: var(--ink-2);
		max-width: 54ch;
	}

	.guide {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-top: 14px;
		font-weight: 560;
	}

	h4 {
		font-family: var(--font-mono);
		font-size: 0.75rem;
		font-weight: 500;
		letter-spacing: 0;
		color: var(--ink-2);
	}

	ul {
		list-style: none;
		margin: 10px 0 0;
		padding: 0;
		font-size: 0.9rem;
	}

	li {
		padding: 6px 0;
		border-top: 1px solid var(--rule);
		overflow-wrap: anywhere;
	}

	.origin {
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-2);
	}

	.vars code {
		font-size: 0.8rem;
	}

	@keyframes trace {
		from {
			stroke-dashoffset: 1;
		}
		to {
			stroke-dashoffset: 0;
		}
	}

	@keyframes flow {
		from {
			stroke-dashoffset: 1;
		}
		to {
			stroke-dashoffset: 0;
		}
	}

	@keyframes detail-in {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}

	@media (max-width: 860px) {
		.chips {
			display: flex;
		}

		.detail {
			grid-template-columns: 1fr;
		}

		.col + .col {
			border-left: 0;
			border-top: 1px solid var(--rule);
		}

		.col {
			padding: 18px;
		}

		.node {
			min-height: 44px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.armed .base,
		.armed.traced .base {
			animation: none;
			stroke-dashoffset: 0;
		}

		.link.on .pulse {
			animation: none;
			stroke-dasharray: 1;
			stroke-dashoffset: 0;
			opacity: 0.35;
		}
	}
</style>
