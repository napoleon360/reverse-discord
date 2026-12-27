# Parité — Plugins JavaScript isolés (J59-HS-b)

Fiche écrite avant l’intégration et relue ligne à ligne après. Discord n’accepte aucun plugin dans son client : les clients modifiés (BetterDiscord, Vencord) injectent du JavaScript avec tous les droits de la page et sont contraires à ses conditions d’utilisation. Le seul code tiers que Discord exécute dans son client est celui des **Activités** (Embedded App SDK) : une iframe servie par `{clientId}.discordsays.com`, derrière un mandataire réseau et une CSP, avec un consentement OAuth2 avant tout accès au compte. Les commandes d’application et leurs réponses **éphémères** (« Seul·e vous pouvez voir ceci ») servent de référence pour `commands:register`. La référence fonctionnelle de rcord est donc l’Activité pour l’isolation et le consentement, la commande d’application pour les commandes, et le besoin des utilisateurs de clients modifiés pour le reste. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `https://docs.discord.com/developers/activities/development-guides/networking` : les Activités sont isolées derrière le mandataire Discord ; la CSP bloque toute requête hors du domaine de l’Activité (`blocked:csp`) ; « WebRTC is not supported » ; les données reçues du client ne sont pas fiables et doivent être échappées (`textContent`).
- `https://docs.discord.com/developers/activities/development-guides/local-development` : correspondances d’adresses (URL Mappings) déclarées dans le portail développeur.
- `https://docs.discord.com/developers/developer-tools/embedded-app-sdk` : SDK figé fourni à l’Activité, commandes `authorize` (fenêtre de consentement OAuth2 listant les portées) et abonnements à des événements (voix, activité, mise en page).
- `https://docs.discord.com/developers/topics/oauth2` : l’écran d’autorisation ne peut être sauté que si la personne a déjà accordé « the requested scopes » ; une portée nouvelle le ramène donc. Rien n’y décrit le retrait d’une seule portée par la personne.
- `https://docs.discord.com/developers/events/webhook-events` : « `APPLICATION_DEAUTHORIZED` is sent when the app is deauthorized by a user » ; l’événement ne cite aucune portée.
- `https://docs.discord.com/developers/interactions/application-commands` : nom de 1 à 32 caractères en minuscules, description de 1 à 100 caractères, noms uniques par application, 100 commandes globales au plus.
- `https://discord.js.org/docs/packages/discord.js/stable/MessageFlags:Enum` : drapeau `Ephemeral` (64), message visible seulement par l’auteur de l’interaction et non conservé entre les sessions.
- `https://support.discord.com/hc/en-us/community/posts/360056064111-A-proposal-to-solve-BetterDiscord` et `https://support.discord.com/hc/en-us/community/posts/360062579712-Allow-custom-modded-interface` : demandes d’utilisateurs d’un système de plugins officiel, restées sans réponse ; rappel que les clients modifiés enfreignent les conditions.

## 1. Installer et gérer

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord : aucun plugin ; BetterDiscord dépose des fichiers `.plugin.js` dans un dossier | Paramètres › Personnalisation CSS & Modding local › onglet « Plugins JavaScript (isolés) » : import d’une archive `.rcordmod` ou d’un script `.js` avec son `manifest.json` (deux fichiers choisis ensemble), réécrits en archive canonique puis vérifiés comme tout mod | adapté à rcord : modding prévu, même format et mêmes contrôles que les thèmes et packs |
| 1.2 | Activité : fenêtre d’autorisation OAuth2 listant les portées avant tout accès | fenêtre de consentement : nom, version, auteur, description, chaque permission en français avec son niveau (« Déclaratif, sûr » ou « Code JavaScript isolé »), taille, empreinte SHA-256, bouton « Inspecter le code source » | identique, enrichi : niveau de chaque permission et code lisible avant accord |
| 1.3 | Activité : une nouvelle portée demande une nouvelle autorisation | mise à jour qui ajoute une permission : le plugin passe « En pause » avec « Nouvelle permission à accepter. », la nouvelle permission est marquée « Nouvelle » ; bouton « Examiner les nouvelles permissions » | adapté à rcord : accord demandé pour toute permission nouvelle, comme pour une portée nouvelle ; en plus, le plugin est en pause jusqu’à la réponse, et l’accord ne couvre que les permissions affichées |
| 1.4 | Activité : autorisations révocables dans Paramètres › Applications autorisées | dialogue « Permissions » : un interrupteur par permission, retrait immédiat (le plugin est relancé sans elle) | adapté à rcord : retrait permission par permission ; la documentation de Discord ne décrit que le retrait de l’application entière |
| 1.5 | Discord : pas de liste de plugins | liste avec statut « Actif », « En pause » ou « Quarantaine », raison, état du chien de garde, permissions accordées, « Inspecter le code », « Permissions », « Journal », suppression en deux temps | adapté à rcord : fonction propre aux plugins |
| 1.6 | Discord : limites d’applications par serveur | 16 plugins et 64 Mio au plus par appareil | adapté à rcord : stockage local du navigateur |
| 1.7 | Activité : liée au compte | plugins gardés sur l’appareil (IndexedDB `rcord-plugins`), synchronisés entre onglets, arrêtés à la déconnexion et relancés pour le compte suivant | adapté à rcord : aucun code tiers envoyé au serveur ; choix « à valider » (section 8) |

## 2. Isolation

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Activité : iframe d’une autre origine | une iframe `sandbox="allow-scripts"` par plugin, origine opaque ; le code tourne dans un Worker créé dans cette iframe, pour qu’une boucle infinie ne fige pas l’interface | adapté à rcord : origine opaque au lieu d’un sous-domaine, aucun domaine tiers à héberger |
| 2.2 | Activité : CSP limitée au domaine de l’Activité | document servi par `GET /plugin-sandbox` (web) ou le schéma `rcord-sandbox` (bureau) avec sa propre CSP : `default-src 'none'`, `connect-src 'none'`, script par empreinte, `worker-src blob:`, `frame-ancestors` limité à rcord | identique, plus strict : aucun réseau du tout |
| 2.3 | Activité : réseau par le mandataire Discord | aucun réseau : `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `sendBeacon`, `WebTransport` neutralisés et figés avant le code du plugin | adapté à rcord : un plugin n’a besoin d’aucun serveur ; pas de mandataire à exploiter |
| 2.4 | Activité : « WebRTC is not supported » | `RTCPeerConnection`, `webkitRTCPeerConnection`, `RTCDataChannel` neutralisés, `connect-src 'none'` | identique |
| 2.5 | Activité : stockage propre à son domaine | dans l’iframe, `indexedDB`, `localStorage`, `sessionStorage` et les cookies lèvent `SecurityError` (origine opaque, scénario du jalon) et `caches` est retiré par l’amorce ; dans le Worker où tourne le code du plugin, `indexedDB.open` lève `SecurityError`, et `localStorage`, `sessionStorage`, `document` (donc les cookies), `cookieStore` et `caches` sont absents (mesuré dans Chrome par l’audit 2) ; mémoire locale par l’appel `storage.*` (64 Ko, clé `mod_kv:<id>`) | adapté à rcord : stockage borné et visible dans le journal |
| 2.6 | Activité : SDK figé, messages par `postMessage` | objet `rcord` gelé ; chaque message vérifie la fenêtre émettrice, l’origine `null`, un jeton de 256 bits, un schéma strict, la permission, le débit et la taille | identique |

## 3. Chien de garde

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Discord : aucune protection contre un client modifié qui fige l’interface | battement toutes les 500 ms ; plugin détruit s’il ne répond plus pendant 2 s, plante deux fois de suite, dépasse 30 appels par seconde (une réponse au battement sans battement en attente compte comme un appel) ou envoie plus de 64 Ko | adapté à rcord : fonction propre aux plugins |
| 3.2 | — | quarantaine gardée après redémarrage (jusqu’au rechargement seulement, et l’alerte le dit, si l’appareil ne peut pas l’enregistrer), notification « Plugin mis en quarantaine » signée du nom du plugin dans un cadre isolé et de son identifiant, avec « Gérer les plugins », bouton « Lever la quarantaine » | adapté à rcord : fonction propre aux plugins |
| 3.3 | — | onglet caché ou fenêtre principale ralentie : le battement se suspend au lieu d’accuser le plugin | adapté à rcord : évite les faux positifs |
| 3.4 | — | page tombée pendant que des plugins tournaient : aucun ne repart au rechargement, tous passent en quarantaine avec leur motif, l’alerte les nomme et conseille de les relancer un par un ; un rechargement, une fermeture, un navigateur tué ou restauré, un onglet mis en sommeil ou dupliqué n’en accuse aucun | adapté à rcord : fonction propre aux plugins |

## 4. Ce qu’un plugin peut faire

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Commande d’application : nom de 1 à 32 caractères en minuscules, description de 1 à 100 | `commands:register` : nom `mod-…` ou `…-mod` de 5 à 32 caractères, description de 100 caractères au plus, 8 commandes par plugin, menu `/` avec « Plugin X » | adapté à rcord : espace de noms réservé pour ne jamais masquer une commande native ou de robot |
| 4.2 | Réponse éphémère : visible seulement par l’auteur, non conservée | réponse « Visible uniquement par vous · plugin X · /commande », jamais envoyée au serveur, bouton « Ignorer », perdue au rechargement | identique |
| 4.3 | Commande inconnue de Discord : message envoyé tel quel | `/mod-…` sans plugin actif : refusée avec un message, rien n’est envoyé | adapté à rcord : évite de publier par erreur une commande destinée au plugin |
| 4.4 | Activité : abonnements aux événements de voix et d’activité | `events:voice` (connecté, micro, casque), `events:presence`, `events:activity`, `events:ui` (thème, visibilité) ; jamais l’audio ni le contenu des messages | identique, borné |
| 4.5 | Discord : pas de bouton tiers dans l’interface | `ui:toolbar-button` (barre d’en-tête), `ui:sidebar-panel` (bas de la liste des salons et des MP), `ui:status-badge` (barre utilisateur) : arbres JSON déclaratifs (texte, titre, badge, bouton, interrupteur, progression, liste, séparateur, icônes d’une liste blanche), rendus par Svelte sans `{@html}`, nom du plugin affiché | adapté à rcord : fonction propre aux plugins |
| 4.6 | Discord : notifications des applications par message | `notifications:toast` : texte brut, 3 par 10 s, titre « Notification d’un plugin » puis nom du plugin dans un cadre isolé et identifiant, abandonné sans le dire au plugin quand une zone protégée ou un champ secret (mot de passe, code à usage unique) est affiché | adapté à rcord : empêche l’hameçonnage par-dessus une saisie sensible |
| 4.7 | Packs de sons et thèmes (J59-HS-a) | `sounds:override` (sons embarqués seulement, limiteur), `theme:css` (assainisseur, garde des zones protégées, plafond commun de 256 Ko) | identique à J59-HS-a |
| 4.8 | Client modifié : accès complet aux messages, jetons et réglages | aucun appel pour lire ou envoyer un message, lire une clé, toucher un réglage de sécurité ou recouvrir une zone protégée | adapté à rcord : objectif du jalon |

## 5. États, accessibilité, interactions

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Discord : états vides et erreurs des listes | « Aucun plugin installé. » (scénario du jalon) ; chargement (« Chargement des plugins… »), base locale bloquée (message et « Réessayer »), archive endommagée (« réimportez le plugin »), bac à sable injoignable (« En attente », « Relancer ») : `tests/r2_mod_names.test.ts` ; hors ligne (« Plugins indisponibles hors ligne ») : même écran d’attente que les autres panneaux des réglages, sans essai propre | identique |
| 5.2 | Discord : clavier et lecteur d’écran | dialogues à piège de focus, Échap, rôles `switch`, `progressbar`, étiquettes « Plugin <identifiant> : … » sur chaque surface ; le nom, choisi par l’auteur, n’est jamais dans une étiquette. NVDA et le Narrateur : non essayés | identique |
| 5.3 | Discord : mobile | liste, dialogues et surfaces utilisables à 390×844 | identique |
| 5.4 | Mode sans échec (J59-HS-a) | `?safemode=1` (après une question), Ctrl+Maj+F12 ou le bouton : aucun plugin ne démarre ; le bandeau liste les plugins actifs et permet de les supprimer | identique à J59-HS-a, étendu |
| 5.5 | Conversations secrètes | commandes de plugin refusées dans une conversation secrète, réponses jamais affichées dans une zone protégée | adapté à rcord : le contenu chiffré ne passe jamais par un plugin |
| 5.6 | Recherche, boîte de réception, export | rien d’un plugin n’entre dans la recherche, la boîte de réception, les notifications du serveur ou l’export du compte | adapté à rcord : tout reste local à l’appareil |
| 5.7 | Mode streamer | les surfaces de plugin restent visibles ; aucun contenu sensible n’y transite | adapté à rcord : un plugin ne reçoit aucune donnée sensible à masquer |
