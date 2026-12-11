export type Area = 'Installation' | 'Réseau' | 'Vocal' | 'Compte' | 'Connexions' | 'Nex' | 'Jeux' | 'Application Windows' | 'Interface';

export type Trouble = { id: string; area: Area; symptom: string; cause: string; fix: string; link?: { href: string; label: string } };

export const AREAS: Area[] = ['Installation', 'Réseau', 'Vocal', 'Compte', 'Connexions', 'Nex', 'Jeux', 'Application Windows', 'Interface'];

export const TROUBLES: Trouble[] = [
	{
		id: 'demarrage-refuse',
		area: 'Installation',
		symptom: 'rcord-server refuse de démarrer',
		cause: 'Une variable d’environnement est mal écrite, ou un secret manque alors que RCORD_ENV vaut production.',
		fix: 'Lisez la dernière ligne du journal (journalctl -u rcord-server -n 30) : elle nomme la variable et sa règle. Corrigez rcord.env, puis redémarrez.',
		link: { href: '/guides/variables', label: 'Référence des variables' }
	},
	{
		id: 'env-ignore',
		area: 'Installation',
		symptom: 'Une variable de rcord.env est ignorée en local',
		cause: 'rcord-server ne lit aucun fichier : il ne lit que l’environnement du processus.',
		fix: 'Passez par run-local.ps1, ou exportez les variables dans le shell avant de lancer le serveur.',
		link: { href: '/guides/installation-locale', label: 'Installation locale' }
	},
	{
		id: 'interface-absente',
		area: 'Installation',
		symptom: 'L’API répond mais l’interface ne s’affiche pas',
		cause: 'L’interface n’a pas été construite, ou RCORD_UI_DIR ne désigne pas son dossier.',
		fix: 'Construisez l’interface (npm run build dans apps/desktop/ui) et vérifiez RCORD_UI_DIR.',
		link: { href: '/guides/installation-locale', label: 'Installation locale' }
	},
	{
		id: '403-40030',
		area: 'Réseau',
		symptom: 'Toutes les requêtes reçoivent 403, code 40030',
		cause: 'Le serveur ne répond en HTTP clair qu’à sa propre machine. La requête vient d’ailleurs sans passer par un proxy de confiance, ou RCORD_PROXY_SECRET ne correspond pas.',
		fix: 'Passez par Caddy en https://, et donnez le même RCORD_PROXY_SECRET à Caddy et au serveur. Sous Docker, ajoutez l’adresse du pont à RCORD_TRUSTED_PROXIES.',
		link: { href: '/guides/caddy-https', label: 'Caddy et HTTPS' }
	},
	{
		id: 'certificat',
		area: 'Réseau',
		symptom: 'Caddy n’obtient pas de certificat',
		cause: 'Le nom de domaine ne pointe pas vers la machine, ou les ports 80 et 443 ne sont pas joignables depuis Internet.',
		fix: 'Vérifiez l’enregistrement DNS, la redirection de ports de la box, puis le journal de Caddy.',
		link: { href: '/guides/caddy-https', label: 'Caddy et HTTPS' }
	},
	{
		id: 'websocket-origine',
		area: 'Réseau',
		symptom: 'La page s’affiche mais reste sur « Connexion… »',
		cause: 'L’origine de la page n’est sans doute pas dans RCORD_ALLOWED_ORIGINS : le serveur refuse alors le WebSocket.',
		fix: 'Mettez l’origine exacte de l’instance, schéma compris, dans RCORD_ALLOWED_ORIGINS.',
		link: { href: '/guides/variables', label: 'Référence des variables' }
	},
	{
		id: 'micro-absent',
		area: 'Vocal',
		symptom: 'Le micro, la caméra ou le partage d’écran ne sont pas proposés',
		cause: 'Le navigateur n’ouvre ces accès que sur une page sécurisée.',
		fix: 'Servez l’instance en https://, ou utilisez http://localhost en développement.',
		link: { href: '/guides/caddy-https', label: 'Caddy et HTTPS' }
	},
	{
		id: 'relais-serveur',
		area: 'Vocal',
		symptom: 'Le dock affiche « Relais serveur »',
		cause: 'Aucun chemin UDP ne passe : le port 50000/udp est fermé, ou le réseau du membre bloque l’UDP.',
		fix: 'Ouvrez 50000/udp sur le pare-feu et sur la box. Pour les réseaux qui bloquent l’UDP, ajoutez un relais TURN.',
		link: { href: '/guides/vocal-turn-pare-feu', label: 'Vocal, TURN et pare-feu' }
	},
	{
		id: 'pair-a-pair',
		area: 'Vocal',
		symptom: 'La voix reste en pair-à-pair',
		cause: 'RCORD_VOICE_TOKEN_SECRET est vide ou diffère entre rcord-server et rcord-voice, ou rcord-voice ne tourne pas.',
		fix: 'Posez le même secret pour les deux services, puis vérifiez rcord-voice status.',
		link: { href: '/guides/vocal-turn-pare-feu', label: 'Vocal, TURN et pare-feu' }
	},
	{
		id: 'turn-refus',
		area: 'Vocal',
		symptom: 'Le serveur refuse de démarrer après l’ajout de TURN',
		cause: 'RCORD_TURN_URLS est posé sans RCORD_TURN_SECRET, ou l’inverse.',
		fix: 'Posez les deux, avec le même secret que static-auth-secret de coturn.',
		link: { href: '/guides/vocal-turn-pare-feu', label: 'Vocal, TURN et pare-feu' }
	},
	{
		id: 'salon-plein',
		area: 'Vocal',
		symptom: '« Ce salon vocal est plein »',
		cause: 'Le salon a une limite d’utilisateurs.',
		fix: 'Un membre qui peut gérer les salons relève la limite dans « Modifier le salon ».'
	},
	{
		id: 'connexion-bloquee',
		area: 'Compte',
		symptom: 'La connexion est refusée alors que le mot de passe est juste',
		cause: 'Après 5 échecs consécutifs, le serveur refuse toute tentative pendant 30 secondes, puis de plus en plus longtemps, jusqu’à 15 minutes (429, code 40064).',
		fix: 'Attendez le délai annoncé. Un succès remet le compteur à zéro.'
	},
	{
		id: '2fa-503',
		area: 'Compte',
		symptom: 'La double authentification refuse de s’activer (503)',
		cause: 'Ni RCORD_TOTP_SECRET ni RCORD_VOICE_TOKEN_SECRET n’est posé.',
		fix: 'Posez RCORD_TOTP_SECRET (openssl rand -hex 32), puis redémarrez.',
		link: { href: '/guides/variables', label: 'Référence des variables' }
	},
	{
		id: 'passkeys-absentes',
		area: 'Compte',
		symptom: 'Les passkeys sont indisponibles',
		cause: 'RCORD_PUBLIC_URL est vide, ou l’instance est ouverte par une adresse IP ou par 127.0.0.1.',
		fix: 'Posez RCORD_PUBLIC_URL sur un nom de domaine en https://. En développement, ouvrez http://localhost et non http://127.0.0.1.',
		link: { href: '/guides/passkeys-qr', label: 'Passkeys et QR Code' }
	},
	{
		id: 'email-absent',
		area: 'Compte',
		symptom: 'L’e-mail de réinitialisation n’arrive pas',
		cause: 'Le relais SMTP refuse l’envoi, ou le message part en indésirable faute de SPF, DKIM et DMARC. Le port 25 est refusé par rcord et bloqué par la plupart des fournisseurs d’accès.',
		fix: 'Utilisez un relais authentifié sur 587 (STARTTLS) ou 465 (SMTPS), puis publiez SPF, DKIM et DMARC pour le domaine expéditeur.',
		link: { href: '/guides/smtp', label: 'E-mail et SMTP' }
	},
	{
		id: 'inscriptions-fermees',
		area: 'Compte',
		symptom: '« Les inscriptions sont fermées sur ce serveur. »',
		cause: 'Le mode d’inscription vaut closed, ou invite_only sans code.',
		fix: 'Créez un code par rcord-cli admin invite, ou changez le mode. Si RCORD_REGISTRATION_MODE est posé, le Panneau Admin ne peut plus le changer (403, code 40065).',
		link: { href: '/guides/premier-admin', label: 'Premier administrateur' }
	},
	{
		id: 'admin-40057',
		area: 'Compte',
		symptom: 'Le Panneau Admin répond 403, code 40057',
		cause: 'La double authentification n’est pas activée sur le compte administrateur.',
		fix: 'Activez-la dans Paramètres › Mon compte, puis reconnectez-vous.',
		link: { href: '/guides/premier-admin', label: 'Premier administrateur' }
	},
	{
		id: 'non-configure',
		area: 'Connexions',
		symptom: 'Un service manque dans la grille « Ajouter une connexion »',
		cause: 'RCORD_PUBLIC_URL, RCORD_OAUTH_ENC_KEY ou les identifiants du fournisseur manquent.',
		fix: 'Posez les variables du fournisseur, puis redémarrez rcord-server.',
		link: { href: '/guides/oauth', label: 'Connexions de comptes' }
	},
	{
		id: 'redirect-mismatch',
		area: 'Connexions',
		symptom: 'Le fournisseur affiche redirect_uri_mismatch ou « invalid redirect »',
		cause: 'L’adresse de retour déclarée chez le fournisseur diffère de celle que rcord envoie.',
		fix: 'Déclarez exactement RCORD_PUBLIC_URL suivi de /api/v1/connections/<fournisseur>/callback, sans barre finale.',
		link: { href: '/guides/oauth', label: 'Connexions de comptes' }
	},
	{
		id: 'domaine-dns',
		area: 'Connexions',
		symptom: 'La vérification d’un domaine est indisponible',
		cause: 'Le serveur n’a pas de résolveur DNS : c’est le cas sous Windows hors run-local.ps1.',
		fix: 'Posez RCORD_DNS_RESOLVER sur l’adresse d’un résolveur.',
		link: { href: '/guides/connexion-domaine', label: 'Vérifier un domaine' }
	},
	{
		id: 'nex-absent',
		area: 'Nex',
		symptom: 'Nex n’apparaît pas ; le journal dit « the server runs without its official bot »',
		cause: 'Python 3.11 ou le dossier de Nex manque.',
		fix: 'Installez python3-venv, redéployez, puis redémarrez rcord-server.',
		link: { href: '/guides/nex', label: 'Déployer Nex' }
	},
	{
		id: 'nex-code-3',
		area: 'Nex',
		symptom: 'Nex s’arrête avec le code 3',
		cause: 'Une autre copie tourne avec le même dossier de données ou le même jeton.',
		fix: 'Arrêtez l’autre copie, puis systemctl reset-failed nex-rcord et systemctl start nex-rcord.',
		link: { href: '/guides/nex', label: 'Déployer Nex' }
	},
	{
		id: 'nex-ffmpeg',
		area: 'Nex',
		symptom: '/music play répond que ffmpeg est absent',
		cause: 'ffmpeg n’est pas installé, ou NEX_FFMPEG pointe ailleurs.',
		fix: 'sudo apt install ffmpeg, puis redémarrez nex-rcord.',
		link: { href: '/guides/nex-musique', label: 'Musique de Nex' }
	},
	{
		id: 'nex-ytdlp',
		area: 'Nex',
		symptom: '/music play répond que yt-dlp est dépassé',
		cause: 'YouTube a changé depuis la version installée.',
		fix: 'Mettez yt-dlp à jour dans le venv de Nex, puis redémarrez nex-rcord.',
		link: { href: '/guides/nex-musique', label: 'Musique de Nex' }
	},
	{
		id: 'stockfish-grise',
		area: 'Jeux',
		symptom: 'Les niveaux d’échecs de 1350 à 2400 Elo sont grisés',
		cause: 'Le serveur ne trouve pas le binaire Stockfish.',
		fix: 'Installez stockfish, ou posez RCORD_STOCKFISH_PATH sur son chemin.',
		link: { href: '/guides/stockfish', label: 'Stockfish' }
	},
	{
		id: 'smartscreen',
		area: 'Application Windows',
		symptom: '« Windows a protégé votre ordinateur »',
		cause: 'L’installateur n’est pas signé : SmartScreen ne le connaît pas.',
		fix: 'Vérifiez l’empreinte SHA-256 du fichier, puis « Informations complémentaires » et « Exécuter quand même ».',
		link: { href: '/download#verifier', label: 'Vérifier le téléchargement' }
	},
	{
		id: 'http-refuse',
		area: 'Application Windows',
		symptom: 'L’application refuse l’adresse du serveur',
		cause: 'Elle n’accepte http:// que pour localhost et 127.0.0.1.',
		fix: 'Saisissez l’adresse en https://.'
	},
	{
		id: 'notifications-windows',
		area: 'Application Windows',
		symptom: 'Les notifications de Windows n’apparaissent pas',
		cause: 'rcord.exe est lancé sans installation : Windows s’appuie sur le raccourci du menu Démarrer.',
		fix: 'Installez l’application avec l’installateur.'
	},
	{
		id: 'theme-illisible',
		area: 'Interface',
		symptom: 'Un thème CSS rend l’écran illisible',
		cause: 'Le thème importé masque ou recouvre l’interface.',
		fix: 'Ctrl+Maj+F12 coupe tout le CSS personnalisé. Corrigez ou supprimez le thème, puis « Réactiver le CSS personnalisé ».',
		link: { href: '/fonctionnalites/personnalisation', label: 'Personnalisation' }
	},
	{
		id: 'liens-fichiers',
		area: 'Interface',
		symptom: 'Les liens de fichiers meurent à chaque redémarrage',
		cause: 'RCORD_ATTACHMENT_URL_SECRET est vide : un secret aléatoire est tiré à chaque démarrage.',
		fix: 'Posez RCORD_ATTACHMENT_URL_SECRET (openssl rand -hex 32).',
		link: { href: '/guides/variables', label: 'Référence des variables' }
	}
];
