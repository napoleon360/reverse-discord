# Parité — Identité visuelle et sonore : icônes, badges et sons (J55-HS-a)

Fiche de référence écrite avant l’intégration, marques relues ligne à ligne après l’intégration. Discord est la référence fonctionnelle pour les sons d’interface (Paramètres → Notifications → Sons), les badges de profil, la balise « APP » des applications et les pastilles de présence. Les sons et les icônes des mini-jeux n’ont pas d’équivalent Discord : leur référence est le jeu de plateau ou de société lui-même et les sites de jeu en ligne cités dans `jeux-plateau.md`, `jeux-mots-quiz.md`, `poker.md` et `jeux-soiree.md`. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Badges : « Profile Badges 101 », `https://support.discord.com/hc/en-us/articles/360035962891-Profile-Badges-101` (badges sous le pseudo du profil, nom au survol, badges d’ancienneté Nitro et Boost par paliers : bronze, argent, or, platine, diamant, émeraude, rubis, opale) ; « Discord Profile Badges: What Each Badge Means », `https://support.discord.com/hc/en-us/articles/44369363856663` (Staff, Partenaire, Modérateur certifié, Développeur actif, Soutien de la première heure, Chasseur de bugs, Développeur de bot vérifié, Ancien pseudo, Quêtes).
- Balise des applications : la balise « BOT » a été renommée « APP » pour toutes les applications (`https://support.discord.com/hc/en-us/articles/360035962891-Profile-Badges-101`, section des applications, et `https://discord.com/developers/docs/topics/community-resources`).
- Sons : « Notifications Settings 101 », `https://support.discord.com/hc/en-us/articles/215253258-Notifications-Settings-101` (Paramètres → Notifications → Sons : une bascule par son, « Désactiver tous les sons de notification ») ; « Soundboard », `https://support.discord.com/hc/en-us/articles/12612888127767` (volume du soundboard dans Voix et vidéo) ; « Mobile Notifications », `https://support.discord.com/hc/en-us/articles/218892547` ; « Group Chat and Calls », `https://support.discord.com/hc/en-us/articles/223657667` (sonnerie entrante, sonnerie sortante, fin d’appel).
- Pastilles de présence : « Status » de Discord (en ligne pastille verte, inactif croissant jaune, ne pas déranger disque rouge barré, invisible et hors ligne anneau gris, téléphone pour une connexion mobile), relevé sur l’application et dans `https://support.discord.com/hc/en-us/articles/227779547` (statut personnalisé, « Invisible »).
- Licence des sons depuis J55-HS-c : Creative Commons Zero 1.0, `https://creativecommons.org/publicdomain/zero/1.0/` ; packs Kenney publiés sur OpenGameArt avec un fichier de licence CC0 : `https://opengameart.org/content/interface-sounds`, `https://opengameart.org/content/54-casino-sound-effects-cards-dice-chips`, `https://opengameart.org/content/50-rpg-sound-effects`, `https://opengameart.org/content/85-short-music-jingles` ; page de l’auteur `https://kenney.nl/assets`. Les bruitages ElevenLabs de J55-HS-a et leur licence non commerciale sont retirés.

## 1. Sons : réglages

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Paramètres → Notifications → Sons : une bascule par son | Paramètres → Voix & Vidéo → Sons : bascule par son pour les catégories « Appels & Vocal » et « Notifications & Chat », bouton « Écouter » sur chaque ligne | identique |
| 1.2 | « Désactiver tous les sons de notification » | bascule par catégorie et volume principal à 0 | adapté à rcord : trois catégories au lieu d’un interrupteur unique, pour couper les mini-jeux sans couper les appels |
| 1.3 | Aucun volume propre aux effets sonores (volume système) | volume principal et trois curseurs : Appels & Vocal, Notifications & Chat, Mini-jeux, avec un bouton « Tester » par catégorie | adapté à rcord : demande du jalon ; courbe perceptive (carré du curseur) |
| 1.4 | Volume du soundboard dans Voix et vidéo | inchangé (J25), au même endroit | identique |
| 1.5 | Packs de sons Nitro | aucun profil ni pack : un seul jeu de sons masterisés | adapté à rcord : pas de Nitro ; les trois profils synthétiques de J22 sont retirés au profit de fichiers masterisés |
| 1.6 | Ne pas déranger coupe les sons de notification | « Ne pas déranger » coupe les sons d’appel et de chat, sauf l’alerte d’un ami proche quand l’exception J22 est active | identique |
| 1.7 | Mode streamer : « Désactiver les sons » | le mode streamer coupe tous les sons, mini-jeux compris | identique |
| 1.8 | Sourdine casque : les sons de la pièce restent audibles chez Discord | casque coupé : les arrivées, départs, partages et chuchotements des autres se taisent ; vos propres actions sonnent | adapté à rcord : comportement de J22 conservé |
| 1.9 | Sons des Activités (début, fin, arrivée d’un joueur) | son d’invitation quand une partie est lancée dans votre salon vocal, son d’arrivée dans le salon de partie d’un jeu | identique |
| 1.10 | Aucun réglage propre aux jeux | bouton de sourdine de chaque mini-jeu relié à la catégorie « Mini-jeux » | adapté à rcord : les jeux sont intégrés |
| 1.11 | Lecture sans bruit au démarrage (aucune salve à la connexion) | silence pendant la reprise de session (J22), aucun son avant le premier geste, aucune erreur de lecture en console | identique |

## 2. Sons : déclencheurs d’appel, de vocal et de chat

| # | Référence Discord | Identifiant rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Rejoindre un vocal / le quitter | `voice.join_self`, `voice.leave_self` | identique |
| 2.2 | Un membre arrive / part | `voice.join_other`, `voice.leave_other` | identique |
| 2.3 | Déplacé par un modérateur (« User Moved ») | `voice.moved`, sans son de connexion à la suite | identique |
| 2.4 | Déconnecté (« Voice Disconnected ») | `voice.disconnected` quand le serveur vous retire | identique |
| 2.5 | Micro coupé / rétabli ; casque coupé / rétabli | `voice.mute`, `voice.unmute`, `voice.deafen`, `voice.undeafen` | identique |
| 2.6 | Appuyer-pour-parler : activation / relâchement | `voice.ptt_on`, `voice.ptt_off` | identique |
| 2.7 | Début / fin de diffusion | `stream.start`, `stream.stop` | identique |
| 2.8 | Spectateur qui rejoint / quitte une diffusion | aucun | non fait : le serveur ne suit pas les spectateurs d’une diffusion (aucune donnée) |
| 2.9 | Invité à parler (scène) | aucun | non fait : aucune invitation à parler n’existe côté scène rcord (lever la main seulement) |
| 2.10 | Sonnerie entrante / sortante en boucle | `call.incoming`, `call.outgoing`, relancées par période (pas de boucle de tampon) | identique |
| 2.11 | Appel connecté / appel terminé | `call.connected`, `call.ended` | identique |
| 2.12 | Message reçu / mention | `chat.message`, `chat.mention` | identique |
| 2.13 | Alerte d’un ami proche en « Ne pas déranger » | `chat.vip` | adapté à rcord : exception propre à rcord (J22) |
| 2.14 | Rappel arrivé à échéance | `chat.reminder` | adapté à rcord : rappels propres à rcord |
| 2.15 | Chuchotement reçu | `voice.whisper` | adapté à rcord : chuchotement propre à rcord (J24) |
| 2.16 | Échec d’une action | `ui.error`, jamais pour une coupure réseau | adapté à rcord : Discord ne sonne pas les erreurs ; son discret, coupé avec la catégorie chat |
| 2.17 | Invitation à une Activité | `ui.activity_invite` | identique |

## 3. Sons : production et lecture

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Fichiers courts compressés (Discord sert des `.mp3`) | `.webm` Opus de 1 à 18 Ko, boucles sous 60 Ko, repli `.m4a` AAC pour les navigateurs sans Opus en WebM | adapté à rcord : Opus plus léger ; repli automatique et basculement unique si le décodage WebM échoue |
| 3.2 | Sonie homogène | silences coupés avec fondus de 5 ms et 12 ms, sonie BS.1770 à −18 LUFS (interface, voix, notifications) et −16 LUFS (mini-jeux) à 1 LU près, crête vraie sous −1,5 dBTP par écrêtage doux et limiteur à anticipation ; volume de lecture à 0,5 dans le moteur (J55-HS-c) | adapté à rcord : chaîne de mastering reproductible dans `tools/sounds` |
| 3.3 | Chargement à la demande | rien dans le chunk initial ; octets prérécupérés avant le premier geste, décodés au déverrouillage ; cache décodé LRU de 48 sons ; préchargement par jeu à l’ouverture d’une partie | identique |
| 3.4 | Polyphonie | 8 voix au plus, 2 par son, intervalle minimal par son (1,5 s pour les sons de chat) ; un son prêt plus de 500 ms trop tard est abandonné | identique |
| 3.5 | Cache HTTP | `Content-Type: audio/webm` ou `audio/mp4`, `Cache-Control: public, max-age=86400` (serveur et Caddy) | adapté à rcord : un jour et non immuable, car les fichiers publics ne portent pas d’empreinte |
| 3.6 | Bruitages organiques | depuis J55-HS-c, 88 sons tirés d’enregistrements Kenney CC0 (interface, casino, RPG, jingles), recoupés, filtrés et masterisés par `tools/sounds/build_sounds.py` ; sources et empreintes dans `CREDITS.md`, mention dans Paramètres → Voix & Vidéo → Sons | adapté à rcord : licence libre redistribuable avec le code source, sans compte ni générateur |

## 4. Sons des mini-jeux (sans équivalent Discord)

| # | Jeu | Déclencheurs | Marque |
| --- | --- | --- | --- |
| 4.1 | Communs | début de partie, victoire, défaite, égalité, podium, « à vous de jouer », tic des 4 dernières secondes, alerte de temps bas, arrivée dans le salon de partie | adapté à rcord |
| 4.2 | Échecs | coup, prise, roque, échec, promotion, coup illégal, prémouvement, proposition reçue, fin de partie | adapté à rcord : référence Chess.com et Lichess |
| 4.3 | Puissance 4 | survol de colonne pendant votre tour, jeton qui tombe, colonne pleine, ligne gagnante, fin de manche | adapté à rcord |
| 4.4 | Poker | distribution, carte retournée, parole, jetons, tapis, abandon, pot gagné, blindes qui montent, élimination | adapté à rcord |
| 4.5 | Dessin | choix du mot, indice révélé, « ça chauffe », trouvé par vous, trouvé par un autre, fin de manche, avis sur le dessin | adapté à rcord |
| 4.6 | Quiz | question, réponse verrouillée, bonne et mauvaise réponse, série, classement | adapté à rcord |
| 4.7 | Mots Codés | indice donné, carte marquée, agent allié, agent adverse, témoin, Assassin, fin du tour | adapté à rcord |
| 4.8 | Téléphone Arabe Dessiné | carnet passé, début d’étape, prêt, page d’album, réaction | adapté à rcord |
| 4.9 | Petit Bac | lettre tirée puis tamponnée, « Stop ! », contestation, vote, score de manche | adapté à rcord |

## 5. Badges de profil

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Rangée de badges sous le pseudo, nom au survol | silhouettes découpées sans fond ni hexagone depuis J55-HS-c, 22 px à côté du pseudo du popout et du profil complet, 32 px dans Paramètres → Profils → Badges ; nom au survol et au focus clavier | identique |
| 5.2 | Discord Staff | « Fondateur de l’instance » (premier compte humain de l’instance) et « Administrateur de l’instance » | adapté à rcord : auto-hébergement, l’équipe est celle de l’instance |
| 5.3 | Modérateur certifié (ancien programme) | « Modérateur du serveur » quand le profil est ouvert depuis un serveur où la personne peut exclure, bannir, mettre en sourdine ou gérer les messages | adapté à rcord : pas de programme global ; badge relatif au serveur affiché |
| 5.4 | Développeur actif / développeur de bot vérifié | « Développeur actif » (possède une application), identifiant `active_developer` conservé | identique |
| 5.5 | Bot officiel, balise « APP » | « Bot officiel de l’instance » et balise « APP » sur tous les bots (messages, membres, vocal, profils, intégrations) | identique |
| 5.6 | Soutien de la première heure | « Pionnier » : compte créé dans les 90 jours qui suivent le premier compte de l’instance ; le « pionnier/supporter » de la consigne est ce seul badge | adapté à rcord : pas d’abonnement ; l’ancienneté sur l’instance remplace le soutien payé |
| 5.7 | Ancienneté Nitro par paliers | ancienneté du compte : 3 mois bronze, 6 mois argent, 1 an or, 2 ans et plus platine ; `long_time_member` toujours émis à partir d’un an pour les anciens clients, l’interface ne l’affiche pas à côté du médaillon d’ancienneté | adapté à rcord : pas de Nitro, l’ancienneté du compte remplace l’abonnement |
| 5.8 | Aucun badge d’activité | heures de vocal, de diffusion et de mini-jeux : 1 h bronze, 10 h argent, 50 h or, 200 h platine ; le palier se lit aussi par 1 à 4 points sous le pictogramme (lecture sans les couleurs) | adapté à rcord : demande du jalon |
| 5.9 | Quêtes | victoires en mini-jeux, tirées des statistiques J54 des serveurs qui les gardent : 1, 10, 50, 200 victoires | adapté à rcord : les statistiques désactivées par un serveur ne comptent pas |
| 5.10 | Pas d’option pour masquer un badge | « Masquer mes badges d’activité aux autres » dans Paramètres → Profils → Badges (enregistré aussitôt, recherche « badges ») : masqués aux autres par le serveur, toujours visibles pour vous | adapté à rcord : confidentialité |
| 5.11 | Chasseur de bugs, HypeSquad, Partenaire, Quêtes, Orbes | aucun | non fait : programmes propres à Discord sans équivalent sur une instance auto-hébergée |

### Règles de comptage du temps

- Le temps est compté par le serveur seul, à partir de ses registres de vocal et d’Activités, jamais à partir d’un total envoyé par un client.
- Vocal : présence dans un salon vocal ou un appel avec au moins un autre humain, casque non coupé. Diffusion : partage d’écran en cours dans les mêmes conditions. Mini-jeux : siège de joueur connecté dans une partie en cours.
- Les bots, le compte système et les comptes supprimés ne cumulent rien. rcord n’a pas de salon AFK : la règle « avec au moins un autre humain » évite de cumuler seul.
- Écriture par lots à chaque point de contrôle (60 s par défaut) en une seule transaction ; jamais chaque seconde. Au redémarrage, le temps depuis le dernier point de contrôle est perdu (au plus 60 s).
- Comme les autres champs du profil complet, les badges sont relus à chaque ouverture du profil : un palier franchi ou un masquage apparaît à l’ouverture suivante.

## 6. Icônes et pastilles

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Jeu d’icônes vectorielles unique (trait arrondi) | grille 24×24, trait uniforme de 1,85 (2 en contraste élevé, jeton `--rcord-icon-stroke`), extrémités et jonctions arrondies, couleur par `currentColor` et variables des 6 thèmes ; les pictogrammes dessinés à part (dock, échiquier, réactions du Téléphone Arabe) passent par le même registre ou le même jeton | identique |
| 6.2 | État actif plein | variante bicolore (formes fermées remplies à 28 %) sur les boutons actifs du dock : caméra, partage d’écran, voix prioritaire, Watch Together, Activités ; variante pleine conservée (favoris, signets) | identique |
| 6.3 | Barre oblique des états coupés (micro, casque, caméra, diffusion) | barre oblique masquée qui découpe le pictogramme (micro, casque, caméra, notifications, visibilité, haut-parleur) ; « Arrêter le partage » (écran marqué d’une croix) et « Raccrocher » (combiné baissé) sont des actions et gardent leur forme, comme sur Discord | identique |
| 6.4 | Pastilles de présence distinguées par la forme | en ligne disque plein, inactif croissant, ne pas déranger disque barré, hors ligne et invisible anneau vide ; liste des membres, messages privés, carte de profil, profil complet, barre utilisateur, invitation au vocal | identique |
| 6.5 | Pastille téléphone pour une connexion mobile | aucune | non fait : le protocole ne transmet pas le type d’appareil de la session (reportée) |
| 6.6 | Pictogrammes émoji dans l’interface | remplacés par des icônes vectorielles (main levée, haut-parleur par défaut du soundboard, coche des permissions, flèches de réponse, lien externe, flèches de tri) ; les émojis des messages, réactions, statuts et sons restent des émojis | identique |
| 6.7 | Icônes des Activités | une icône par jeu (lanceur, en-tête de la scène, cartes de résultat), trophée (classement, vainqueurs), spectateur (compteur, bascule), règles (poker), robot IA (place du robot aux échecs et au Puissance 4, robots du salon de poker, Maître-Espion robot de Mots Codés), sablier (chrono de Mots Codés ; les autres jeux gardent l’horloge) et revanche (« Rejouer » et « Revanche » de chaque jeu) | adapté à rcord : jeux intégrés |
| 6.8 | Aperçus texte et notifications du système | les aperçus en texte seul partagés avec les notifications du système d’exploitation (pièce jointe, sondage, message chiffré) et les messages de remplacement du chiffrement de bout en bout gardent un caractère ; les figurines d’échecs et les couleurs du poker sont du contenu de jeu ; l’export d’archive est un format de fichier | adapté à rcord : une notification système n’affiche pas de SVG |

## 7. J55-HS-c : sons courts CC0 et badges en silhouettes

Lignes ajoutées par J55-HS-c, marquées après l’intégration. Durées mesurées sur les fichiers encodés (conteneur et décodage).

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Sons de micro, de casque et de push-to-talk de Discord : clics très brefs | 14 sons à 250 ms au plus (micro, casque, push-to-talk, message, mention, tic, temps bas, survol de colonne, marque de Mots Codés, vote du Petit Bac, réponse verrouillée) : de 38 à 143 ms | identique |
| 7.2 | Arrivée, départ, diffusion | 59 sons à 450 ms au plus (vocal, diffusion, interface, coups des jeux) | identique |
| 7.3 | Jingles de fin | 13 sons à 1,2 s au plus : victoire, défaite, égalité, podium, fin d’échecs, ligne et fin de manche du Puissance 4, pot gagné, élimination, classement du quiz, fin de manche du dessin, Assassin, score du Petit Bac | adapté à rcord : la classe 1,2 s couvre aussi les fins de manche, pas seulement victoire et défaite |
| 7.4 | Sonnerie d’appel douce en boucle | deux boucles de 2,6 s au plus, passe-bas à 4 et 5 kHz | identique |
| 7.5 | Sons propriétaires de Discord | enregistrements Kenney CC0 seulement ; Freesound (compte exigé), Mixkit, Zapsplat et tout générateur exclus ; packs « UI » et « Digital » écartés (fichier de licence sans le texte CC0), « Impact Sounds » absent d’OpenGameArt | adapté à rcord : redistribution libre avec le code source |
| 7.6 | Pas de mention de licence | « Sons : Kenney (kenney.nl), domaine public sous licence CC0 » dans Paramètres → Voix & Vidéo → Sons ; `CREDITS.md` (archives, SHA-256, fichier d’origine de chaque son) dans le code source | adapté à rcord : `CREDITS.md` n’est pas servi par HTTP, la route des sons n’accepte que WebM et M4A |
| 7.7 | Formats | chaque son en `.webm` Opus et `.m4a` AAC, contrôlés par `j55hsc.test.ts` (durées des conteneurs) et par le scénario (176 fichiers en 200, type MIME, `Cache-Control`) | identique |
| 7.8 | Badges découpés sur le profil | silhouettes sans hexagone, 22 px, contrastées sur les six thèmes | identique |
| 7.9 | Focus d’un badge | anneau au clavier seulement (`:focus-visible`), aucun anneau après un clic souris | identique |
