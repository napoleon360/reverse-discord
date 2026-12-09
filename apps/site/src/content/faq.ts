export type FaqEntry = { id: string; audience: 'utilisateurs' | 'administrateurs'; question: string; answer: string; link?: { href: string; label: string } };

export const FAQ: FaqEntry[] = [
	{
		id: 'installer',
		audience: 'utilisateurs',
		question: 'Faut-il installer quelque chose pour utiliser rcord ?',
		answer:
			'Non. Ouvrez l’adresse de votre instance dans un navigateur récent : le serveur sert lui-même l’interface complète, voix et partage d’écran compris. L’application Windows est facultative ; elle ajoute la zone de notification, les raccourcis globaux et Windows Hello.',
		link: { href: '/download', label: 'Télécharger rcord' }
	},
	{
		id: 'compatible-discord',
		audience: 'utilisateurs',
		question: 'rcord est-il compatible avec Discord ?',
		answer:
			'Non. Discord sert de référence fonctionnelle, mais le protocole de rcord est le sien. Il n’y a ni pont, ni import de serveur, ni compatibilité avec les robots Discord : un robot s’écrit avec les SDK de rcord.'
	},
	{
		id: 'chiffrement',
		audience: 'utilisateurs',
		question: 'Mes messages sont-ils chiffrés de bout en bout ?',
		answer:
			'Seulement dans les conversations secrètes, à deux. Les salons de serveur, les groupes, la voix et la vidéo sont protégés par HTTPS et DTLS-SRTP jusqu’au serveur, que son administrateur peut lire.',
		link: { href: '/fonctionnalites/compte-securite', label: 'Ce que protège l’E2EE' }
	},
	{
		id: 'mobile',
		audience: 'utilisateurs',
		question: 'Existe-t-il une application mobile ?',
		answer:
			'Non. L’interface web s’adapte aux petits écrans sous 768 pixels, avec des tiroirs et des cibles de 44 pixels, mais elle n’a jamais été essayée sur un vrai téléphone.'
	},
	{
		id: 'email',
		audience: 'utilisateurs',
		question: 'Faut-il une adresse e-mail pour créer un compte ?',
		answer:
			'Non. Un nom d’utilisateur et un mot de passe de 12 caractères suffisent. L’e-mail est facultatif et ne sert qu’à réinitialiser le mot de passe, si l’administrateur a configuré un relais SMTP.'
	},
	{
		id: 'abonnement',
		audience: 'utilisateurs',
		question: 'Y a-t-il un abonnement ou des achats ?',
		answer:
			'Non. rcord est un logiciel libre sous licence MIT. Les décorations de profil, les jeux, le partage d’écran et les envois de fichiers ne dépendent d’aucun abonnement : les limites sont celles que règle l’administrateur de l’instance.'
	},
	{
		id: 'mot-de-passe-perdu',
		audience: 'utilisateurs',
		question: 'J’ai perdu mon mot de passe. Que faire ?',
		answer:
			'Si votre compte a une adresse e-mail vérifiée et que l’instance a un relais SMTP, utilisez « Mot de passe oublié ? » sur l’écran de connexion. Sinon, adressez-vous à l’administrateur de votre instance.',
		link: { href: '/guides/smtp', label: 'E-mail et SMTP' }
	},
	{
		id: 'navigateurs',
		audience: 'utilisateurs',
		question: 'Quels navigateurs fonctionnent ?',
		answer:
			'Tous les essais automatisés ont été faits dans Chrome. Edge et Firefox récents sont visés, mais rien n’y a été vérifié, pas plus que dans Safari. Le relais vocal de secours exige WebCodecs.'
	},
	{
		id: 'materiel',
		audience: 'administrateurs',
		question: 'Sur quoi héberger une instance ?',
		answer:
			'rcord vise un Raspberry Pi 4 sous Linux ARM64 et tourne aussi sur un serveur Linux x86_64 ou sous Docker. Les scripts d’installation existent, mais ils n’ont encore jamais été exécutés sur un vrai Pi : toutes les mesures viennent de Windows.',
		link: { href: '/download#serveur', label: 'Déployer rcord-server' }
	},
	{
		id: 'ports',
		audience: 'administrateurs',
		question: 'Quels ports faut-il ouvrir ?',
		answer:
			'443 en TCP et en UDP pour Caddy, et 50000 en UDP pour le relais vocal. Le port 80 ne sert qu’au défi HTTP-01. Les ports 8080 et 50001 n’écoutent que sur la boucle locale et ne s’ouvrent jamais.',
		link: { href: '/guides/vocal-turn-pare-feu', label: 'Vocal, TURN et pare-feu' }
	},
	{
		id: 'domaine',
		audience: 'administrateurs',
		question: 'Faut-il un nom de domaine ?',
		answer:
			'Oui pour une instance publique : Caddy obtient le certificat par ACME. Sans domaine, le nom HTTPS que donne Tailscale convient à une instance privée. Le micro, la caméra et les passkeys exigent une page en https://.',
		link: { href: '/guides/caddy-https', label: 'Caddy et HTTPS' }
	},
	{
		id: 'sans-nex',
		audience: 'administrateurs',
		question: 'Peut-on se passer du bot Nex ?',
		answer:
			'Oui. Masquez nex-rcord.service et posez RCORD_OFFICIAL_BOT_PROVISION=0 : le serveur ne crée plus l’application. Sans Python 3.11, le serveur démarre de toute façon sans Nex.',
		link: { href: '/guides/nex', label: 'Déployer Nex' }
	},
	{
		id: 'sauvegarde',
		audience: 'administrateurs',
		question: 'Comment sauvegarder une instance ?',
		answer:
			'Par rcord-cli admin backup, ou par le script backup.sh, qui garde sept sauvegardes par défaut. La base SQLite, les fichiers joints et rcord.env forment l’instance entière.',
		link: { href: '/guides/sauvegardes', label: 'Sauvegardes' }
	},
	{
		id: 'tiers',
		audience: 'administrateurs',
		question: 'rcord envoie-t-il des données à des tiers ?',
		answer:
			'Aucune par défaut : pas de télémétrie, pas de serveur STUN tiers, pas de police ni de script distant. Un tiers n’est contacté que si vous le configurez (GIPHY, un fournisseur OAuth, un relais SMTP) ou si un membre lance une vidéo YouTube.'
	},
	{
		id: 'premier-admin',
		audience: 'administrateurs',
		question: 'Comment devient-on administrateur de l’instance ?',
		answer:
			'Par la machine seulement : rcord-cli admin promote. Aucun compte ne devient administrateur par l’interface, RCORD_ADMIN_ALLOWLIST peut restreindre encore la liste, et le Panneau Admin exige la double authentification.',
		link: { href: '/guides/premier-admin', label: 'Premier administrateur' }
	},
	{
		id: 'capacite',
		audience: 'administrateurs',
		question: 'Combien de personnes une instance supporte-t-elle ?',
		answer:
			'Sur un PC de bureau, 200 connexions simultanées et un salon vocal de 10 personnes ont été tenus sans perte, pour 131 Mio de mémoire au plus. Ce sont les cibles du Pi 4, mais le Pi lui-même reste à mesurer.',
		link: { href: '/download#calculateur', label: 'Calculateur de ressources' }
	}
];
