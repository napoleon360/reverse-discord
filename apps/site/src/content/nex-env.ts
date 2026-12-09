export type NexVar = {
	name: string;
	fallback: string;
	rule: string;
	secret?: boolean;
};

export const nexVariables: NexVar[] = [
	{
		name: 'NEX_TOKEN',
		fallback: 'obligatoire hors bot officiel',
		rule: 'Jeton du robot (`RCORD_BOT_TOKEN` est accepté aussi). À laisser vide quand Nex est le bot officiel : le jeton vient de `rcord-server` ou de systemd.',
		secret: true
	},
	{
		name: 'NEX_INSTANCE_URL',
		fallback: 'obligatoire',
		rule: 'Adresse de l’instance, sans `/api` (`RCORD_URL` est accepté aussi). `http://` seulement vers la machine elle-même, sauf `NEX_ALLOW_INSECURE`.'
	},
	{
		name: 'NEX_ALLOW_INSECURE',
		fallback: 'vide',
		rule: '`oui` autorise `http://` vers une autre machine. Réservé à un réseau de test.'
	},
	{
		name: 'NEX_OWNER_IDS',
		fallback: 'vide',
		rule: 'Identifiants des personnes qui hébergent Nex, séparés par des virgules. Vide : `/owner` est refusé à tous.'
	},
	{
		name: 'NEX_DATA_DIR',
		fallback: 'data',
		rule: 'Base SQLite de Nex, sauvegardes et verrou d’instance. Sous systemd, laissez-la commentée : l’unité range les données dans `/var/lib/nex-rcord`.'
	},
	{
		name: 'NEX_LOG_DIR',
		fallback: 'logs',
		rule: 'Journal tournant `nex.log`. Sous systemd : `/var/log/nex-rcord`.'
	},
	{
		name: 'NEX_LOG_LEVEL',
		fallback: 'INFO',
		rule: '`DEBUG`, `INFO`, `WARNING` ou `ERROR`.'
	},
	{
		name: 'NEX_BACKUP_HOURS',
		fallback: '24',
		rule: 'Heures entre deux sauvegardes à chaud de la base de Nex, de 1 à 168.'
	},
	{
		name: 'NEX_FFMPEG',
		fallback: '`ffmpeg` du PATH',
		rule: 'Programme ffmpeg, chemin complet, ou `aucun`. Sans ffmpeg : pas de musique en ligne, pas de volume ni de filtre ; la radio intégrée et les fichiers Ogg Opus marchent encore.'
	},
	{
		name: 'NEX_YTDLP',
		fallback: 'activé si `yt-dlp` est installé',
		rule: '`aucun` coupe la musique en ligne ; `oui` l’exige et refuse de démarrer sans le module.'
	},
	{
		name: 'NEX_YTDLP_JS',
		fallback: 'premier trouvé parmi `deno`, `node`, `bun`, `quickjs`',
		rule: 'Moteur JavaScript que `yt-dlp` peut lancer pour certains titres de YouTube, ou son chemin. `aucun` l’interdit : c’est le réglage de l’unité systemd.'
	},
	{
		name: 'NEX_MUSIC_DIR',
		fallback: 'data/musique',
		rule: 'Dossier des fichiers que `/music play` peut lire, sous-dossiers compris. Nex n’en sort jamais.'
	},
	{
		name: 'NEX_MUSIC_MAX_MINUTES',
		fallback: '180',
		rule: 'Durée maximale d’un titre en ligne, de 1 à 720 minutes.'
	},
	{
		name: 'NEX_XP_IMAGE_HOSTS',
		fallback: 'liste intégrée',
		rule: 'Domaines autorisés pour les fonds de carte de rang. `aucun` les interdit tous.'
	},
	{
		name: 'NEX_DEEPL_KEY',
		fallback: 'vide',
		rule: 'Clé DeepL pour la traduction des messages.',
		secret: true
	},
	{
		name: 'NEX_DEEPL_URL',
		fallback: 'API de DeepL',
		rule: 'Autre point d’accès DeepL compatible.'
	},
	{
		name: 'NEX_LIBRETRANSLATE_URL',
		fallback: 'vide',
		rule: 'Adresse d’un serveur LibreTranslate.'
	},
	{
		name: 'NEX_LIBRETRANSLATE_KEY',
		fallback: 'vide',
		rule: 'Clé du serveur LibreTranslate.',
		secret: true
	},
	{
		name: 'NEX_AI_EXTERNAL_URL',
		fallback: 'vide',
		rule: 'Point d’accès `https://` d’un fournisseur d’IA externe compatible OpenAI, pour `/ask` seulement. À poser avec le modèle et la clé.'
	},
	{
		name: 'NEX_AI_EXTERNAL_MODEL',
		fallback: 'vide',
		rule: 'Modèle demandé au fournisseur externe.'
	},
	{
		name: 'NEX_AI_EXTERNAL_KEY',
		fallback: 'vide',
		rule: 'Clé du fournisseur externe. Elle ne part que dans l’en-tête `Authorization: Bearer`, jamais dans un journal.',
		secret: true
	},
	{
		name: 'NEX_AI_EXTERNAL_KEY_FILE',
		fallback: 'vide',
		rule: 'Fichier qui contient la clé, à la place de `NEX_AI_EXTERNAL_KEY` (sous systemd : `LoadCredential=`).'
	},
	{
		name: 'NEX_PYTHON',
		fallback: 'vide',
		rule: 'Lue par `rcord-server` : interpréteur Python 3.11 ou plus récent pour lancer Nex. Vide : `bots/nex-rcord/.venv`, puis `python3`, puis `python`.'
	}
];
