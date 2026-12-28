# Parité — Format .rcordmod, packs de sons et mode sans échec étendu (J59-HS-a)

Fiche écrite avant l’intégration et relue ligne à ligne après. Discord n’a ni format de mod, ni pack de sons importable : il propose des **packs de sons d’événement** fournis par Discord (Halloween, Hiver), choisis dans une liste, des interrupteurs par son et des **thèmes** réservés à Nitro. Les clients modifiés (BetterDiscord, Vencord) sont contraires à ses conditions d’utilisation. La référence fonctionnelle de rcord est donc Discord pour le choix et le réglage des sons, et le besoin exprimé par les utilisateurs de Discord (sons personnalisables) pour le reste.

## Sources consultées

- `https://support.discord.com/hc/en-us/articles/28692828968215-Winter-Ringtone-and-Sounds-2025-FAQ` : Paramètres utilisateur › Notifications, liste « Event Sound Pack » ; « Discord Default » pour revenir aux sons d’origine ; ordinateur et navigateur seulement ; période limitée.
- `https://support.discord.com/hc/en-us/articles/27304636159895-Halloween-Event-2025-FAQ` : même liste pour le pack d’Halloween.
- `https://www.pcgamer.com/discord-snowsgiving-sounds-alerts-turn-off` : interrupteurs de chaque son dans Paramètres › Notifications › Sons, retour à « Discord Default ».
- `https://discord.com/blog/how-to-manage-your-discord-desktop-notifications` : réglages des notifications et des sons du bureau.
- `https://support.discord.com/hc/fr/community/posts/16545888714647-Adjustable-Customizable-Notification-sounds` : demande d’utilisateurs de sons personnalisés, non disponible sur Discord.

## 1. Choisir et régler les sons

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord : liste « Event Sound Pack » dans Paramètres › Notifications | Paramètres › Voix & Vidéo › Sons : résumé « Packs de sons » (sons remplacés, packs en pause en mode sans échec) et bouton « Gérer les packs de sons » vers l’onglet Packs de sons | adapté à rcord : les sons de rcord sont réglés dans Voix & Vidéo › Sons depuis J55-HS-a ; le résumé y renvoie |
| 1.2 | Discord : « Discord Default » rend les sons d’origine | désactiver tous les packs (interrupteur de chaque pack) ou le mode sans échec rend le son natif | identique |
| 1.3 | Discord : un seul pack d’événement actif | pile de 16 packs au plus, ordonnée par flèches ; le premier pack actif qui définit un son l’emporte, son natif sinon | adapté à rcord : packs créés par l’utilisateur, plusieurs peuvent se compléter |
| 1.4 | Discord : interrupteur par son | interrupteurs de J55-HS-a conservés ; chaque son remplacé porte « Remplacé par le pack « … » » | identique |
| 1.5 | Discord : packs fournis par Discord, aucun import | import d’un `.rcordmod`, créateur sans code, export | adapté à rcord : auto-hébergé, demande d’utilisateurs de Discord restée sans réponse |
| 1.6 | Discord : volume des sons suivant le volume général | limiteur à −1 dBTP puis volumes principal, de catégorie et de nuit de J55 ; égalisation de la sonie à −20 dBFS par pack | adapté à rcord : un fichier importé peut être bien plus fort qu’un son conçu par Discord |
| 1.7 | Discord : ordinateur et navigateur seulement | client web, bureau Tauri et téléphone (390×844) | adapté à rcord : même client partout |
| 1.8 | Discord : réglage lié au compte | packs gardés sur l’appareil, séparés par compte (une base IndexedDB `rcord-mods@<serveur>\|<compte>` chacun), synchronisés entre onglets | adapté à rcord : aucun envoi de fichiers au serveur, comme le CSS personnalisé ; choix « à valider » (section 8) |

## 2. Thèmes

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Discord : thèmes de couleur Nitro, sans import | thèmes CSS de J54 importés et exportés en `.rcordmod` (classe `theme`), « Exporter .css » gardé | adapté à rcord : pas de Nitro, partage de thèmes entre personnes |
| 2.2 | Discord : client modifié contraire aux conditions | mods déclaratifs seulement à J59-HS-a (classe `plugin` reconnue mais refusée à l’installation) ; depuis J59-HS-b, plugins JavaScript isolés dans leur propre onglet, voir `plugins-js.md` | adapté à rcord : modding prévu et borné |

## 3. Sécurité et mode sans échec

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Discord : aucun contenu tiers dans l’interface | zones protégées `data-rcord-protected` (connexion, sudo, passkeys, code QR, conversations secrètes, consentement, bandeau) que le CSS ne peut ni viser, ni masquer, ni recouvrir ; depuis l’audit 1, toute règle de thème est en plus tenue hors de ces zones et de leurs descendants (`fenceSelector`), un sélecteur de classe interne compris ; depuis l’audit 2, aussi hors de leurs ancêtres tant qu’elles sont affichées, avec les déclarations directes de `@scope`, les `@property`, les `@font-face` des familles de rcord (casse repliée comme dans Chrome) et les `@keyframes` du thème neutralisées ; depuis le 22 décembre 2026, aucune règle de thème ne s’applique du tout tant qu’un écran sensible est affiché (le bandeau d’essai du Marketplace excepté) : un champ de mot de passe, de phrase de récupération ou de code à usage unique suffit à le reconnaître, même quand le mot de passe est montré en clair, et ce qui montre un secret sans champ porte une étiquette (clé et QR Code de la double authentification, codes de secours, de vérification et de session d’appel, clés, jeton d’un robot, adresse d’un webhook) ; le thème est en pause, un avis le dit une fois, et il revient quand l’écran se ferme | adapté à rcord : un écran où l’on tape ou lit un secret garde l’apparence de rcord tant qu’il est affiché, même ouvert sous un thème déjà porté (depuis l’audit 2 R1) ; depuis S5, la zone de saisie des messages et son pourtour (`data-rcord-protected="compose"`) sont eux aussi hors de portée du CSS d’un thème, d’un mod de style ou d’un plugin, sans mettre le thème en pause : intérieur exclu de toute règle, héritage coupé, fond opaque, étiquette qui dit où part le texte ; sur ses ancêtres, un thème garde couleurs, fonds, bordures et marges, et perd ce qui cache, déplace, anime ou dessine (`HOST_DENIED`) ; pendant la frappe, `composeGuard.ts` compare la zone avec et sans le thème et le suspend s’il la recouvre, la cache, la réduit ou en efface le texte ; limite : SO-004, défaut de sécurité connu, suivi hors dépôt |
| 3.2 | Discord : redémarrer, réinstaller | `?safemode=1` (après une question), Ctrl+Maj+F12, bouton de garde, « Redémarrer en mode sans échec » dans Avancé et l’écran de modding | adapté à rcord |
| 3.3 | Discord : aucune | bandeau protégé du mode sans échec : liste des thèmes et packs actifs, suppression en deux temps, « Gérer les mods », « Quitter le mode sans échec » | adapté à rcord |

## 4. États, accessibilité, limites

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | États vide, chargement, erreur | « Aucun pack de sons », chargement, base locale indisponible, refus en français à l’import, limite de 16 packs et 64 Mio | identique |
| 4.2 | Clavier et lecteur d’écran | onglets au clavier (flèches), consentement en dialogue avec piège de focus et Échap, boutons libellés, axe sans violation sérieuse | identique |
| 4.3 | Limites | 100 entrées, ratio 20:1, 15 Mo décompressés, 1 Mo et 10 s par son (2 Mo et 15 s pour `call.incoming`), 256 Kio par fichier CSS ou JS | adapté à rcord : bornes du format |
| 4.4 | Hors ligne | import, création, écoute et export sans réseau | identique |
