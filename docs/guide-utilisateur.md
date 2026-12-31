# Guide de l’utilisateur

Ce guide décrit l’interface web de rcord telle qu’elle existe dans le dépôt après le jalon J8 et la refonte de l’interface qui l’a suivi. Chaque libellé cité entre « » est celui de l’interface : le texte d’un bouton, ou, pour un bouton en icône, l’infobulle qui s’affiche au survol. L’interface n’existe qu’en français.

L’écran se lit de gauche à droite : le rail des serveurs, la colonne des salons (avec, en bas, le dock vocal et la barre du compte), la zone centrale (en-tête du salon, scène des diffusions, messages, composeur) et la colonne des membres.

rcord s’utilise de deux façons, sans rien installer d’autre : par un simple lien ouvert dans un navigateur récent (Chrome, Edge ou Firefox ; tous les essais automatisés ont été faits dans Chrome), ou par l’application de bureau Windows, qui affiche la même interface et se connecte au même serveur (section 18). L’application de bureau ajoute la zone de notification, les notifications de Windows, les raccourcis globaux pendant un appel et le démarrage avec Windows.

## 1. Se connecter

### Adresse du serveur

Ouverte par le lien du serveur (l’interface servie par rcord lui-même), la page affiche « Serveur : » suivi de sa propre adresse : il n’y a rien à saisir, et une adresse gardée d’une ancienne visite est ignorée. Dans l’application de bureau, l’écran de connexion demande le « Serveur », l’adresse HTTPS de l’instance (par exemple `https://pi.tailnet.ts.net`) ; depuis J15, une adresse en `http://` n’est acceptée que pour `localhost` et `127.0.0.1` : toute autre est refusée avec un message, et n’est pas mémorisée ; elle reste mémorisée sur le poste et se change dans les paramètres utilisateur, section « Serveur » (section 18). Pendant le développement (`npm run dev`), la valeur proposée est `http://127.0.0.1:8080`. L’interface interroge l’instance dès que l’adresse change pour savoir si les inscriptions sont ouvertes.

### Créer un compte

Depuis J49, l’écran est partagé en deux : à gauche l’instance (adresse du serveur, état « En ligne » ou « Injoignable », inscriptions « Ouvertes », « Sur invitation » ou « Fermées ») ; à droite le formulaire, avec les onglets « Connexion » et « Inscription » (flèches gauche et droite au clavier, ou le lien « Créer un compte » sous le bouton). Choisissez « Inscription », remplissez « Nom d’utilisateur » et « Mot de passe », puis « Créer mon compte ».

- Nom d’utilisateur : de 2 à 32 caractères, lettres, chiffres, `_`, `-` et `.` ; il doit être unique sur l’instance. Une erreur s’affiche sous le champ dès que vous le quittez.
- Mot de passe : de 12 à 128 caractères, ni parmi les plus courants, ni répétitif (suite, rangée du clavier), et pas votre nom d’utilisateur (s’il y figure, ajoutez au moins 6 autres lettres ou chiffres). Une jauge « Robustesse » (« Trop faible », « Correct », « Solide », « Excellent ») et quatre critères cochés en direct appliquent exactement les règles du serveur.
- Le bouton en forme d’œil dans le champ affiche ou masque le mot de passe ; « La touche Verr. Maj est activée. » s’affiche quand c’est le cas.

L’administrateur choisit le mode d’inscription :

| Mode | Ce que vous voyez |
| --- | --- |
| Ouvert | L’onglet « Inscription » suffit. |
| Sur invitation | Dans l’onglet « Inscription », un champ « Code d’invitation » apparaît sous les critères ; demandez un code à l’administrateur. Un code d’inscription n’est pas un code d’invitation à un serveur. |
| Fermé | Les onglets disparaissent : « Les inscriptions sont fermées sur ce serveur. » |

### Se connecter

« Se connecter » (ou Entrée) ouvre une session. La session dure 14 jours par défaut (réglage de l’administrateur) ; elle survit à un rechargement de la page. Les erreurs sont lues par les lecteurs d’écran sans interrompre la saisie, et s’effacent dès que vous corrigez un champ. Si le serveur ne répond pas, l’écran l’indique (« Injoignable », ou « Hors ligne » quand l’appareil a perdu le réseau) avec un bouton « Réessayer ».

Si la double authentification est activée sur le compte, l’étape « Vérification en deux étapes » remplace le formulaire et place le curseur dans « Code de vérification ». Saisissez ou collez les 6 chiffres de votre application (espaces et tirets collés sont ignorés), puis Entrée ou « Vérifier ». « Utiliser un code de secours » accepte l’un de vos codes de secours (un code de secours collé bascule tout seul dans ce mode) ; « Retour » revient au mot de passe sans le perdre. Un code de l’application ne sert qu’une fois : juste après l’activation, attendez le code suivant.

Dix tentatives de connexion manquées en cinq minutes bloquent ce nom d’utilisateur pendant le reste de la fenêtre, y compris pour son titulaire ; le blocage se lève seul. Un compte désactivé par l’administrateur est refusé après un mot de passe juste.

### Déconnexion et statut

Depuis J16, la barre utilisateur forme, avec le dock vocal quand vous êtes en appel, une seule carte flottante arrondie en bas de la colonne des salons. Elle affiche votre avatar (pastille de statut en bas à droite, anneau vert quand vous parlez), votre nom en gras et une ligne d’état (« En ligne », « Absent », « Ne pas déranger », « Invisible », « En vocal », ou « Connexion… » et « Hors ligne » quand le temps réel est coupé). À droite : le bouton du micro et son chevron, le bouton du casque et son chevron (section 10), puis l’engrenage « Paramètres utilisateur ». Un clic sur votre nom ouvre « Statut et préférences » : « Connecté en tant que … », le sélecteur « Statut », les notifications du navigateur (section 9) et « Déconnexion » ; « Déconnexion » figure aussi, en rouge, au bas de la barre latérale des paramètres, et « Administration » (administrateurs de l’instance seulement) y a sa propre entrée.

| Statut | Effet |
| --- | --- |
| En ligne | Visible des membres de vos serveurs et de vos amis. |
| Absent | Affiché tel quel aux autres. |
| Ne pas déranger | Coupe tous les sons et toutes les notifications ; les pastilles de non-lus restent. Depuis J22, vos amis proches passent encore (messages privés, mentions directes, appels), si l’exception est active (section 9). Le statut choisi est enregistré sur le serveur : il survit à un rechargement, à une reconnexion et à un redémarrage du serveur, comme « Absent » et « Invisible ». |
| Invisible | Vous apparaissez hors ligne aux autres tout en restant connecté. Ce que vous faites reste visible : l’indication « est en train d’écrire… » quand vous tapez un message, votre place dans un salon vocal, sur un tableau blanc ouvert ou dans une activité. |

### Statut personnalisé et activité (J26)

Cliquez sur votre avatar en bas à gauche : sous « Statut », la zone « Statut personnalisé » prend un emoji (champ libre ou l’un des emojis rapides), un texte de 128 caractères au plus et une durée : « Ne pas effacer », « 30 minutes », « 1 heure », « 4 heures » ou « Aujourd’hui » (jusqu’à minuit). « Définir » l’enregistre sur le serveur, « Effacer » le retire ; une fois l’échéance passée, le serveur l’efface de lui-même. Le statut s’affiche sous votre nom dans la barre utilisateur, sous votre nom dans la liste des membres et en haut de votre carte de profil. En « Invisible », personne ne le voit.

Dans l’application de bureau Windows, rcord peut aussi montrer ce que vous faites : « Joue à … » pour un jeu enregistré, « Écoute Spotify » (ou un autre lecteur) pour la musique en cours. La carte de profil affiche alors une carte d’activité : icône du jeu et temps écoulé, ou titre, artiste et barre de progression en direct pour la musique. Tout se règle dans Paramètres → Jeux & Applications :

- « Confidentialité de l’activité » : « Partager mon activité en cours » (coupé par défaut ; coupé, rien ne quitte votre PC), « Partager l’activité sur les serveurs » (les membres de vos serveurs et le bot officiel de l’instance la voient ; sinon seuls vos amis la voient), « Détecter les jeux enregistrés », « Détecter la musique et les vidéos en cours » et « Lecteurs pris en compte » (« Spotify uniquement » ou « Tous les lecteurs médias »), avec un aperçu de ce qui est détecté et de ce qui est envoyé. En « Invisible », aucune activité n’est envoyée.
- « Jeux enregistrés » : ajoutez un jeu par son nom et son exécutable (par exemple `eldenring.exe`), choisissez-le dans « Jeux courants… » ou dans « Lister les applications ouvertes ». Seuls ces jeux sont reconnus ; rcord compare la liste des processus de Windows toutes les 5 secondes, sans rien injecter dans le jeu et sans ouvrir de handle sur lui pendant ce scan périodique (seule « Lister les applications ouvertes », au clic, lit le chemin des programmes avec des droits de consultation restreints). Le comportement face à un anticheat réel n’a pas encore été essayé.
- « Session de jeu » : « Activer la Session de jeu automatique » applique, dès qu’un jeu enregistré démarre, les réglages cochés : « Ne pas déranger » (vos amis proches passent toujours ; rien ne change si vous êtes Invisible), le mini-overlay vocal pendant un appel, des effets sonores baissés (40 % par défaut) et, au choix, l’appuyer-pour-parler. À la fermeture du jeu, rcord rétablit exactement vos réglages d’avant, sauf ceux que vous avez changés vous-même pendant la partie. Si rcord est fermé pendant une partie, la restauration a lieu à son prochain démarrage.

## 2. Profil

Cliquez sur votre nom dans la liste des membres pour ouvrir votre carte, puis « Modifier mon profil » : « Nom affiché » (32 caractères), « Statut personnalisé », « Bio », « Adresse de l’avatar », « Adresse de la bannière ». La bannière n’est qu’une adresse d’image saisie.

L’avatar peut aussi être envoyé comme fichier : Paramètres utilisateur, section « Profils », « Choisir une image ». PNG, JPEG, GIF ou WebP de 8 Mio au plus, recadré au carré et réduit à 256 × 256 pixels ; « Retirer l’avatar » le supprime.

**Carte d’un autre membre (J20).** La carte a trois onglets : « Profil », « Serveurs en commun » et « Amis en commun » (un clic sur un serveur l’ouvre, un clic sur un ami ouvre sa carte). Sous « Profil », le champ « Note » garde un mémo de 256 caractères au plus, visible de vous seul ; il s’enregistre quand vous quittez le champ et figure dans l’export de vos données.

## 3. Serveurs et invitations

Le rail de gauche liste vos serveurs ; une pilule à gauche de l’icône marque le serveur ouvert. Le premier bouton (« Accueil : amis et messages privés ») ouvre l’accueil ; le bouton `+` (« Créer ou rejoindre un serveur ») ouvre deux formulaires :

- « Nom du serveur » puis « Créer » : le serveur reçoit un salon texte et un salon vocal ; vous en êtes propriétaire ;
- « Rejoindre un serveur » : collez un lien d’invitation complet (`https://pi.tailnet.ts.net/invite/0123456789abcdef`, avec ou sans `https://`, ou `rcord://invite/…`) ou le code seul, puis « Rejoindre ».

Depuis J16, l’en-tête de la colonne des salons est le nom du serveur suivi d’une flèche, avec à droite l’icône « Inviter sur le serveur ». Un clic sur le nom ouvre le menu du serveur, la flèche se retourne :

- « Inviter sur le serveur », « Paramètres du serveur », et, avec « Gérer les salons », « Créer un salon » et « Créer une catégorie » ;
- « Paramètres de notifications » (notifications du serveur, section 9) et « Paramètres de confidentialité » (section « Confidentialité & Messagerie » des paramètres utilisateur) ;
- « Modifier le profil par serveur » et la case « Masquer les salons muets » : cochée, elle cache les salons texte mis en sourdine de ce serveur, sauf celui qui est ouvert et ceux qui portent une mention non lue ; le choix est gardé dans le navigateur, serveur par serveur ;
- « Copier l’identifiant du serveur » (en mode développeur seulement, depuis J25) et, en rouge, « Quitter le serveur » (un second clic confirme ; absent pour le propriétaire).

Les paramètres du serveur s’ouvrent en plein écran : à gauche les sections (« Vue d’ensemble », « Rôles », « Emojis », « Soundboard », « Invitations », « Bannissements », « Journal d’audit », « Signalements », « Mon profil de serveur », puis en rouge « Supprimer le serveur » ou, pour un membre, « Quitter le serveur »), à droite la section choisie, sous une barre qui porte son titre et un bouton rond de fermeture (Échap ferme aussi).

Sections « Vue d’ensemble », « Invitations » et « Supprimer le serveur » :

- « Nom du serveur » et « Adresse de l’icône » (une adresse d’image, pas un fichier) demandent la permission « Gérer le serveur » ;
- « Invitations » : « Utilisations maximales » (vide = illimitées), « Expiration » (« Jamais », « 30 minutes », « 1 heure », « 1 jour », « 7 jours »), « Créer une invitation », liste des invitations encore utilisables avec « Révoquer ». Sans « Gérer le serveur », vous ne voyez et ne révoquez que les vôtres ;
- propriétaire : « Propriété » (« Transférer la propriété » à un membre, puis confirmation ; vous redevenez simple membre) et « Supprimer le serveur » (saisir le nom du serveur, puis « Supprimer définitivement » : salons, messages, fichiers, rôles et invitations disparaissent) ;
- autres membres : « Quitter le serveur ». Le propriétaire ne peut pas quitter son serveur : il le transfère ou le supprime.

Les sections « Bannissements », « Journal d’audit » et « Signalements » n’apparaissent qu’aux membres qui en ont le droit (section 13).

### Inviter des amis (J17)

« Inviter sur le serveur » (icône de l’en-tête ou menu du serveur) et l’icône « Inviter » d’un salon ouvrent la fenêtre « Inviter des amis sur <Serveur> » :

- en haut, « Rechercher des amis » filtre la liste de vos amis et de vos conversations privées (sans tenir compte des majuscules ni des accents). Vos amis déjà membres du serveur et les personnes que vous avez bloquées n’y figurent pas. « Inviter » envoie aussitôt le lien dans la conversation privée (créée au besoin) et devient « Envoyé » ;
- en bas, « Ou envoyez un lien d’invitation à un ami » : le lien complet, par exemple `https://pi.tailnet.ts.net/invite/0123456789abcdef`, et « Copier », qui affiche « Copié » un instant. Si le navigateur refuse la copie, le lien est sélectionné : utilisez Ctrl+C ;
- « Modifier le lien d’invitation » : « Expire après » (30 minutes, 1 heure, 6 heures, 12 heures, 1 jour, 7 jours, Jamais) et « Nombre maximum d’utilisations » (Illimité, 1, 5, 10, 25, 50, 100), puis « Générer un nouveau lien ». L’ancien lien reste valable jusqu’à son échéance ; révoquez-le dans les paramètres du serveur, section « Invitations », s’il ne doit plus servir.

Par défaut le lien expire dans 7 jours, sans limite d’utilisations. Rouvrir la fenêtre redonne le même lien tant qu’il lui reste plus de la moitié de sa durée : aucun lien n’est créé pour rien.

Un lien d’invitation ouvert dans un navigateur affiche une carte : icône et bannière du serveur, « Vous avez été invité à rejoindre » suivi du nom, « Invitation de » suivi du nom de qui vous invite, puis « X en ligne » et « Y membres ». Connecté, cliquez sur « Accepter l’invitation » (ou « Non merci »). Déconnecté, cliquez sur « Se connecter / Créer un compte pour rejoindre » : l’écran de connexion s’affiche, et dès que vous êtes connecté ou inscrit, vous arrivez sur le serveur. Un lien inconnu, expiré ou épuisé affiche « Invitation invalide ou expirée ». Qui détient le lien voit le nom du serveur, ses images et ces deux compteurs sans avoir de compte : ne le publiez pas.

Dans un salon ou une conversation privée, un message qui contient un lien d’invitation vers votre serveur (ou `rcord://invite/<code>`) affiche sous le texte une carte : icône, nom, compteurs, et un bouton vert « Rejoindre » qui vous fait entrer et ouvre le serveur. Si vous en êtes déjà membre, le bouton, gris, dit « Rejoint » et ouvre le serveur. Un lien qui ne marche plus affiche « Invitation invalide / expirée ». Trois cartes au plus par message ; un lien placé dans du code ou sous un spoiler n’en affiche pas.

### Candidatures (J64a)

Un serveur peut demander une candidature au lieu d’ouvrir sa porte à toute personne qui a une invitation. Le bouton de l’invitation, de la carte dans un message ou de la page « Découvrir » dit alors « Postuler » et ouvre un court formulaire. Avant l’envoi, il vous dit qui lira vos réponses et combien de temps elles seront gardées.

- En attendant la réponse, vous n’êtes pas membre : vous ne voyez ni salon, ni membre, ni message de ce serveur. Vous pouvez retirer votre candidature à tout moment, ce qui efface vos réponses.
- « Découvrir », « Mes candidatures » liste vos candidatures, leur état et le motif d’un refus. Un message de rcord vous prévient de la réponse. Vous ne saurez pas qui a accepté ou refusé.
- Après un refus, vous pouvez postuler de nouveau au bout de 24 heures. Sans réponse, une candidature expire après 30 jours.
- L’équipe peut vous écrire avant de répondre : son message porte la mention « À propos de votre candidature » et suit vos réglages de messages privés.

Pour l’équipe : Paramètres du serveur, « Accès » (permission « Gérer le serveur »), « Sur candidature », puis jusqu’à 5 questions (texte court, paragraphe ou choix) ; « Partir d’un exemple » en propose trois, à modifier avant d’enregistrer. La section « Candidatures », ouverte aussi à qui peut « Expulser des membres », sert à approuver, refuser avec un motif facultatif, ou contacter. Quand une candidature attend, une ligne en haut de la liste des salons le dit à l’équipe. Le règlement et l’accueil viennent toujours après l’approbation. Les robots s’ajoutent comme avant.

### Adresse personnalisée (J64a)

Paramètres du serveur, « Accès », « Adresse personnalisée » : choisissez la fin de l’adresse (`https://pi.tailnet.ts.net/invite/mon-serveur`), de 3 à 32 lettres sans accent, chiffres ou tirets. Elle fonctionne comme une invitation sans limite d’utilisation. « Couper l’adresse » la ferme aussitôt ; votre serveur peut la reprendre pendant 30 jours, personne d’autre. Il garde 5 anciennes adresses au plus : au-delà, reprenez-en une ou attendez la date affichée. Toute personne qui connaît l’adresse voit le nom, les images et les compteurs du serveur.

### Soutenir un serveur (J64b)

Le menu du serveur (clic sur son nom), « Soutenir le serveur » : vous avez 2 soutiens gratuits à placer sur les serveurs de votre choix. Ils ouvrent des emplacements d’emojis, d’autocollants et de sons. Un soutien retiré se remet sur le même serveur quand vous voulez ; pour aller ailleurs, il attend 7 jours après sa pose. Si le serveur perd un palier, rien n’est supprimé. Votre profil porte un badge « Soutient ce serveur », visible seulement depuis ce serveur ; vous pouvez le masquer dans les réglages de votre profil.

### Salons publics sur le web (J64b)

Un salon marqué « Public sur le web », dans son en-tête et au-dessus du champ de saisie, a une page que tout le monde peut lire sans compte.

- Vous y paraissez sous le nom « Membre », sans avatar. « Choisir mon nom » permet de montrer votre nom sur les pages de ce serveur, et de revenir en arrière quand vous voulez. Le compte d’un enfant ou d’un adolescent protégé par l’Espace Famille paraît toujours sous « Membre ».
- Ce que vous écrivez est publié tel quel : si vous écrivez votre nom ou une adresse dans le message, tout le monde les lira.
- Seul ce que vous écrivez avec la marque sous les yeux est publié. Un message écrit hors ligne avant l’ouverture du salon, puis envoyé après, reste dans le salon.
- Si vous quittez le serveur, vos messages quittent la page. Ils y reviennent si vous revenez.
- Un nom écrit avec `@` devient « @Membre » sur la page, sauf si cette personne a choisi de montrer son nom.
- Vos messages d’avant l’ouverture, vos réactions, les fils et vos messages à durée limitée n’y paraissent jamais. Un message supprimé quitte la page aussitôt ; un moteur de recherche peut en garder une copie un temps.

Pour l’équipe : Paramètres du serveur, « Pages publiques » (permission « Gérer le serveur »). Permettez d’abord les pages sur le serveur, puis ouvrez chaque salon voulu. Seul un salon textuel visible par tout le monde, sans limite d’âge, peut être ouvert. Le rendre privé ou réservé aux adultes le ferme ; il faut ensuite le rouvrir à la main, et la page repart de zéro. Le règlement, l’accueil et la candidature du serveur ne protègent pas cette page ; le nom et le sujet du salon y paraissent dès l’ouverture.

### Statistiques du serveur (J65a)

Un serveur peut compter son activité. Ce qui vous concerne en tant que membre :

- **Pour savoir si votre serveur compte** : menu du serveur, « Paramètres du serveur », « Vue d’ensemble ». La ligne « Ce serveur compte son activité : des nombres, jamais de noms » y est écrite, avec la durée de conservation. Elle est lue quand vous ouvrez cette page : si elle n’y est pas, le serveur ne comptait pas à ce moment-là. Aucun message ne vous prévient quand le comptage commence.
- Ces statistiques sont éteintes tant qu’une personne qui gère le serveur ne les a pas lancées. Elles comptent les arrivées, les départs, les messages par salon et par heure, et le temps passé en vocal. **Ce sont des nombres : votre nom n’y est jamais, ni la liste de ce que vous avez fait.** Le nombre de personnes qui ont écrit ou rejoint un vocal s’affiche « moins de 5 », « 5 ou plus », « 10 ou plus »… ; les arrivées par une même invitation, « moins de 5 » sous ce seuil. Votre salon vocal temporaire, qui porte votre nom, n’y paraît jamais à part.
- Sur un très petit serveur, un total peut quand même se deviner : si vous êtes seul à écrire dans un salon, le nombre de messages de ce salon est le vôtre. Supprimer un message ne change pas les nombres déjà relevés.
- Vos messages privés et vos conversations secrètes ne sont jamais comptés.
- Si vous arrivez par une invitation, le code utilisé est gardé jusqu’à la fin du septième jour qui suit votre arrivée, pour savoir combien d’arrivants restent. Il est oublié dès que vous partez. Aucun écran ne le montre à l’équipe ; il figure dans votre export de données.
- Les chiffres sont gardés de 30 à 365 jours, au choix du serveur.

Pour l’équipe : Paramètres du serveur, « Statistiques » (permission « Gérer le serveur » ou « Voir le journal d’audit »).

- « Commencer à compter » : le comptage part de ce moment, rien d’avant n’est repris. Chaque membre peut lire dans « Vue d’ensemble » que le serveur compte ; pensez aussi à prévenir vos membres.
- « 7 jours », « 30 jours », « 90 jours » : courbes des membres, des arrivées et départs, des messages et du vocal. Passez la souris sur une courbe, ou atteignez-la avec la touche Tab puis les flèches, pour lire un jour. « Voir les chiffres jour par jour » ouvre un tableau.
- Les jours sont ceux d’UTC : en France, un jour commence à 1 h, ou 2 h l’été. Seule la carte de la semaine est à votre heure. Les chiffres sont relevés toutes les 5 minutes.
- « Encore là après 7 jours » : parmi les personnes arrivées, celles qui sont toujours membres sept jours plus tard. Qui part puis revient compte comme une nouvelle arrivée.
- « Autres salons » réunit les salons supprimés, les salons vocaux temporaires et ceux que vous ne pouvez pas lire. Les codes d’invitation ne sont montrés qu’aux personnes qui gèrent le serveur.
- « Exporter en CSV » enregistre un fichier lisible par un tableur, avec les mêmes chiffres que votre écran.
- « Durée de conservation » : 30, 90, 180 ou 365 jours. Raccourcir efface les jours plus anciens, après confirmation.
- « Arrêter le comptage » efface toutes les statistiques du serveur, sans retour possible.

### AutoMod par l’IA (J65b)

Un serveur peut faire lire ses messages par une IA pour repérer ce que son équipe ne veut pas. Ce qui vous concerne en tant que membre :

- C’est éteint par défaut. Quand une règle est active, *Paramètres du serveur*, « Vue d’ensemble », vous dit qu’une IA lit, dans quels salons parmi ceux que vous voyez, et **si les messages restent sur l’instance ou partent vers un service extérieur**. « En pause » veut dire que l’IA transmettrait à un service extérieur et que l’administrateur de l’instance ne l’a pas encore accepté : rien ne lui est envoyé en attendant, ni par l’AutoMod, ni par les résumés, ni par `/ask`.
- **Vos messages privés, de groupe et secrets ne sont jamais lus par l’AutoMod**, ni vos fichiers et vos images. Seule la question que vous posez vous-même à Nex avec `/ask`, même en message privé, part à l’IA de l’instance. Le nom de l’auteur n’est pas envoyé, mais un nom écrit dans le message part avec lui.
- Un message peut attendre jusqu’à 2 secondes avant de paraître, être refusé, ou disparaître après coup. « Message non publié » veut dire que l’IA ne répond pas : votre texte reste dans la zone de saisie, réessayez. Un message retiré après coup disparaît sans avertissement ; une publication de forum dont le premier message est retiré change de titre, et se ferme si personne n’y a répondu.
- L’IA se trompe parfois. Si un de vos messages a été retiré à tort, parlez-en à l’équipe du serveur.

Pour l’équipe : Paramètres du serveur, « Sécurité & AutoMod », partie « AutoMod par l’IA de l’instance » (permission « Gérer le serveur »).

- « Nouvelle règle lue par l’IA » : donnez un nom, décrivez en 400 caractères au plus ce que l’IA doit repérer et ce qui reste permis, ou partez d’un modèle. Choisissez la suite : prévenir l’équipe, supprimer et prévenir, ou bloquer avant la publication. Trois règles au plus par serveur.
- « Certitude demandée à l’IA » : de 70 à 95 %, 85 % au départ. Plus haut, elle signale moins et se trompe moins.
- La règle est créée éteinte. « Essayer » demande un verdict sur un texte, sans rien publier ; « Activer » la met en marche ; « Éteindre » l’arrête tout de suite.
- Si le moteur transmet à un service extérieur, l’activation demande votre accord. Prévenez vos membres avant.
- « Bloquer aussi quand l’IA ne répond pas » : décoché, un message que l’IA n’a pas eu le temps de lire est publié. Une personne peut y arriver exprès, avec un très long texte ou beaucoup de messages à la suite. Coché, ces messages sont refusés.
- Sous chaque règle : messages lus, signalés, sans réponse, et l’attente avant publication. Ces nombres repartent de zéro quand l’instance redémarre.
- Une alerte montre l’extrait, la raison donnée par l’IA et sa certitude. « Aller au message » y mène s’il existe encore ; « Noter un faux positif » (permission « Gérer les messages ») sert à régler vos règles : le message n’est pas rétabli.

### Couleurs de rôles (J64b)

Paramètres du serveur, « Rôles », « Style de la couleur » : couleur unie, dégradé entre deux couleurs ou holographique. Le reflet bouge seulement sous le pointeur ; il reste immobile quand les animations sont réduites et devient une couleur unie en contraste élevé. Dans un serveur, la couleur du rôle passe devant celle de votre style de pseudo ; votre police reste.

### Guide du serveur (J64a)

Quand l’équipe l’a préparé, « Guide du serveur » apparaît tout en haut de la liste des salons : un mot de bienvenue, 3 à 5 premières étapes, des pages à lire et les salons à connaître. Une étape se coche toute seule dès qu’elle est faite, sur tous vos appareils. Une fois tout terminé, « Masquer le guide » le retire de la liste ; le menu du serveur (clic sur son nom) le rouvre.

Pour l’équipe : Paramètres du serveur, « Guide du serveur ». Changer de page dans les paramètres garde ce que vous n’avez pas encore enregistré, jusqu’à la fermeture de la fenêtre. « Aperçu » montre ce que verra une personne qui vient d’arriver. Chacun ne voit dans le guide que les salons qui lui sont ouverts, et que les étapes qu’il peut faire : les paramètres signalent un salon vide, fermé aux nouveaux ou en lecture seule.

### Événements du serveur (J20)

Depuis J28, « Intéressé » sur un événement qui commence dans plus de 15 minutes programme un rappel 15 minutes avant le début (« Rappel 15 min avant le début » sur la carte) : une notification « Événement bientôt » avec « Rejoindre le vocal » s’affiche dans rcord, doublée d’une notification système quand la fenêtre n’a pas le focus. Retirer son intérêt ou annuler l’événement supprime le rappel ; un changement d’heure le déplace.

Avec la permission « Gérer le serveur », le menu du serveur propose « Créer un événement » : nom, description, salon vocal facultatif, début et fin facultative. Tant qu’un événement est prévu ou en cours, un bandeau « N événement(s) » s’affiche en haut de la colonne des salons ; il ouvre la liste. Chacun peut y cocher « Intéressé » (le nombre d’intéressés est visible de tous). Un événement passe « En cours » à l’heure dite, ou quand un gestionnaire clique sur « Démarrer » ; s’il a un salon vocal, « Rejoindre le vocal » y fait entrer d’un clic. Il se termine à sa fin prévue, par « Terminer », ou 24 heures après son début s’il n’a pas de fin. « Annuler l’événement » et « Supprimer » sont réservés aux gestionnaires. Il n’y a ni rappel, ni notification au démarrage.

## 4. Salons et catégories

Un serveur contient des salons textuels (icône `#`), des salons vocaux (icône de haut-parleur) et des catégories qui les regroupent. Avec la permission « Gérer les salons », le `+` d’un en-tête de section (« Créer un salon ») ouvre la fenêtre « Nouveau salon » : « Type » « Textuel », « Vocal » ou « Catégorie », « Nom », « Catégorie » de rattachement (le `+` d’une catégorie la choisit d’avance), puis « Créer le salon » ou « Créer la catégorie ».

Au survol d’un salon (ou quand il a le focus au clavier) apparaissent deux icônes : « Inviter » (ouvre la fenêtre « Inviter des amis », voir la section 3 : l’invitation vaut pour tout le serveur) et, avec « Gérer les salons », « Modifier le salon ». Un petit cadenas sur l’icône d’un salon signale un salon privé : le rôle de base s’y voit refuser « Voir les salons ». L’icône « Modifier » d’un salon ou d’une catégorie permet de le renommer, de le ranger dans une catégorie (« Aucune » pour l’en sortir), de le déplacer par « Monter » et « Descendre » (pas de glisser-déposer), et de le supprimer (« Supprimer », puis un second clic pour confirmer). Supprimer un salon supprime définitivement ses messages et ses fichiers ; supprimer une catégorie garde ses salons, sans catégorie.

### Sujet, mode lent et limite vocale (J19)

Avec « Gérer les salons », la fenêtre « Modifier le salon » s’ouvre par un clic droit sur le salon (« Modifier le salon »), ou par le bouton aux curseurs de l’éditeur du salon. Elle règle :

- le **nom** ;
- pour un salon textuel, le **sujet du salon** (1 024 caractères au plus, avec un compteur) et le **mode lent** (« Désactivé », puis de 5 secondes à 6 heures) ;
- pour un salon vocal, la **limite d’utilisateurs** (curseur de 0 à 99 ; 0 affiche « Illimité »).

Le sujet s’affiche dans l’en-tête du salon, à droite de son nom, coupé s’il est long : un clic l’ouvre en entier. Le sujet d’un salon privé n’est envoyé qu’aux membres qui voient ce salon.

Quand le mode lent est actif, une ligne sous le composeur l’annonce (« Mode lent activé : un message toutes les 5 s. »). Après chaque envoi, elle devient un compte à rebours (« Mode lent : prochain message dans 0:04 ») ; tant qu’il tourne, Entrée n’envoie rien et votre texte reste dans le composeur. Les membres qui peuvent gérer les salons ou les messages n’y sont pas soumis, et la ligne le leur dit. Le délai est tenu par le serveur : un autre appareil ou un rechargement ne le contourne pas.

Un salon vocal limité affiche son occupation à droite de son nom, par exemple `2/5`, en rouge quand il est plein. Rejoindre un salon plein échoue avec « Ce salon vocal est plein » ; les membres qui peuvent déplacer des membres entrent quand même, et personne n’est sorti quand on abaisse la limite.

### Salons 18+ (J63b)

Dans « Modifier le salon », l’interrupteur « Salon 18+ » réserve un salon aux adultes (tous les types, sauf une catégorie). Le changement vaut tout de suite, sans déconnecter personne, et s’inscrit au journal d’audit. Une icône d’avertissement le signale dans la liste.

- À la première ouverture, rcord demande « J’ai 18 ans ou plus » ou « Revenir ». Il ne vérifie pas votre âge et ne garde que votre réponse, jamais une date de naissance.
- Sans réponse, le salon reste dans la liste, mais le serveur ne vous envoie rien de son contenu : messages, fils, fichiers, recherche, messages épinglés, mentions, notifications, appel.
- La réponse vaut pour tous vos appareils. « Paramètres », « Confidentialité », « Salons 18+ », « Retirer ma réponse » referme tout de suite ces salons partout.
- Un compte protégé ne voit aucun salon 18+, même s’il possède le serveur : ni dans la liste, ni dans le journal d’audit, ni dans le modèle qu’il exporte.
- Un robot n’a pas d’âge : il lit ces salons selon ses permissions.

### Menus du clic droit (J19)

Un clic droit (ou un appui long sur un écran tactile, ou la touche Menu) ouvre un menu propre à ce qui est visé. Le menu reste dans la fenêtre, se parcourt aux flèches haut et bas, s’active par Entrée ; flèche droite ouvre un sous-menu, flèche gauche le referme, Échap ferme le menu. Une action irréversible demande un second clic (« Confirmer : … »). Maj + clic droit, ou un clic droit sur un lien, une image d’un message ou un texte sélectionné, garde le menu du navigateur.

| Sur | Entrées |
| --- | --- |
| un membre (liste des membres, auteur d’un message, participant vocal) | « Profil », « Envoyer un message », « Appeler », le curseur « Volume de l’utilisateur » (0 à 200 %), « Rendre muet localement », « Changer le pseudo » (sur soi), puis selon vos droits « Muet serveur », « Sourdine serveur », « Déconnecter », « Exclure » (de 60 secondes à 1 semaine) ou « Lever l’exclusion », « Expulser », « Bannir », enfin « Copier l’identifiant » (mode développeur) |
| un salon ou une catégorie | « Marquer comme lu », « Inviter des gens », « Mettre en sourdine » (15 minutes à « Jusqu’à réactivation ») ou « Réactiver les notifications », « Modifier le salon », « Permissions », « Copier l’identifiant » (mode développeur), « Supprimer le salon » |
| un message | « Répondre », « Ajouter une réaction » (six emojis), « Modifier » (le vôtre), « Épingler » ou « Désépingler », « Enregistrer », « Copier le texte », « Copier le lien du message », « Copier l’identifiant » (mode développeur), « Sélectionner des messages », « Signaler », « Supprimer » |
| un serveur (rail de gauche) | « Marquer comme lu » (tous les salons que vous voyez, en une fois), « Inviter sur le serveur », « Paramètres de notifications », « Paramètres du serveur », « Modifier le profil par serveur », « Copier l’identifiant » (mode développeur), « Quitter le serveur » |

Chaque menu ne montre que ce que vous avez le droit de faire. « Rendre muet localement » et le volume ne concernent que votre appareil ; « Expulser » et « Bannir » depuis le menu n’enregistrent pas de motif (la carte de profil permet d’en donner un).

### Liens de messages (J19)

« Copier le lien du message » copie une adresse de la forme `https://votre-serveur/channels/<serveur>/<salon>/<message>` (`/channels/@me/<conversation>/<message>` pour un message privé). Ouverte dans un navigateur ou collée dans un message puis cliquée, elle mène au bon serveur et au bon salon, charge les messages autour de celui qui est visé et le met en surbrillance ; il faut être connecté et avoir accès au salon, sinon un message d’erreur l’explique. On peut aussi coller un lien dans la palette (Ctrl+K) : « Aller au message lié ».

## 5. Rôles et permissions

L’éditeur de rôles (section « Rôles » des paramètres du serveur depuis J16) liste les rôles, dont le rôle de base de tous les membres (badge « base »), dont seules les permissions se règlent. « + Nouveau rôle » : « Nom », « Couleur » (vingt pastilles, la pastille grise « Couleur par défaut », qui laisse le pseudo sans couleur, et le sélecteur de couleur personnalisée ; depuis J21, la couleur choisie est bien enregistrée, le noir compris), « Position hiérarchique », « Afficher les membres de ce rôle séparément », puis les cases de « Permissions » et « Membres ayant ce rôle » pour l’attribuer. Il faut « Gérer le serveur ». On ne gère que les rôles et les membres placés sous son propre rôle le plus haut ; le propriétaire échappe à cette règle.

Permissions disponibles : « Administrateur », « Gérer le serveur », « Gérer les salons », « Gérer les messages », « Expulser des membres », « Bannir des membres », « Exclure temporairement », « Voir le journal d’audit », « Voir les salons », « Envoyer des messages », « Joindre des fichiers », « Ajouter des réactions », « Mentionner @everyone et @here », « Se connecter en vocal », « Parler », « Partager son écran », « Rendre muet », « Mettre en sourdine », « Déplacer des membres ».

« Mentionner @everyone et @here » et « Partager son écran » ne sont pas données au rôle de base : sans un rôle ou un réglage de salon qui les accorde, seuls le propriétaire et les administrateurs du serveur peuvent mentionner tout le monde ou diffuser de la vidéo.

Le bouton « Permissions » d’un salon (sous son icône « Modifier », ou par un clic droit sur le salon) ouvre ses réglages propres : pour chaque rôle ou membre, chaque permission de salon vaut « Hériter », « Autoriser » ou « Refuser ».

Depuis J19, les salons d’une catégorie héritent des réglages de la catégorie : rendre une catégorie privée rend privés tous ses salons, sauf ceux qui s’en écartent par un réglage propre. Dans un salon, « Hériter » reprend donc le réglage de la catégorie, puis celui du serveur ; un réglage propre ne remplace que les permissions qu’il autorise ou refuse, pour le rôle ou le membre visé. En tête de l’éditeur, un bandeau indique « Synchronisé avec la catégorie … » quand le salon n’a aucun réglage propre, sinon « Non synchronisé avec la catégorie … » avec le bouton « Synchroniser », qui supprime les réglages propres du salon. Un rôle réglé seulement par la catégorie porte le badge « hérité ».

**Gérer le serveur sans voir tous ses salons.** Avec « Gérer le serveur », un flux, une automatisation ou une règle AutoMod qui vise un salon caché affiche « Salon hors de votre vue ». Vous pouvez l’enregistrer, le couper ou le supprimer : son salon reste celui qui avait été choisi. Une automatisation de ce genre garde aussi son déclencheur et ses actions. Une automatisation par mot-clé réglée sur tous les salons n’écoute que ceux que voit la personne qui l’a enregistrée. Vous ne pouvez viser qu’un salon que vous voyez, et le modèle de serveur que vous exportez ne contient que ces salons-là.

**Supprimer beaucoup d’éléments d’affilée.** Dans un serveur, chaque personne peut supprimer 20 salons, rôles ou webhooks d’affilée, puis un toutes les 2 secondes. Au-delà, rcord dit dans combien de secondes réessayer, et rien n’est supprimé. Supprimer une catégorie compte pour un et garde ses salons.

**Rôles mentionnables (J20).** Dans la fiche d’un rôle, « Autoriser tout le monde à @mentionner ce rôle » est coché par défaut. Décoché, seuls les membres qui ont « Mentionner @everyone » peuvent mentionner le rôle : pour les autres, `@Nom` reste du texte et personne n’est notifié.

## 6. Messages

### Écrire

Le composeur en bas du salon envoie avec Entrée ; Maj+Entrée va à la ligne. Un message fait 4 000 caractères au plus ; un compte peut envoyer 20 messages par 10 secondes.

| Mise en forme | Syntaxe |
| --- | --- |
| Gras | `**texte**` |
| Italique | `*texte*` ou `_texte_` |
| Souligné | `__texte__` |
| Barré | `~~texte~~` |
| Contenu masqué (cliquer pour l’afficher) | `\|\|texte\|\|` |
| Code en ligne | `` `code` `` |
| Bloc de code | trois accents graves, la langue facultative, le code, puis trois accents graves |
| Citation | `> ` en début de ligne |
| Lien | adresse `http://` ou `https://` |

Aucun HTML n’est interprété. Un lien affiche une carte avec l’hôte et le chemin, ou l’image elle-même quand l’adresse finit par une extension d’image : le serveur ne va pas chercher la page.

### Mentions

`@` propose les membres et les rôles (Flèches puis Entrée ou Tab), plus `@everyone` (« Notifier tous les membres du salon ») et `@here` (« Notifier les membres connectés »). `#` propose les salons. Le serveur résout les mentions : une mention devient une pastille au nom et à la couleur du rôle, et elle reste juste si la personne change de nom. `@everyone` et `@here` exigent la permission « Mentionner @everyone et @here ».

Pour écrire une mention sans prévenir personne, placez une barre oblique inverse devant : `\@everyone`, `\@here`, `\@nom` ou `\<@identifiant>` s’affichent tels quels et ne notifient personne (depuis J58-fix-a, le serveur suit exactement ce que montre l’écran). Une mention écrite dans du code, dans une adresse web ou dans le texte d’un lien masqué ne notifie pas non plus.

### Agir sur un message

Survolez un message pour afficher sa barre d’actions en icônes :

| Icône | Action | Qui |
| --- | --- | --- |
| « Réagir » | Réagir avec un emoji ; « Voir qui a réagi » sur une réaction | « Ajouter des réactions » |
| « Répondre » | Répondre, avec l’aperçu du message cité | tout membre qui peut écrire |
| « Épingler » / « Désépingler » | Épingler ou désépingler | « Gérer les messages » ; dans un message privé, chaque participant |
| « Sélectionner des messages » | Suppression groupée, voir plus bas | « Gérer les messages », salons de serveur |
| « Modifier » | Modifier (Entrée pour enregistrer, Échap pour annuler) | l’auteur |
| « Supprimer » | Supprimer, après un second clic (« Cliquer à nouveau pour confirmer ») | l’auteur ou « Gérer les messages » |
| « Signaler » | Signaler aux modérateurs | tout membre |

Le composeur vide, Flèche haut passe votre dernier message du salon en modification. L’icône « Messages épinglés », en tête du salon, ouvre le volet des messages épinglés avec « Aller au message ».

Supprimer un message supprime aussi ses fichiers.

**Suppression groupée.** Avec la permission « Gérer les messages » dans un salon de serveur, le bouton « Sélectionner des messages » de la barre d’actions d’un message ouvre le mode sélection : chaque message reçoit une case à cocher, une barre indique « N messages sélectionnés », et « Supprimer la sélection » demande une confirmation avant de supprimer de 2 à 100 messages d’un coup (au-delà de 100, les cases restantes sont désactivées). « Annuler » ou `Échap` quitte le mode sans rien supprimer. La sélection n’existe pas dans les messages privés.

### Non-lus

Un point marque un salon non lu, un compteur rouge les mentions, sur les salons, les serveurs et les messages privés. Un clic droit sur un salon ou sur un serveur propose « Marquer comme lu » (J19). Dans le salon, « Nouveaux messages » sépare ce que vous n’aviez pas lu. Le salon est acquitté quand vous arrivez en bas de la conversation, par « Marquer comme lu », ou par Échap quand aucune fenêtre n’est ouverte. « Charger les messages précédents » remonte l’historique. L’indicateur « … est en train d’écrire » s’affiche sous la conversation.

### Recherche

Le champ « Rechercher dans le serveur », dans l’en-tête du salon (Ctrl+F y place le curseur), cherche dans les salons du serveur que vous pouvez voir. Chaque mot est cherché comme début de mot et tous les mots doivent être présents. Les résultats se trient par « Pertinence » ou « Plus récents » ; « Afficher plus de résultats » continue ; « Aller au message » ouvre le salon autour du message, le met en surbrillance et laisse charger la suite. Un compte peut lancer 30 recherches par 10 secondes.

**Filtres (J20).** Dès que le champ a le curseur, il propose cinq options : `de:` (un membre), `dans:` (un salon), `contient:` (lien, fichier, image ou intégration), `avant:` et `après:` (une date : « aujourd'hui », « hier », `AAAA-MM-JJ` ou `JJ/MM/AAAA`). Tapez le début d’une option puis Tab, ou choisissez-la aux flèches et Entrée ; les valeurs possibles s’affichent ensuite, et celle que vous retenez devient une pastille dans le champ. Un jeton tapé en entier (`contient:image` puis Espace) devient aussi une pastille. Le × d’une pastille la retire, Retour arrière dans un champ vide retire la dernière. Les filtres se combinent entre eux et avec des mots ; une recherche peut ne comporter que des filtres, elle est alors triée du plus récent au plus ancien. Dans la recherche des messages privés (Ctrl+F dans une conversation ou sur l’accueil), les mêmes jetons se tapent dans le champ, sans liste de suggestions ; `dans:` n’y existe pas.

### Fils de discussion (J20)

Depuis J28, le panneau du fil a la zone de saisie complète (mentions, emojis, pièces jointes avec la case « Spoiler ») et les réponses y prennent des réactions, comme dans le salon.

Un fil regroupe les réponses à un message sans encombrer le salon. Clic droit sur un message, « Créer un fil » : le panneau de droite propose un nom (repris du message), puis « Créer le fil ». Le message porte ensuite un bouton avec le nom du fil et « N réponses », qui rouvre le panneau ; le bouton « Fils de discussion » de l’en-tête du salon liste tous les fils, actifs puis archivés. Dans le panneau, on lit les réponses, on écrit (Entrée envoie, Maj+Entrée va à la ligne) et on supprime ses propres réponses. Le créateur du fil et les membres qui ont « Gérer les salons » peuvent le renommer et l’archiver ; un fil archivé se lit encore mais n’accepte plus de réponse tant qu’il n’est pas rouvert. Les réponses d’un fil n’apparaissent pas dans le salon, ne le marquent pas comme non lu et ne s’épinglent pas ; la recherche les trouve et propose « Ouvrir le fil ». Le panneau n’offre ni réactions, ni pièces jointes, ni indicateur d’écriture.

### Messages silencieux et éphémères (J23)

Un message **silencieux** arrive comme les autres (non-lus, mentions, boîte de réception) mais ne fait ni son ni notification chez ses destinataires, même chez un ami proche en « Ne pas déranger ». Pour l’envoyer, activez la cloche barrée de la zone de saisie (elle se désactive après l’envoi) ou commencez le message par `@silent ` : le mot disparaît du message envoyé. Un petit libellé « Silencieux » le signale dans la conversation.

Un message **éphémère** disparaît tout seul : choisissez « 5 minutes », « 1 heure » ou « 24 heures » avec le sablier de la zone de saisie (le choix reste actif pour cette conversation, « Permanent » l’annule). Le message porte un sablier et le temps restant ; à l’échéance, il disparaît chez tout le monde dans les quinze secondes, avec ses pièces jointes. Pas de message éphémère dans un fil.

### Rappels (J23)

Clic droit sur un message, « Me rappeler » : « Dans 15 minutes », « Dans 1 heure », « Dans 3 heures », « Demain à 9 h » ou « Personnalisé… » (date, heure et note). Le bouton à horloge de la barre d’actions du message ouvre la même fenêtre. Une petite horloge marque le message tant que le rappel attend. À l’heure dite, rcord joue un carillon doux et affiche une notification « Rappel » qui ouvre le message ; en « Ne pas déranger » ou pendant une sourdine générale, le rappel reste silencieux mais apparaît dans la boîte de réception. 100 rappels en attente au plus.

### Boîte de réception (J23)

Le bouton « Boîte de réception », en haut à droite de l’en-tête (ou Ctrl + I), porte le nombre de vos mentions, de vos messages privés non lus et de vos rappels déclenchés depuis votre dernière visite. Trois onglets : « Non-lus » (salons et conversations non lus, avec leurs derniers messages, « Marquer lu » et un clic pour y aller), « Mentions » (toutes les mentions reçues : `@vous`, vos rôles, `@everyone`, et les messages privés de vos amis proches ; « Charger plus » remonte le temps) et « Rappels » (déclenchés puis à venir, « Aller au message » et « Supprimer »).

### Spoilers et blocs de code (J28)

Entourez un passage de deux barres verticales (`||fin du film||`) pour le masquer sous un bloc opaque : un clic le révèle chez celui qui lit. Paramètres utilisateur → « Chat » → « Afficher les spoilers » : « Au clic » (par défaut), « Au survol », « Jamais » (tout reste masqué, même au clic) ou « Toujours ». Le même réglage vaut pour les images et fichiers marqués comme spoiler.

Un bloc de code entre trois accents graves suivis du langage (```` ```rust ````, `ts`, `js`, `python`, `html`, `css`, `json`, `sql`, `bash`, `c`, `cpp`, `markdown` et leurs alias courants comme `rs`, `py`, `sh`, `md`) est coloré ; son en-tête donne le langage et un bouton « Copier » qui affiche « Copié ! ». Le colorateur se charge seulement à l’affichage du premier bloc de code.

### Exporter une archive (J28)

Clic droit sur un salon texte, sur un fil (ou son bouton de téléchargement dans le panneau du fil) ou sur une conversation privée, « Exporter l’archive » ; dans les paramètres du serveur, « Export d’archives » propose aussi le JSON d’avant. Deux formats : **HTML autonome** (page aux couleurs de rcord, lisible hors ligne, sans script ni ressource externe ; « Embarquer les images » y copie les images jusqu’à 4 Mo chacune et 40 Mo au total, avec une barre de progression) et **Markdown** (`.md` : en-tête de métadonnées, horodatages, auteurs, réponses, liens des pièces jointes). L’archive est fabriquée sur votre appareil avec vos droits de lecture : elle ne contient que ce que vous pouvez lire.

## 7. Pièces jointes

Joignez des fichiers par le bouton « Joindre un fichier », par glisser-déposer sur la conversation (« Déposez les fichiers pour les joindre au message ») ou par collage. Chaque envoi affiche sa progression et peut être retiré avant l’envoi du message.

- Taille : 10 Mio par fichier par défaut ; l’administrateur peut la régler de 1 Kio à 500 Mio, et fixer un quota d’espace par compte. La section « Mon compte » des paramètres utilisateur affiche l’espace utilisé et la taille maximale d’un fichier.
- 10 fichiers au plus par message, 20 envois au plus en attente d’un message ; un envoi jamais rattaché à un message est supprimé au bout de 24 heures par défaut.
- Le serveur reconnaît le type au contenu du fichier. Les images PNG, JPEG, WebP et GIF sont ré-encodées sans leurs métadonnées (orientation appliquée) et reçoivent une miniature cliquable ; un WebP animé perd son animation, un GIF la garde. Les fichiers audio et vidéo se lisent dans la conversation ; tout autre fichier, HEIC et AVIF compris, s’affiche comme une carte de téléchargement.
- Les liens de fichiers sont signés et expirent (une à deux heures par défaut) ; l’interface en redemande un quand il a expiré.
- **Visionneuse (J18).** Un clic sur une image jointe l’ouvre en plein écran sur fond assombri, dans sa taille d’origine. Flèche gauche et Flèche droite passent d’une image à l’autre quand le message en porte plusieurs ; un clic sur l’image, la molette, « + », « − » et « 0 » règlent le zoom (de 100 à 400 %), et l’image zoomée se déplace en la faisant glisser. « Ouvrir l’original » l’ouvre dans un nouvel onglet, « Télécharger » l’enregistre ; Échap, le bouton de fermeture ou un clic sur le fond referment. Ctrl, Maj ou Cmd avec le clic gardent le comportement d’un lien.

**Marquer comme spoiler (J28).** Chaque fichier en attente d’envoi porte une case « Spoiler » (un fichier nommé `SPOILER_…` la coche d’office). Une image marquée arrive floutée avec la pastille « SPOILER » et se dévoile au clic, selon le réglage « Afficher les spoilers » ; un autre fichier marqué s’affiche « Fichier masqué ». Une image masquée n’entre pas dans la visionneuse tant qu’elle n’est pas dévoilée.

### Médias sensibles (J63b)

- La case « Sensible » d’un fichier en attente d’envoi le masque chez les autres. Un modérateur (« Gérer les messages ») peut marquer un message déjà envoyé par le menu du message ; son geste s’inscrit au journal d’audit. Tout fichier d’un salon 18+ est marqué d’office, et le reste si le salon cesse d’être 18+.
- Un média masqué est remplacé par une vignette neutre, « Média sensible — Cliquer pour révéler ». L’image n’est pas téléchargée avant le clic.
- « Paramètres », « Confidentialité », « Médias sensibles » : « Tout afficher », « Masquer les médias marqués sensibles » (réglage d’origine), « Masquer aussi les médias des personnes qui ne sont pas vos amis », « Tout masquer avant le clic ». Les aperçus de liens suivent le même choix.
- rcord n’analyse aucune image : seule la marque compte. Les fichiers d’une conversation secrète ne la portent pas ; les deux derniers choix s’y appliquent quand même.

### Aperçus de liens et vidéos (J18)

Sous un message qui contient un lien `https://`, une carte affiche le nom du site, l’auteur, le titre (cliquable), un extrait de la description et une miniature, avec une bordure à la couleur du site. C’est le serveur rcord qui va chercher ces informations et qui sert la miniature : afficher un salon ne contacte aucun autre site. La carte arrive une à deux secondes après le message quand le lien n’a pas encore été vu par le serveur ; un lien sans aperçu garde une petite carte avec le nom du site. Trois aperçus au plus par message ; rien pour un lien dans du code, sous un spoiler `||…||` ou écrit entre chevrons (`<https://…>`).

- **YouTube** : la carte porte la miniature de la vidéo et, au centre, deux boutons : « Lecture » remplace la miniature par le lecteur, sur place ; « Ouvrir dans un nouvel onglet » ouvre la vidéo sur YouTube. Tant que vous n’avez pas cliqué sur « Lecture », rien n’est demandé à YouTube ; après le clic, le lecteur vient de `youtube-nocookie.com`, qui voit alors votre adresse IP et l’adresse du serveur rcord (pas le salon ni le message).
- **Miniature** : un clic l’ouvre dans la visionneuse ; « Ouvrir l’original » y mène à la page d’origine.
- **Masquer** : au survol de la carte, le bouton « × » retire tous les aperçus du message, pour tout le monde. Il est proposé à l’auteur du message et, dans un serveur, à qui a la permission « Gérer les messages ».
- **Ne plus les voir** : paramètres utilisateur, « Chat », « Afficher les aperçus de liens et lecteurs intégrés ». Décochée, l’option retire toutes les cartes et tous les lecteurs sur cet appareil (le choix n’est pas partagé avec vos autres appareils).
- Un aperçu disparaît de lui-même quand son lien n’a plus été publié depuis 7 jours ; l’administrateur peut désactiver les aperçus pour toute l’instance.

## 8. Amis et messages privés

L’accueil (premier bouton de la colonne de gauche) ouvre « Amis », avec les onglets « En ligne », « Tous », « En attente » et « Ajouter un ami » (nom d’utilisateur exact, puis « Envoyer une demande d’ami »). Une demande reçue s’« Accepter » ou se « Refuser » ; une demande envoyée s’« Annuler ». Un ami se « Retirer » ou se « Bloquer » ; « Débloquer » dans « Tous ». Un blocage masque ses messages et empêche tout contact. La carte d’un membre propose aussi « Ajouter en ami » et « Envoyer un message ».

Un message privé à deux s’ouvre avec un ami ou avec un membre d’un serveur commun (« Message » dans la liste d’amis, « Envoyer un message » sur sa carte). « Créer un groupe » réunit vos amis, dix personnes au plus, avec un nom facultatif. Les messages privés ont les mêmes fonctions qu’un salon : réponses, modification, suppression, réactions, épingles, fichiers, mentions, indicateur d’écriture et non-lus.

**Gérer un groupe (J20).** L’engrenage de l’en-tête d’un groupe ouvre sa fenêtre de gestion : « Nom du groupe » et « Renommer », « Changer l’icône » (PNG, JPEG, GIF ou WebP) et « Retirer l’icône », la liste des membres (une couronne marque le créateur), « Ajouter des amis » tant que le groupe compte moins de 10 membres, et « Quitter le groupe » (à confirmer). Tout membre peut renommer le groupe, changer son icône et y ajouter l’un de ses amis ; seul le créateur peut « Retirer » un membre. Quand le créateur part, le groupe passe à un autre membre ; quand le dernier membre part, la conversation et ses messages sont supprimés. Un membre retiré pendant un appel du groupe en sort aussitôt. Un groupe créé avant J20 n’a pas de créateur : personne ne peut y retirer quelqu’un.

### Messages enregistrés (J28)

En tête de la liste des messages privés, « Messages enregistrés » est votre bloc-notes privé : il se crée à la première ouverture, vous seul le voyez, et il suit votre compte sur tous vos appareils en temps réel. Il prend du texte, des spoilers, des blocs de code, des liens avec aperçus et des pièces jointes jusqu’à la limite habituelle, et la recherche des messages privés le parcourt. On n’y passe pas d’appel. Clic droit sur n’importe quel message (salon, fil ou message privé), « Transférer vers Messages enregistrés » y range une copie avec l’auteur, le lieu et le lien du message d’origine, et ses fichiers (25 Mo par fichier, 50 Mo par transfert ; au-delà, le nom du fichier est noté). L’ancien « Messages enregistrés » de J13, les messages et fichiers marqués d’un signet, s’appelle désormais « Signets ».

## 9. Notifications

### Notifications du navigateur et son

Dans « Statut et préférences » (clic sur votre nom, en bas de la colonne des salons), « Notifications » : « Activer les notifications » demande l’autorisation du navigateur, « Notifier les mentions et les messages privés » et « Jouer un son » s’activent séparément. Si le navigateur a bloqué les notifications, il faut les autoriser dans ses propres réglages. Dans l’application de bureau, aucune autorisation n’est demandée : les notifications sont celles de Windows, avec exactement les mêmes règles (section 18).

### Niveaux et sourdine

Trois portées, de la plus précise à la plus générale :

- un salon textuel : l’icône « Notifications du salon », en tête du salon ouvert ;
- un serveur : l’icône « Notifications du serveur », sous le nom du serveur ;
- toute l’instance : paramètres utilisateur, section « Notifications » (ce réglage global s’applique aussi aux messages privés, mais seuls « Rien » et la sourdine les concernent).

| Choix | Effet |
| --- | --- |
| « Tous les messages » | un son et une notification pour chaque message d’un autre membre |
| « Mentions seulement » | seulement quand on vous mentionne, mentionne l’un de vos rôles, `@everyone` ou `@here` (niveau par défaut) |
| « Rien » | aucun son ni notification ; les pastilles restent |
| « Par défaut (…) » | retire le réglage de cette portée : elle reprend celui de la portée supérieure |

« Mise en sourdine » : « 15 minutes », « 1 heure », « 8 heures », « 24 heures » ou « Jusqu’à réactivation » ; « Réactiver les notifications » l’annule. Un serveur ou un salon en sourdine porte une cloche barrée (« En sourdine »). « Ignorer @everyone et @here » rend ces mentions muettes.

Les réglages sont enregistrés sur le serveur et suivent votre compte sur tous vos navigateurs. Il n’existe pas de réglage pour un salon vocal, une catégorie ou un message privé particulier. Le statut « Ne pas déranger » l’emporte sur tout, sauf pour vos amis proches.

Amis proches (J22) : dans « Paramètres utilisateur », « Notifications », la section « Exceptions Ne pas déranger (Amis proches) » porte l’interrupteur « Laisser mes amis proches passer en « Ne pas déranger » » (actif par défaut), la liste de vos amis proches (50 au plus, bouton « Retirer ») et un champ « Filtrer vos amis » pour en ajouter un d’un clic. L’étoile de la liste d’amis (accueil), le bouton « Ami proche (contourne NPD) » de la carte de profil et l’entrée du même nom du clic droit sur un ami font la même chose ; une petite étoile marque vos amis proches. En « Ne pas déranger », le message privé, la mention directe (`@vous`, pas un rôle ni `@everyone`) ou l’appel d’un ami proche joue un carillon distinct et affiche la notification ; tout le reste reste muet. Une sourdine, le niveau « Rien » ou vos interrupteurs « Son » et « Notifications du bureau » l’emportent toujours. Retirer un ami ou le bloquer le retire aussi de vos amis proches ; la liste ne se voit que de vous.

## 10. Voix

Un clic sur un salon vocal le rejoint : « Connexion… » s’affiche à côté de son nom le temps d’entrer. Un clic sur le salon où vous êtes déjà ouvre ou replie la scène (section 11) ; un clic sur un autre salon vocal quitte le premier et rejoint le second. Les participants s’affichent sous le salon, avec un anneau vert quand ils parlent. À droite d’un salon vocal occupé, un chronomètre vert (MM:SS, puis HH:MM:SS) compte depuis que le salon est occupé sans interruption ; l’heure de départ vient du serveur, tous les membres voient donc le même.

Depuis J16, le dock vocal est la partie haute de la carte flottante, au-dessus de la barre utilisateur :

- première ligne : un badge de signal, « Voix connectée » en vert (ou « Connexion… », « Liaison interrompue ») et, dessous, « salon / serveur » ; un clic sur ce texte ouvre la scène (section 11). À droite, le bouton en forme d’onde ouvre l’état de la connexion et le profil d’entrée, puis « Quitter le salon vocal » ;
- seconde ligne : quatre boutons égaux, « Activer la caméra », « Partager l’écran », « Ouvrir la scène » et « Soundboard » ; un bouton actif passe au vert.

Le micro et le casque se pilotent dans la barre utilisateur. Le bouton du micro coupe ou rétablit le micro ; son chevron ouvre le choix du « Micro », le « Profil d’entrée audio » et le « Volume d’entrée ». Le bouton du casque active ou lève la sourdine ; son chevron ouvre le choix du « Haut-parleur » (désactivé si le navigateur ne permet pas de le choisir) et le « Volume de sortie », appliqué à toutes les voix. Hors d’un appel, ces deux boutons sont grisés, mais leurs chevrons restent utilisables. Un lien « Paramètres vocaux » mène à « Voix & Vidéo ». De courts sons, synthétisés sur place, signalent votre entrée et votre sortie d’un salon vocal ou d’un appel, l’arrivée et le départ des autres participants, le micro coupé ou rétabli, la sourdine, l’appui et le relâchement de l’appuyer-pour-parler, un partage d’écran lancé ou arrêté dans votre salon, un appel sortant qui sonne encore, un appel entrant, un message ou une mention, et l’alerte d’un ami proche ; ils se règlent un par un dans « Voix & Vidéo », « Sons », et se taisent en « Ne pas déranger », sauf l’alerte et la sonnerie d’un ami proche.

Le bouton en forme d’onde ouvre les détails : « Transport », « Acheminement » (« liaison directe », « relais du serveur » ou « recherche d’un chemin… », et le nombre de participants entendus par le serveur), « Réseau bonne », « moyenne » ou « mauvaise » avec le ping, la perte et la gigue relus toutes les deux secondes, « Profil d’entrée : … » (ouvre « Voix & Vidéo » dans les paramètres utilisateur) et la « Qualité d’envoi » des vidéos.

Paramètres utilisateur, « Voix & Vidéo » (depuis J16) :

- « Voix » : « Micro » et « Haut-parleur », « Volume du micro » et « Volume du haut-parleur » de 0 à 200 % (au-delà de 100 %, jamais vérifié à l’oreille), « Test du micro » avec une jauge à barres, une phrase qui dit « Votre voix passe » ou « Trop faible, rien n’est envoyé » avec le même calcul que pendant un appel, et « M’entendre pendant le test », qui joue ce que les autres entendraient (utilisez un casque), puis le « Profil d’entrée audio » : « Isolement de la voix » (annulation d’écho, suppression de bruit, gain automatique et détection de la voix, dont la sensibilité suit le bruit de la pièce depuis le 28 décembre 2026 : une voix qui baisse après une phrase normale passe bien mieux, mais une voix très basse dans le bruit peut rester hachée, et un bruit faible derrière vous passe plus facilement), « Studio » (aucun traitement, micro ouvert tant qu’il n’est pas coupé) ou « Personnalisés » (détection automatique de la sensibilité, sensibilité manuelle avec sa jauge en direct, appuyer-pour-parler et sa touche, délai de relâchement, suppression de bruit, annulation d’écho, contrôle automatique du gain) ;
- « Caméra » : choix de la caméra et « Tester la vidéo » pour un aperçu local ;
- « Streaming » : qualité de partage par défaut et « Partager le son du système par défaut » ;
- « Sons » : volume du soundboard (celui de vos propres sons), profil sonore (« Cristal » par défaut, « Doux », « Minimal »), « Volume global des effets sonores » de 0 à 100 %, et pour chacun des dix-huit effets (le rappel compris, depuis J23, et le chuchotement, depuis J24) un interrupteur et un bouton « Écouter » (qui joue toujours, même en « Ne pas déranger »). Ces réglages restent sur l’appareil.

Le profil, les volumes, la caméra, les réglages de streaming et les sons d’interface sont gardés dans le navigateur de ce poste ; la touche et le seuil de l’appuyer-pour-parler suivent le compte, comme avant.

### Les chemins du son

La voix passe d’abord par le relais média de l’instance, en UDP (« relais SFU chiffré (DTLS-SRTP) »). Quand ce relais est injoignable, le salon bascule en « pair-à-pair » pour tous ses participants et y reste jusqu’à ce qu’il soit vide.

Quand aucun de ces chemins ne passe (tunnel HTTP, pare-feu ou réseau qui bloque l’UDP, deux navigateurs qui ne se joignent pas), l’interface bascule seule, en quelques secondes, sur le relais WebSocket du serveur rcord, qui passe partout où l’interface passe. Le dock affiche alors « Relais serveur » (« La connexion directe a échoué : le son passe par le serveur »), et un participant que vous entendez par ce chemin porte une icône de serveur (« Son relayé par le serveur »). Ce mode dure jusqu’à ce que vous rejoigniez le salon de nouveau, de vous-même ou automatiquement après une coupure de la connexion au serveur : le chemin direct est alors retenté.

- Par ce relais, le son et l’image traversent le serveur rcord sans chiffrement de bout en bout : ils ne sont protégés que par HTTPS, quand l’instance est servie en HTTPS. Dans un appel « Chiffré (expérimental) », ils sont chiffrés sur votre appareil et le serveur les relaie sans les lire.
- Il demande un navigateur qui encode l’Opus et le VP8 par WebCodecs ; sans cela, rien ne change : pas de son si aucun chemin direct ne passe. Seul Chrome a été essayé.
- L’annulation d’écho n’a pas été vérifiée sur le son relayé : utilisez un casque.
- Après une coupure du relais SFU, l’interface ne quitte plus le salon si le relais WebSocket est prêt ; sinon elle le rejoint seule (trois tentatives au plus).

Depuis J62a, chaque salon vocal et chaque appel privé tient un groupe MLS entre ses participants : à chaque connexion vocale, l’interface charge un module de chiffrement et s’accorde avec les autres participants sur une clé de groupe que le serveur ne connaît pas, renouvelée à chaque arrivée et à chaque départ. Cette clé ne chiffre le son et l’image que dans un appel réglé sur « Chiffré (expérimental) » (ci-dessous) ; ailleurs, rien ne change pour vous. En mode développeur (« Paramètres utilisateur », « Avancé »), l’onglet « Connexion » du dock vocal montre l’état du groupe (« synchronisé », « en attente d’accueil… », « resynchronisation… » ou « indisponible » avec sa raison), l’époque, le nombre de membres et le début de l’authentificateur, le même chez tous les participants d’une même époque. Les salons de conférence n’ont pas encore de groupe.

### Appels chiffrés, fonction expérimentale (J62b, J62c)

Un salon vocal (« Modifier le salon », permission « Gérer les salons ») ou les appels d’une conversation (bouclier de l’en-tête) peuvent passer de « Non chiffré » à « Chiffré (expérimental) ». Le choix vaut pour le prochain appel. Votre voix, votre caméra et votre écran sont alors chiffrés sur votre appareil, et le serveur les relaie sans les lire. Les robots, musique comprise, n’y sont pas entendus.

- **Vérifier l’appel** : cliquez sur « Vérifier », sur la ligne « Chiffré (expérimental) » du dock vocal. L’onglet « Confidentialité » affiche un code de six blocs de cinq chiffres. Comparez-le de vive voix avec les autres participants, ailleurs que dans rcord : en personne ou au téléphone. « Lire bloc par bloc » vous guide. Le code change à chaque arrivée et à chaque départ : recommencez alors. Le code seul ne montre pas une personne en trop : si un serveur modifié ajoute quelqu’un à l’appel, tous lisent encore le même code. Faites donc aussi l’étape suivante.
- **Qui détient les clés** : la même page donne la liste des comptes qui peuvent entendre l’appel, avec leur empreinte. Comptez-les : il ne doit pas y en avoir plus que de personnes attendues. Puis chacun lit de vive voix l’empreinte placée à côté de son propre nom, et les autres la comparent. Une personne en trop, une empreinte différente, un compte absent du salon ou présent deux fois : ne dites rien de confidentiel et quittez l’appel. Les noms viennent du serveur ; deux comptes au même nom sont signalés.
- **Pas de code affiché** : les appareils changent de clé, vous êtes seul, ou la sécurisation a échoué. Le code revient de lui-même.
- **« Cet appel n’est plus annoncé chiffré »** : votre appareil a déjà vu ce salon chiffré, et le serveur l’annonce maintenant non chiffré. Rien n’est envoyé tant que vous n’avez pas choisi. Demandez à la personne qui gère le salon, ailleurs que dans rcord, avant d’entrer.
- **Ce que cela ne protège pas** : un appareil piraté, une personne qui enregistre, une interface modifiée par le serveur qui la distribue. Le serveur voit toujours qui est dans l’appel, qui parle et quand. La table de sons, le tableau blanc, le visionnage commun, les jeux et les activités passent par lui.

### Participants et réglages

- Volume par personne : cliquez sur un participant sous le salon (« Voir le profil ») pour ouvrir sa carte, « Volume de l’utilisateur », de 0 à 200 %. Au-delà de 100 %, le réglage n’a jamais été vérifié à l’oreille.
- La suppression de bruit, l’annulation d’écho et le gain automatique sont ceux du navigateur.
- Icônes d’un participant : « Micro coupé », « Sourdine », « Rendu muet par un modérateur », « Mis en sourdine par un modérateur », le badge rouge « EN DIRECT » (« Partage son écran ») et l’icône de caméra (« Caméra allumée »).
- Le bouton « Actions » d’un participant (trois points) propose « Profil et volume » et, à un modérateur, « Rendre muet (serveur) », « Sourdine (serveur) », « Déplacer » vers un autre salon et « Déconnecter ».

### Chuchoter à quelqu’un (J24)

Dans un salon vocal ou un appel, vous pouvez ne parler qu’à une ou plusieurs personnes, sans que les autres entendent quoi que ce soit, à la manière de TeamSpeak.

- Clic droit sur un participant, « Chuchoter à <Nom> » ; ou le bouton à ondes à droite de son nom, sous le salon. Un clic bascule le chuchotement vers cette personne (recommencez sur d’autres participants pour chuchoter à plusieurs, dix au plus) ; un appui long chuchote seulement tant que vous maintenez le bouton.
- Un bandeau violet et ambre s’affiche au-dessus du dock vocal : « Chuchotement vers <Nom(s)> — Cliquer pour revenir à tous ». Un clic dessus vous fait de nouveau parler à tout le salon.
- La personne qui reçoit le chuchotement entend un son discret (effet « Quelqu’un me chuchote », réglable dans « Sons ») et voit votre avatar entouré d’un anneau violet avec le badge « Chuchote ». Les autres participants ne voient ni le badge, ni l’anneau de parole, et ne reçoivent aucun son : le serveur ne leur transmet rien.
- Le chuchotement s’arrête quand vous quittez le salon, changez de salon ou êtes déplacé. Si la personne visée quitte le salon, vous ne parlez plus à personne (jamais à tout le salon) jusqu’à son retour ou jusqu’à ce que vous reveniez à tous.

### Appuyer pour parler

Paramètres utilisateur, « Voix & Vidéo », profil « Personnalisés » : l’interrupteur « Appuyer-pour-parler » remplace la détection de la voix (depuis J11, celle-ci coupe réellement l’émission sous le seuil de sensibilité). « Changer la touche » puis appuyez sur la touche voulue (Échap annule) ; « Délai de relâchement » de 0 à 500 ms. La touche par défaut est celle à gauche de 1 sur un clavier AZERTY, affichée « ² ». Le micro n’émet que pendant l’appui. Dans le navigateur, cela ne marche que fenêtre de rcord au premier plan ; dans l’application de bureau, la touche marche aussi dans tout Windows pendant un appel (section 18). Une touche qui produit un caractère n’agit pas pendant la saisie dans un champ de rcord ; F9 ou Ctrl agissent partout. Le dock vocal indique « Appuyez sur … pour parler » ou « Micro ouvert : vous pouvez parler ».

## 11. Partage d’écran et caméra

### Diffuser

Dans un salon vocal, le dock porte « Partager l’écran » et « Activer la caméra » ; « Arrêter le partage » et « Couper la caméra » les arrêtent. Un aperçu de ce que vous diffusez s’affiche dans le dock (« Votre écran », « Votre caméra ») ; vous ne vous voyez jamais dans la scène.

La « Qualité d’envoi », dans les détails de la connexion du dock, vaut « 720p · 30 i/s » ou « 1080p · 30 i/s (jusqu’à 6 Mbit/s) ». Par le relais SFU, l’image part en plusieurs couches de qualité. Quand votre vidéo passe par le relais WebSocket du serveur (salon en pair-à-pair, ou vous-même en « Relais serveur »), une seule qualité est envoyée, en VP8, environ 15 images par seconde, 1280 × 720 au plus pour l’écran et 640 × 480 pour la caméra : les choix deviennent « Capture en 720p » et « Capture en 1080p », et une note le rappelle.

Il faut la permission « Partager son écran » ; sans elle : « Vous n’avez pas la permission de diffuser de la vidéo dans ce salon. » Tant qu’aucune voie vidéo n’est prête : « La vidéo n’est pas disponible sur cette connexion pour l’instant. » Le son de l’ordinateur n’est pas partagé, et le 1080p à 60 i/s n’existe pas.

**Fenêtre de partage (J21).** « Partager l’écran » ouvre la fenêtre « Partage d’écran ». En bas, « Résolution » (720p, 1080p, 1440p), « Fluidité » (30 FPS, 60 FPS), l’interrupteur « Partager l’audio » (activé par défaut) et « Passer en direct » ; vos derniers choix sont retenus. Dans un navigateur, « Passer en direct » ouvre ensuite le sélecteur du navigateur (onglet, fenêtre ou écran). Le son d’une fenêtre ou d’un écran n’y est gardé que si votre navigateur sait en retirer celui de l’appel ; sinon le partage continue sans le son et rcord vous le dit. Dans l’application de bureau Windows, la fenêtre liste elle-même les onglets « Applications » et « Écrans » avec leurs aperçus (« Actualiser les aperçus » les reprend) : cliquez sur une vignette (bordure colorée), puis « Passer en direct », ou double-cliquez. Le son partagé est celui de l’application choisie, ou, pour un écran, tout le son de l’ordinateur sauf celui de rcord. Un programme qui a lancé rcord, ou dont rcord ne peut pas vérifier le lien avec lui, est partagé sans son. « Utiliser le sélecteur système » reprend le sélecteur de WebView2 en secours. Fermer la fenêtre de l’application arrête le partage ; l’appel continue depuis la zone de notification.

### Regarder : la scène

Rien n’est reçu tant que vous ne cliquez pas. Quand quelqu’un diffuse dans votre salon vocal, la « Scène » s’ouvre en haut de la zone centrale avec une carte par diffusion (« alice partage son écran », « bob a allumé sa caméra ») et son bouton « Regarder ». Vous pouvez aussi cliquer sur le participant ou sur son badge « LIVE » sous le salon vocal, ou sur « Écran » et « Caméra » sous son nom.

- Le flux choisi s’affiche en grand, au format 16:9, les autres en vignettes : un clic sur une vignette (« Afficher en grand ») l’échange avec le flux principal.
- « Un flux en grand » et « Grille » changent la disposition ; « Replier la scène » la réduit à une barre « Afficher la scène », qui la rouvre ; un clic sur le salon vocal où vous êtes la rouvre ou la replie aussi.
- Au survol d’un flux : « Qualité de réception » (« Auto », « 720p », « 1080p »), « Plein écran » (aussi par double-clic), « Arrêter de regarder », et la résolution, la cadence et le débit reçus. Un flux qui vous arrive par le serveur porte le badge « Relais » : il n’a qu’une qualité, et le choix de qualité est alors désactivé.

## 12. Raccourcis clavier

`?` hors d’un champ, ou Ctrl+`/` partout, affiche cette liste dans l’interface. Sur macOS, Cmd remplace Ctrl pour Ctrl+K et Ctrl+`/`.

| Touches | Action |
| --- | --- |
| Ctrl+K | Palette : aller à un salon, un serveur ou un message privé (Flèches, Entrée, Échap) |
| Ctrl+F | Rechercher dans les messages du serveur ouvert |
| Ctrl+I | Ouvrir ou fermer la boîte de réception |
| `?` | Aide des raccourcis, hors d’un champ de saisie |
| Ctrl+`/` | Aide des raccourcis, même depuis un champ |
| Échap | Fermer la fenêtre ouverte ; sinon marquer le salon ou la conversation comme lu |
| Tab, Maj+Tab | Élément suivant, précédent |
| Entrée | Envoyer le message ; enregistrer une modification |
| Maj+Entrée | Aller à la ligne |
| Flèche haut | Composeur vide : modifier votre dernier message du salon |
| `@`, `#` | Mentionner un membre ou un rôle, citer un salon |
| Touche d’appuyer-pour-parler | Maintenir pour parler, en mode « Appuyer pour parler » |
| Ctrl+Maj+M, Ctrl+Maj+D | Pendant un appel : couper le micro, activer la sourdine |
| Ctrl+Maj+F12 | Mode sans échec : désactiver tout le CSS personnalisé (fixe) |

Depuis J25, Paramètres utilisateur → « Raccourcis clavier » est un éditeur complet : « Modifier » puis la combinaison voulue pour la palette, la boîte de réception, la recherche, l’aide, le micro et la sourdine (raccourcis locaux) et pour le micro et la sourdine dans tout Windows (raccourcis globaux de l’application de bureau). Échap annule l’enregistrement, « Effacer » retire un raccourci, deux actions sur la même combinaison sont signalées et « Rétablir les raccourcis par défaut » revient au tableau ci-dessus. Échap, Tab, Entrée, Espace et Ctrl+Maj+F12 sont réservés ; une lettre seule demande Ctrl, Alt ou Win. Les choix restent sur cet appareil.

## 13. Modération

Les actions s’affichent selon vos permissions et la hiérarchie des rôles ; le propriétaire ne peut être visé par personne et l’on ne peut pas se viser soi-même.

- Carte d’un membre, « Modération » : « Exclure temporairement » (« 60 secondes » à « 1 semaine » : le membre ne peut plus écrire, réagir, envoyer de fichier ni rejoindre la voix, il est retiré du salon vocal), « Lever l’exclusion », « Expulser », « Bannir » (avec « Supprimer ses messages envoyés » de « Ne rien supprimer » à « Les 7 derniers jours » ; les invitations sont ensuite refusées au banni), « Signaler ». Chaque action accepte une « Raison (facultative) ».
- Réglages du serveur : « Bannissements » (liste et levée), « Journal d’audit » (qui a fait quoi, filtrable par action et par auteur, mis à jour en direct), « Signalements » (statut des signalements reçus ; aucun avertissement en direct, l’onglet se relit).

## 14. Apparence et accessibilité

Dans un salon, l’icône « Masquer la liste des membres », à droite de « Messages épinglés », replie la colonne des membres ; « Afficher la liste des membres » la rouvre. Le choix est retenu sur cet appareil (sauf sur un téléphone, où la liste reste un tiroir).

Paramètres utilisateur, section « Apparence & Thèmes » : six thèmes et la couleur d’accentuation, enregistrés sur le serveur pour toutes vos sessions. Depuis J25, la section « Accessibilité » règle sur cet appareil le contraste élevé, la réduction des animations, la taille de police de 12 à 20 px (sinon celle du compte s’applique), la saturation des couleurs et la lecture vocale des nouveaux messages du salon ou de la conversation ouverte (voix du système, jamais vos messages ni les messages silencieux). La section « Chat » choisit l’affichage Confort ou Compact, l’heure toujours visible ou au survol, en 24 ou 12 heures, la révélation des spoilers (au clic, au survol, toujours), les aperçus de liens, l’agrandissement des emojis seuls, les réactions et le retour à la ligne dans les blocs de code. La section « Langue » prépare l’anglais : il traduit déjà le menu des paramètres, les dates et la lecture vocale. Les deux thèmes visent un contraste d’au moins 4,5:1 ; toutes les fenêtres se ferment par Échap et gardent le focus au clavier ; les nouveaux messages sont annoncés aux lecteurs d’écran. L’interface a été mesurée dans Chrome sans interface, jamais avec un vrai lecteur d’écran.

### Paramètres façon Discord (J25)

Les paramètres utilisateur sont rangés en quatre groupes, avec une recherche instantanée en haut à gauche : « Paramètres utilisateur » (Mon compte : mot de passe, double authentification, stockage, suppression ; Profils : nom d’affichage, statut, biographie, avatar, bannière et profil par serveur ; Confidentialité & Messagerie ; Appareils : sessions actives et déconnexion à distance ; Connexions & Applications autorisées : serveur connecté, appareils mémorisés, autorisations ; Données & Confidentialité : export), « Paramètres de l’application » (Apparence & Thèmes, Personnalisation CSS & Modding local, Accessibilité, Voix & Vidéo, Chat, Notifications, Raccourcis clavier, Langue, Mode Streamer, Bureau, Avancé), « Jeux & Applications » (confidentialité de l’activité, jeux enregistrés, overlay de jeu, clips et replay vocal : réglages enregistrés dès maintenant pour les prochains jalons) et « Développeurs » (points d’entrée de l’API). Les paramètres du serveur suivent le même modèle : Serveur, Modération (Sécurité & AutoMod, Journal d’audit, Bannissements, Signalements), Membres & Accès, Intégrations, Outils (Export d’archives d’un salon en JSON).

Toutes les listes déroulantes sont propres à rcord : Flèches, Début, Fin, Page préc./suiv., Entrée ou Espace pour choisir, Échap pour refermer sans quitter la fenêtre, et les premières lettres d’une option pour y sauter.

« Avancé » active le mode développeur, qui ajoute « Copier l’identifiant » au clic droit des membres, salons, messages et serveurs (il est masqué par défaut depuis J25) et, depuis J62a, l’état du groupe MLS à l’onglet « Connexion » du dock vocal, affiche un diagnostic du client et vide le cache local.

### Mode Streamer (J25)

Paramètres → « Mode Streamer » : activé à la main, ou automatiquement pendant un partage d’écran et, dans l’application de bureau, dès qu’OBS, Streamlabs, XSplit, Twitch Studio ou PRISM est ouvert (vérification toutes les 15 secondes). Il remplace par des points les liens et codes d’invitation et les informations personnelles (adresses des sessions, adresse du serveur, secret et codes de double authentification), coupe les notifications et les sons ; chaque effet se désactive séparément.

Depuis J58-fix-a, l’activation manuelle (« Activer le mode streamer ») et les quatre effets (« Masquer les liens et codes d’invitation », « Masquer les informations personnelles », « Couper les notifications du bureau », « Couper les sons ») suivent votre compte : les changer sur un appareil les applique aussitôt sur vos autres sessions, et ils restent après un rechargement. Ils s’appliquent aussi aux notifications poussées envoyées quand aucune session n’est ouverte : « Couper les notifications du bureau » les supprime, « Masquer les informations personnelles » les réduit à « rcord » et « Nouveau message », « Couper les sons » les rend silencieuses. Les deux activations automatiques (pendant un partage d’écran, quand OBS est ouvert) restent propres à chaque appareil.

### Personnalisation CSS & Modding local (J25)

Tout ce qui se règle ici reste sur cet appareil, pour ce compte seulement : rien n’est envoyé au serveur ni vu par les autres, et un thème n’exécute aucun JavaScript. La personnalisation guidée choisit la couleur d’accentuation, les fonds principal, latéral et des panneaux, une police installée, le rayon des coins (0 à 20 px), la densité, l’opacité et le flou des cartes, et une image de fond PNG, JPEG ou WebP de 5 Mo au plus. Le gestionnaire de thèmes importe des fichiers .css, les active, les ordonne, les exporte et les édite en direct ; un thème peut redéfinir les jetons --rcord-* (par exemple --rcord-bg-primary ou --rcord-brand). Sont refusés et signalés ligne par ligne : @import, les url() autres que des images intégrées (data:image/…) et des fragments, javascript: et vbscript:, expression(), behavior, -moz-binding, les @font-face externes et les sélecteurs visant des mots de passe, jetons ou codes. Un thème écrit en CSS ne touche pas la zone où vous écrivez à quelqu’un (salon, message privé, fil, forum, réponse, modification, sondage, tableau blanc, formulaires) : elle garde les couleurs de ses jetons --rcord-*, mais sa forme, sa police et son fond uni restent ceux de rcord, et une petite étiquette y rappelle où part votre message. Si un thème cache ou recouvre cette zone pendant que vous écrivez, rcord le suspend et vous le dit. La personnalisation guidée et les thèmes qui ne changent que des jetons n’ont pas cette étiquette. L’accrochage du défilement (scroll-snap-type) reste sans effet : un thème ne fait pas défiler une page de lui-même. Plafond : 256 Ko pour tous les thèmes réunis.

Plusieurs comptes sur le même appareil : chacun a sa propre apparence (thème, couleurs, fond, CSS, image derrière la caméra, réglages d’accessibilité et de chat), ses packs de sons et ses plugins. Un compte, c’est un serveur et un identifiant : ouvert par une autre adresse du même serveur, il a une autre apparence. L’écran de connexion et un nouveau compte ont l’apparence par défaut de rcord. À la première connexion après la mise à jour, l’apparence déjà réglée sur l’appareil va à ce compte, et à lui seul. Se déconnecter la garde ; « Oublier ce compte » ou la suppression du compte l’effacent de l’appareil. Restent communs à l’appareil : le mode sans échec, les volumes, le micro et les raccourcis clavier. Un mod retiré du Marketplace pour raison de sécurité est coupé pour tous les comptes. Pour tout effacer sans retirer le compte : Paramètres → « Apparence & Thèmes » → « Effacer ma personnalisation de cet appareil ». L’écran montre la liste (image de fond, couleurs, police, arrondis, thèmes, CSS, packs de sons, mods et leurs données, fond de caméra, aspect de l’échiquier et de la table de poker), demande une confirmation, puis rend l’aspect de départ aussitôt, aussi dans vos autres onglets. Le thème, la couleur d’accentuation, l’icône, les avatars animés et l’indicateur de saisie restent, car ils sont enregistrés avec le compte ; les réglages d’accessibilité, les brouillons et les clés de chiffrement aussi. Un effacement interrompu reprend au prochain chargement. Si l’apparence n’a pas pu être préparée (stockage plein, ancien onglet encore ouvert), rcord le dit et ne perd rien : libérez de l’espace, fermez les autres onglets, puis rechargez. Si elle met plus de quatre secondes à venir, la session s’ouvre quand même et rcord vous prévient : attendez qu’elle s’affiche avant de changer un réglage d’apparence.

Si un thème rend l’écran illisible : Ctrl+Maj+F12, ou le petit bouclier en bas à gauche (« Mode sans échec »), coupe aussitôt tout le CSS personnalisé, y compris après un rechargement. Le thème fautif se corrige ou se supprime dans la même section, puis « Réactiver le CSS personnalisé ».

## 15. Sur un téléphone

Sous 768 pixels de large, la navigation (serveurs et salons) s’ouvre par l’icône de menu (« Ouvrir la navigation ») et les membres par l’icône de droite (« Afficher les membres ») ; ce tiroir des membres porte aussi le dock vocal et la barre du compte. Un voile ou Échap ferme le tiroir. Toutes les cibles font au moins 44 × 44 pixels. Il n’y a pas d’application mobile, et l’interface n’a jamais été essayée sur un vrai téléphone.

## 16. Connexion perdue et messages en attente

Quand la connexion au serveur se perd, une bannière l’annonce (« Connexion au serveur perdue : reconnexion en cours… ») et les messages envoyés entre-temps restent sous la conversation, « En attente de réseau… », avec « Réessayer » et « Annuler ». Ils partent dans l’ordre au retour de la connexion, même après un rechargement de la page dans le même navigateur. Avant de renvoyer un message resté sans réponse, l’interface vérifie dans l’historique qu’il n’est pas déjà arrivé. Un message refusé par le serveur affiche « Envoi refusé : … » ; une erreur du serveur s’affiche en clair et le texte reste dans le composeur. Les pièces jointes d’un message annulé restent en attente jusqu’à leur purge.

## 17. Sécurité et confidentialité

Paramètres utilisateur, sections « Appareils » (sessions actives), « Mon compte » (double authentification) et « Données & Confidentialité » (export) :

- **Sessions actives** : appareil, « Adresse approximative » (réseau en `/24` ou `/48`, jamais l’adresse complète), date de connexion et dernière activité ; « Révoquer » une session, ou « Déconnecter toutes les autres sessions ». Le navigateur révoqué revient aussitôt à l’écran de connexion.
- **Double authentification** : « Mot de passe actuel » puis « Configurer », scannez le QR code (dessiné dans la page, sans service extérieur) ou saisissez la « Clé de configuration » dans une application d’authentification TOTP, puis le « Code à 6 chiffres » et « Activer ». Les autres sessions sont fermées. Huit codes de secours s’affichent une seule fois : « Télécharger les codes ». Chacun sert une fois ; il n’existe pas de commande pour en régénérer : désactivez puis réactivez. « Désactiver » demande le mot de passe et un code. Si vous perdez à la fois l’application et les codes, l’administrateur peut réinitialiser votre mot de passe, ce qui désactive aussi la double authentification.
- **Connexions vérifiées** (section « Connexions ») : GitHub, Spotify, Twitch, Steam, Riot Games (depuis J49), YouTube, Bluesky, Reddit, Epic Games, Battle.net, Roblox, X, TikTok, AniList (depuis J57) et domaine, chacun prouvé par le service lui-même. La grille « Ajouter une connexion » ne montre que les services activés par l’administrateur, rangés par les filtres *Tous*, *Gaming*, *Réseaux & Création* et *Ouvert / Anime* ; si aucun ne l’est, une note le dit. Bluesky demande d’abord votre pseudo (`vous.bsky.social`, votre domaine ou votre DID). Dans l’application de bureau, la page du service affiche à la fin un code de 24 caractères à coller dans rcord. Chaque connexion a « Afficher les détails » (service, dates, interrupteur des détails publics) et « Actualiser », qui relit le nom, le pseudo ou le BattleTag. Riot Games affiche votre Riot ID exact `gameName#tagLine`, Battle.net votre BattleTag `Nom#1234` : sur votre profil, un bouton les copie pour vos amis. Tout lien vers un profil extérieur passe par la fenêtre « Vous quittez rcord ». Déconnecter un compte retire aussi l’autorisation chez le service quand il le permet.
- **Applications autorisées** (section « Connexions », J66a) : les sites et applications où vous vous êtes connecté avec rcord. Avant d’accepter, l’écran montre l’adresse exacte du site et chaque droit demandé ; « Adresse e-mail » et « Liste de vos serveurs » se décochent. « Autoriser » s’active après une seconde, pour qu’un double clic n’accorde rien. Un site ne lit jamais vos messages privés, vos conversations secrètes ni votre mot de passe. « Révoquer l’accès » coupe l’accès aussitôt, comme un changement de mot de passe. Ce que le site a déjà lu reste chez lui. Un compte protégé ne partage ni son adresse e-mail ni ses serveurs.
- **Applications personnelles** (section « Connexions », J66b) : les applications installées pour vous seul, 50 au plus. Installez-en une depuis sa fiche, *Découvrir* ou le lien de son auteur, puis tapez `/` ou faites un clic droit, « Applications » : ses commandes portent « App personnelle » et marchent dans vos salons, vos messages privés et vos groupes, jamais dans une conversation secrète. L’application ne reçoit que la commande lancée, vos identifiants publics et ceux du salon et du serveur ; un clic droit sur un message lui envoie aussi le texte de ce message. Une réponse publique porte « Utilisé par » et votre nom, et suit vos droits, comme un message de vous. Dans un salon où « Utiliser des applications externes » est retiré, vous êtes seul à la voir. « Désinstaller » la retire aussitôt de tous vos appareils.
- **Confidentialité** : « Exporter mes données (JSON) » télécharge `rcord-export-<identifiant>.json` : profil, compte, serveurs, relations, messages écrits non supprimés, liste des fichiers envoyés (sans les fichiers eux-mêmes), sessions et préférences. Aucun mot de passe, jeton ni secret n’y figure. Le bouton « Confidentialité & Données » du même encadré ouvre la page de confidentialité de l’instance : le texte écrit par son administrateur (ou, s’il n’en a pas écrit, un texte par défaut qui décrit ce que le serveur enregistre), les durées de conservation des messages, des fichiers et du journal d’audit (« illimitée » ou un nombre de jours), et des renvois vers l’export et la suppression du compte. La même page s’ouvre sans compte par le lien « Confidentialité & Données » de l’écran de connexion. Quand une durée de conservation est réglée, les messages ou fichiers plus anciens sont supprimés définitivement par le serveur, sans avertissement dans l’interface : ils ne sont plus là au prochain chargement.

Paramètres utilisateur, section « Confidentialité & Messagerie » (J20, renommée en J25) :

- **Qui peut m’envoyer un message privé** : « Tout le monde », « Membres de mes serveurs et amis » (réglage d’origine) ou « Amis seulement ». Le réglage vaut pour les nouvelles conversations ; celles déjà ouvertes restent dans votre liste.
- **Qui peut m’envoyer une demande d’ami** : « Tout le monde » (réglage d’origine), « Membres de mes serveurs » ou « Personne ». Avec « Personne », les demandes que vous envoyez restent acceptables.

Section « Mon compte » :

- **Mot de passe** : « Mot de passe actuel », « Nouveau mot de passe (8 à 128 caractères) », « Changer le mot de passe » ; vos autres sessions sont déconnectées.
- **Supprimer le compte** : mot de passe, « Supprimer mon compte », puis « Oui, supprimer mon compte ». Votre profil est anonymisé, vos messages restent signés « Utilisateur supprimé », vos sessions, relations, appartenances aux serveurs, préférences, envois en attente et avatar sont effacés, vous quittez vos groupes privés (les conversations à deux restent), et votre nom est libéré. La suppression est refusée tant que vous possédez un serveur : transférez-le ou supprimez-le d’abord.

Aucune donnée n’est envoyée à un service tiers par défaut. Les icônes de serveur et les images de liens saisies par les membres sont chargées depuis leur site d’origine.

### Compte protégé (J63b)

La case « Compte protégé, pour un adolescent » de l’inscription, ou l’interrupteur « Protéger ce compte » de « Paramètres », « Confidentialité » :

- les messages privés de personnes qui ne sont pas vos amis arrivent dans les demandes de messages, quel que soit l’autre réglage ;
- les médias sensibles sont masqués au départ, et « Tout afficher » n’est plus proposé ;
- les salons 18+ disparaissent, avec les événements du serveur qui s’y tiennent ;
- votre activité en cours et votre place dans les classements de parties d’un serveur ne sont montrées qu’à vos amis ; le résultat d’une partie reste écrit dans le salon où vous l’avez jouée ;
- rcord prévient avant chaque lien extérieur ;
- les sites à qui vous aviez donné votre adresse e-mail ou vos serveurs perdent leur accès aussitôt ; vous pouvez vous y connecter de nouveau, sans partager ces deux informations ;
- vos applications personnelles sont retirées ; vous pouvez les réinstaller.

rcord ne vérifie pas l’âge et n’enregistre que ce choix, jamais une date de naissance.

### Espace Famille (J63b)

« Paramètres », « Espace Famille ». Le lien se crée à deux, et rien n’est partagé avant l’accord de l’adolescent :

1. L’adolescent choisit « Créer un code » : un code et un QR code, valables 10 minutes et une seule fois.
2. Le parent le recopie ou le scanne sur son propre compte, puis « Envoyer la demande ».
3. L’adolescent lit la liste de ce qui sera partagé, puis « J’accepte de partager ce résumé » ou « Refuser ». Sans réponse, la demande expire au bout de 24 heures.

Le parent voit, pour aujourd’hui et les 7 jours d’avant, et jamais avant l’accord : le nom des nouveaux amis, le nom des serveurs rejoints et le type des changements de réglages de sécurité, avec le jour et sans l’heure, ainsi que le nombre d’appels privés vocaux et vidéo, sans dire avec qui ni à quelle heure. Il ne voit jamais un message, un fichier, un salon, une conversation secrète ni un correspondant. L’adolescent peut lire exactement le même résumé, et une icône près de son nom rappelle que le lien existe.

- **Rompre le lien** : l’un ou l’autre, à tout moment, sans mot de passe parental. L’autre personne en est avertie, et les données du lien sont effacées. Un nouveau lien repart de zéro.
- **À quel rythme** : un ami, un serveur ou un réglage apparaît tout de suite ; un parent qui relit souvent le résumé peut donc en deviner le moment. Les appels d’aujourd’hui ne sont comptés que le lendemain. Un jour commence à minuit, heure universelle, soit 1 h ou 2 h du matin en France.
- **Verrou** : le parent peut empêcher l’adolescent de retirer la protection de son compte. Le verrou tient tant que le lien existe. L’adolescent peut rompre le lien à tout moment, sans mot de passe parental : le parent en est averti aussitôt, et la protection du compte redevient modifiable.
- Un compte protégé ne peut pas être parent, et un compte ne peut pas être à la fois parent et adolescent. Trois parents au plus par adolescent, dix adolescents par parent.

L’export de vos données contient vos réglages, vos liens et ce qui est partagé.

## 18. Application de bureau Windows et accès par un lien

### Par un lien, dans un navigateur

Ouvrez l’adresse de votre serveur, par exemple `https://pi.tailnet.ts.net`. Le serveur sert lui-même l’interface complète : messages, voix, vidéo, partage d’écran, soundboard, fichiers et réglages, sans extension, module ni logiciel à installer. Le micro, la caméra, le partage d’écran et l’installation en application web exigent une page sécurisée : une adresse en `https://` (Caddy, ou le nom HTTPS que donne Tailscale) ou `http://localhost`. Depuis J15, le serveur ne répond plus du tout en `http://` à une autre machine : une adresse en `http://100.…` ou `http://192.168.…` affiche une erreur « HTTPS requis ».

### Installer l’application de bureau

1. Lancez `rcord_1.0.0_x64-setup.exe`. Il s’installe pour vous seul, dans `%LOCALAPPDATA%\rcord`, sans demander de droits d’administrateur.
2. L’installateur n’est pas signé : Windows SmartScreen peut afficher « Windows a protégé votre ordinateur ». Cliquez sur « Informations complémentaires », puis sur « Exécuter quand même ». Si l’administrateur de votre serveur vous a donné l’empreinte SHA-256 du fichier (affichée par `tools/scripts/build-windows-installer.ps1`), comparez-la avant avec `Get-FileHash rcord_1.0.0_x64-setup.exe` dans PowerShell.
3. L’assistant, en français, demande « Suivant », puis « Installer », puis « Suivant » et « Fermer ». La dernière page coche par défaut « Créer un raccourci sur le bureau » et le lancement de rcord. Un raccourci est aussi créé dans le menu Démarrer, et rcord apparaît dans « Paramètres », « Applications installées ».
4. Pour installer sans aucune question (raccourcis compris), lancez `rcord_1.0.0_x64-setup.exe /P` dans une invite de commandes.

L’installateur embarque l’amorceur de WebView2, le moteur web de Microsoft. Sur Windows 10 et 11 à jour, WebView2 est déjà présent et rien n’est téléchargé. S’il manque, l’amorceur le télécharge : il faut alors un accès à Internet.

Pour désinstaller : « Paramètres », « Applications installées », rcord, « Désinstaller » (ou `%LOCALAPPDATA%\rcord\uninstall.exe`). La désinstallation retire les raccourcis et le démarrage avec Windows ; la case « Supprimer les données de l’application » efface aussi les réglages gardés sur le poste. Vos sessions sont dans le Gestionnaire d’identification de Windows : déconnectez vos comptes avant de désinstaller, sinon leurs entrées restent (voir [desktop-install.md](desktop-install.md#désinstaller)).

Au premier appel, WebView2 peut demander l’autorisation d’utiliser le micro (puis la caméra) : acceptez. « Partager l’écran » ouvre la fenêtre de partage de rcord (section 11), qui capture elle-même l’écran ou la fenêtre choisis, sans rien injecter dans les autres programmes (jeux et anticheats compris) ; « Utiliser le sélecteur système » y reprend le sélecteur de WebView2. Un lien dans un message s’ouvre dans votre navigateur habituel ; la fenêtre de rcord ne le suit jamais.

`rcord.exe` seul marche aussi sans installation (WebView2 requis). Windows n’affiche les notifications de rcord de façon fiable qu’une fois l’application installée, car elles s’appuient sur le raccourci du menu Démarrer.

### Liens `rcord://` (J17)

L’installateur associe les liens `rcord://` à l’application, pour votre compte Windows seulement (clés `HKCU\Software\Classes\rcord`, sans droit d’administrateur) ; la désinstallation retire l’association. Un lien `rcord://invite/<code>` ouvert depuis un navigateur, un courriel ou « Exécuter » lance rcord, ou ramène la fenêtre déjà ouverte, et affiche la carte de l’invitation : il reste à cliquer sur « Accepter l’invitation ». Le code est cherché sur le serveur dont l’adresse est mémorisée dans l’application. `rcord.exe` lancé sans installation ne crée pas l’association. Tout autre lien `rcord://` est ignoré.

### Adresse du serveur

Au premier lancement, saisissez dans « Serveur » l’adresse HTTPS de votre serveur, par exemple `https://pi.tailnet.ts.net` (son nom HTTPS Tailscale) ou `https://chat.example.org`. Depuis J15, l’application refuse toute adresse en `http://` vers une autre machine que `localhost` ou `127.0.0.1`, avec un message, et ne la mémorise pas ; une adresse `http://` mémorisée par une version antérieure est oubliée au démarrage, avec un message. L’adresse reste mémorisée sur le poste : l’application n’a jamais besoin d’être recompilée. Pour en changer : paramètres utilisateur, section « Serveur », « Changer de serveur » ; rcord vérifie l’adresse, vous déconnecte et revient à l’écran de connexion.

### Zone de notification

Fermer la fenêtre ne quitte pas rcord (réglage « Réduire dans la zone de notification à la fermeture » de la section « Bureau », actif par défaut ; coupé, fermer la fenêtre quitte rcord) : il se range dans la zone de notification, à côté de l’horloge, et reste connecté (messages, notifications, appel en cours). Un clic sur son icône rouvre la fenêtre ; le clic droit ouvre le menu « Ouvrir rcord », « Couper le micro », « Mettre en sourdine » (pendant un appel) et « Quitter rcord ». Relancer rcord depuis le menu Démarrer ramène la fenêtre déjà ouverte. Si Windows refuse de la mettre devant, son bouton clignote dans la barre des tâches. Hors appel, rcord réduit fortement sa mémoire tant qu’il est caché.

### Raccourcis dans tout Windows

Pendant un appel, quand la fenêtre de rcord n’est pas au premier plan, la touche d’appuyer-pour-parler (onglet « Voix »), Ctrl+Maj+M (couper ou rétablir le micro) et, si vous lui en donnez un, le raccourci de sourdine marchent depuis n’importe quelle application ; les deux derniers se changent dans « Raccourcis clavier », un jeu compris. rcord passe par l’enregistrement de raccourcis standard de Windows, sans crochet clavier ni pilote. Le délai de relâchement réglé s’applique.

Ces touches sont alors réservées à rcord : les autres applications ne les reçoivent plus pendant l’appel. Choisissez donc une touche que vous ne tapez pas, comme F13 à F24 (souvent attribuables à un bouton de souris), Pause ou une touche du pavé numérique. Ctrl, Maj, Alt ou Windows seuls, la touche Menu et la touche « < » ne peuvent pas servir de raccourci global ; un avertissement l’indique alors dans les paramètres utilisateur, section « Bureau », et la touche ne marche que fenêtre au premier plan. Fenêtre au premier plan, la touche se comporte comme dans le navigateur.

### Notifications de Windows

Les notifications de rcord deviennent celles de Windows, avec les mêmes règles (niveaux par serveur et par salon, sourdine, « Ne pas déranger »). Un clic sur la notification tant qu’elle est affichée ramène rcord au premier plan et ouvre le salon ou la conversation. Depuis le Centre de notifications, le clic n’ouvre pas le salon concerné.

### Mini-overlay vocal (J24)

Paramètres utilisateur, section « Bureau », « Mini-overlay vocal » : cochez « Pendant un appel, afficher les participants dans une petite fenêtre en haut à gauche, au-dessus des jeux ». Pendant un appel seulement, une liste compacte affiche chaque participant avec son avatar rond, un anneau vert quand il parle, les pastilles « micro coupé » et « sourdine », et le badge violet « Chuchote ». L’overlay est une simple fenêtre Windows toujours au premier plan : rien n’est injecté dans le jeu (ni DirectX ni Vulkan), il reste compatible avec les anticheats comme Vanguard, Easy Anti-Cheat ou BattlEye. Il n’apparaît pas au-dessus d’un jeu en plein écran exclusif : choisissez dans le jeu le mode « fenêtré sans bordure ».

« Verrouiller l’overlay » (coché par défaut) : les clics le traversent vers le jeu et il ne prend jamais le focus. Décochez pour le déplacer à la souris (un cadre pointillé ambre apparaît), puis recochez : sa position est retenue sur ce poste.

### Sessions gardées dans le coffre de Windows

Le jeton de session de chacun de vos comptes est rangé dans le Gestionnaire d’identification de Windows. Paramètres utilisateur, section « Bureau », « Sessions de cet ordinateur » dit où il se trouve. Une copie des fichiers de rcord ne suffit plus à prolonger vos sessions ; un programme lancé sous votre compte Windows peut encore les lire. Si le coffre ne répond pas, rcord le dit, n’efface rien et réessaie tout seul. Revenir à une version plus ancienne de rcord demande de vous reconnecter. Détails : [desktop-install.md](desktop-install.md#le-coffre-de-windows).

### Démarrage avec Windows

Paramètres utilisateur, section « Bureau », « Lancer rcord au démarrage de Windows, réduit dans la zone de notification » : désactivé par défaut, pour votre compte Windows seulement.

## 19. Ce qui n’existe pas

- Application de bureau pour Linux ou macOS : seule l’application Windows existe. Le code compile sous ces deux systèmes, sans avoir été essayé.
- Interface entièrement en anglais : seuls le menu des paramètres, les dates et la lecture vocale suivent le choix « English ».
- Webhooks, robots, filtre AutoMod et automatisations personnalisées : les pages existent dans les paramètres du serveur mais décrivent ce que le serveur fait déjà, sans règle à créer.
- Dossier de thèmes %APPDATA%\rcord\themes : les thèmes restent dans le navigateur ou la vue WebView2 (IndexedDB et stockage local).
- Filtre de recherche « contient une mention » ; rappels et notifications des événements de serveur.
- Surnom propre à un serveur, sujet de salon, mode lent, limite de participants d’un salon vocal, emojis personnalisés (tous ajoutés depuis) : seuls manquent les fils dans les messages privés, et les réactions, pièces jointes et indicateur d’écriture dans le panneau d’un fil.
- Relais TURN : si votre réseau bloque l’UDP, la voix et la vidéo passent par le relais WebSocket du serveur rcord (section 10), avec une seule qualité vidéo. Ce relais lit le son et l’image, sauf dans un appel « Chiffré (expérimental) ».
- Vidéo directe de navigateur à navigateur : dans un salon en pair-à-pair, la vidéo passe par le serveur rcord.
- Son de l’ordinateur dans un partage, 1080p à 60 i/s.
- Appel vocal en message privé.
