import type { Domain } from './site.svelte';

export type Profile = 'local' | 'pi' | 'complet';

export type ModuleId =
	| 'sfu'
	| 'turn'
	| 'smtp'
	| 'github'
	| 'spotify'
	| 'twitch'
	| 'steam'
	| 'riot'
	| 'gif'
	| 'stockfish'
	| 'metrics'
	| 'nex';

export type Module = { id: ModuleId; label: string; hint: string };

export const MODULES: Module[] = [
	{ id: 'sfu', label: 'Vocal par le SFU', hint: 'rcord-voice sur 50000/udp. Sans lui, la voix reste en pair-à-pair.' },
	{ id: 'turn', label: 'Relais TURN (coturn)', hint: 'Pour les réseaux qui bloquent l’UDP direct.' },
	{ id: 'smtp', label: 'E-mail (SMTP)', hint: 'Réinitialisation de mot de passe par un relais 587 ou 465.' },
	{ id: 'github', label: 'Connexion GitHub', hint: 'OAuth 2.0, identifiant et secret.' },
	{ id: 'spotify', label: 'Connexion Spotify', hint: 'OAuth 2.0 avec PKCE, identifiant seul.' },
	{ id: 'twitch', label: 'Connexion Twitch', hint: 'OAuth 2.0, identifiant et secret.' },
	{ id: 'steam', label: 'Connexion Steam', hint: 'OpenID, clé Web API.' },
	{ id: 'riot', label: 'Connexion Riot Games', hint: 'RSO, identifiant, secret et région.' },
	{ id: 'gif', label: 'Recherche de GIF (GIPHY)', hint: 'Clé d’API GIPHY. Sans elle, bibliothèque de l’instance seulement.' },
	{ id: 'stockfish', label: 'Stockfish', hint: 'Bots d’échecs de 1350 à 2400 Elo.' },
	{ id: 'metrics', label: 'Métriques', hint: 'Jeton Bearer de /metrics.' },
	{ id: 'nex', label: 'Bot officiel Nex', hint: 'Créé et désigné au démarrage.' }
];

export const PROFILES: Array<{ id: Profile; label: string; about: string; modules: ModuleId[] }> = [
	{ id: 'local', label: 'Local', about: 'Essai sur votre machine, boucle locale, sans proxy.', modules: ['sfu', 'nex'] },
	{ id: 'pi', label: 'Raspberry Pi 4', about: 'Production derrière Caddy, chemins de install-pi.sh.', modules: ['sfu', 'stockfish', 'nex'] },
	{
		id: 'complet',
		label: 'Complet OAuth + Nex + SMTP',
		about: 'Production avec TURN, e-mail et toutes les connexions.',
		modules: ['sfu', 'turn', 'smtp', 'github', 'spotify', 'twitch', 'steam', 'riot', 'stockfish', 'metrics', 'nex']
	}
];

export type Line = { kind: 'title'; text: string } | { kind: 'note'; text: string } | { kind: 'pair'; key: string; value: string; fill?: boolean; secret?: boolean };

export type Secrets = Record<string, string>;

export const SECRET_KEYS = [
	'RCORD_PROXY_SECRET',
	'RCORD_ATTACHMENT_URL_SECRET',
	'RCORD_TOTP_SECRET',
	'RCORD_VOICE_TOKEN_SECRET',
	'RCORD_TURN_SECRET',
	'RCORD_OAUTH_ENC_KEY',
	'RCORD_METRICS_TOKEN'
] as const;

export function drawSecrets(): Secrets {
	const out: Secrets = {};
	for (const key of SECRET_KEYS) {
		const bytes = new Uint8Array(32);
		crypto.getRandomValues(bytes);
		out[key] = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
	}
	return out;
}

export function buildEnv(profile: Profile, enabled: Set<ModuleId>, domain: Domain, secrets: Secrets): Line[] {
	const lines: Line[] = [];
	const title = (text: string) => lines.push({ kind: 'title', text });
	const note = (text: string) => lines.push({ kind: 'note', text });
	const pair = (key: string, value: string) => lines.push({ kind: 'pair', key, value });
	const fill = (key: string, value = '') => lines.push({ kind: 'pair', key, value, fill: true });
	const secret = (key: string) => lines.push({ kind: 'pair', key, value: secrets[key] ?? '', secret: true });
	const local = profile === 'local';
	const origin = local ? (domain.local ? domain.origin : 'http://localhost:8080') : domain.local ? 'https://chat.exemple.fr' : domain.origin;
	const host = new URL(origin).hostname;
	const oauth = (['github', 'spotify', 'twitch', 'riot'] as ModuleId[]).some((id) => enabled.has(id));

	title('Réseau');
	if (local) {
		pair('RCORD_HTTP_BIND', '127.0.0.1:8080');
		pair('RCORD_PUBLIC_URL', origin);
	} else {
		pair('RCORD_TLS_MODE', 'acme');
		pair('RCORD_HTTP_BIND', '127.0.0.1:8080');
		pair('RCORD_PUBLIC_HOST', host);
		pair('RCORD_PUBLIC_URL', origin);
		pair('RCORD_ALLOWED_ORIGINS', origin);
		pair('RCORD_TRUSTED_PROXIES', '127.0.0.1,::1');
		secret('RCORD_PROXY_SECRET');
		pair('RCORD_ENV', 'production');
	}

	title('Données');
	if (local) {
		pair('DATABASE_URL', 'sqlite://data/rcord.db?mode=rwc');
		pair('RCORD_DATA_DIR', './data');
	} else {
		pair('DATABASE_URL', 'sqlite:///var/lib/rcord/rcord.db?mode=rwc');
		pair('RCORD_DATA_DIR', '/var/lib/rcord');
		pair('RCORD_ATTACHMENT_DIR', '/var/lib/rcord/attachments');
		pair('RCORD_DB_MMAP_MB', '128');
	}
	pair('RCORD_MAX_UPLOAD_MB', '50');

	title('Sessions et inscriptions');
	if (!local) {
		pair('RCORD_REGISTRATION_MODE', 'invite_only');
		pair('RCORD_MAX_WS_CONNECTIONS', '200');
	}
	secret('RCORD_ATTACHMENT_URL_SECRET');
	secret('RCORD_TOTP_SECRET');

	title('Vocal');
	if (enabled.has('sfu')) {
		secret('RCORD_VOICE_TOKEN_SECRET');
		pair('RCORD_VOICE_BIND', '0.0.0.0:50000');
		pair('RCORD_VOICE_PUBLIC_PORT', '50000');
		pair('RCORD_VOICE_CONTROL_BIND', '127.0.0.1:50001');
		pair('RCORD_VOICE_CONTROL_ADDR', '127.0.0.1:50001');
	} else {
		note('SFU coupé : la voix passe en pair-à-pair, puis par le relais WebSocket.');
		pair('RCORD_VOICE_CONTROL_ADDR', '');
	}
	if (enabled.has('turn')) {
		pair('RCORD_TURN_URLS', `turn:${host}:3478?transport=udp,turns:${host}:5349?transport=tcp`);
		secret('RCORD_TURN_SECRET');
		note('Recopiez RCORD_TURN_SECRET dans static-auth-secret de coturn.');
	}

	if (enabled.has('smtp')) {
		title('E-mail');
		fill('RCORD_SMTP_HOST');
		pair('RCORD_SMTP_PORT', '587');
		fill('RCORD_SMTP_USER');
		fill('RCORD_SMTP_PASS');
		fill('RCORD_SMTP_FROM', `rcord <rcord@${host}>`);
		pair('RCORD_SMTP_TLS', 'starttls');
	}

	const providers = (['github', 'spotify', 'twitch', 'steam', 'riot'] as ModuleId[]).filter((id) => enabled.has(id));
	if (providers.length > 0) {
		title('Connexions de comptes');
		if (oauth) secret('RCORD_OAUTH_ENC_KEY');
		for (const provider of providers) {
			note(`Adresse de retour ${provider} : ${origin}/api/v1/connections/${provider}/callback`);
			if (provider === 'github') {
				fill('RCORD_OAUTH_GITHUB_CLIENT_ID');
				fill('RCORD_OAUTH_GITHUB_CLIENT_SECRET');
			} else if (provider === 'spotify') {
				fill('RCORD_OAUTH_SPOTIFY_CLIENT_ID');
			} else if (provider === 'twitch') {
				fill('RCORD_OAUTH_TWITCH_CLIENT_ID');
				fill('RCORD_OAUTH_TWITCH_CLIENT_SECRET');
			} else if (provider === 'steam') {
				fill('RCORD_OAUTH_STEAM_CLIENT_SECRET');
			} else {
				fill('RCORD_OAUTH_RIOT_CLIENT_ID');
				fill('RCORD_OAUTH_RIOT_CLIENT_SECRET');
				pair('RCORD_OAUTH_RIOT_REGION', 'europe');
			}
		}
	}

	if (enabled.has('gif')) {
		title('GIF');
		pair('RCORD_GIF_PROVIDER', 'giphy');
		fill('RCORD_GIF_API_KEY');
		pair('RCORD_GIF_LIBRARY', 'members');
	}

	if (enabled.has('stockfish')) {
		title('Mini-jeux');
		pair('RCORD_STOCKFISH_PATH', local ? '' : '/usr/games/stockfish');
		if (local) note('Vide : stockfish est cherché dans le PATH.');
	}

	if (enabled.has('metrics')) {
		title('Métriques');
		secret('RCORD_METRICS_TOKEN');
	}

	title('Bot officiel');
	if (enabled.has('nex')) {
		note(local ? 'Nex est créé et lancé par rcord-server.' : 'Nex est créé par rcord-server et lancé par nex-rcord.service.');
	} else {
		pair('RCORD_OFFICIAL_BOT_PROVISION', '0');
	}

	title('Journal');
	pair('RUST_LOG', 'info');
	return lines;
}

export function renderEnv(lines: Line[]): string {
	return `${lines
		.map((line, index) => {
			if (line.kind === 'title') return `${index === 0 ? '' : '\n'}# ${line.text}`;
			if (line.kind === 'note') return `# ${line.text}`;
			return `${line.key}=${line.value}`;
		})
		.join('\n')}\n`;
}
