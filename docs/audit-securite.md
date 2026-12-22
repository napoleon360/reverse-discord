# Audit de sécurité offensif de rcord (J47a)

Audit en boîte blanche du dépôt `rcord` au commit `d4d3faf` (30 novembre 2026, après le jalon J46b), mené du point de vue d'un attaquant compétent qui dispose de tout le code source. Aucune ligne de code, de test, de configuration ni de migration n'a été modifiée ; ce document est le seul livrable.

## 1. Résumé exécutif

L'instance résiste bien aux attaques les plus graves que l'on attend d'une plateforme de discussion. Aucune faille critique n'a été trouvée :
- aucune prise de contrôle de compte sans prérequis ;
- aucune injection SQL ni XSS stockée ;
- aucune SSRF vers le réseau interne ;
- aucun moyen de faire stocker du texte clair dans une conversation secrète ;
- aucun contournement de l'administration réservée à l'hôte.

Les gardes transverses sont solides :
- en-têtes et CSP ;
- contrôle d'origine ;
- refus des champs privilégiés ;
- rotation stricte des jetons ;
- garde anti-SSRF avec épinglage DNS ;
- URL signées ;
- sanitizer CSS ;
- service des fichiers téléversés en `text/plain` ou `sandbox`.

Les faiblesses se concentrent sur trois familles :

1. **Permissions calculées au mauvais niveau ou sanctions mal conservées dans les serveurs.**
   - Un gestionnaire de salons s'ouvre les salons qui lui sont cachés (SEC-001).
   - Un gestionnaire du serveur s'attribue le rôle administrateur d'un robot (SEC-003).
   - L'exclusion temporaire se lève en quittant puis en revenant (SEC-005), et plusieurs routes l'ignorent (SEC-006).
   - Le droit « Parler » n'est jamais appliqué aux personnes (SEC-004).
2. **Déni de service peu coûteux sur un Raspberry Pi.**
   - Les places WebSocket sont prises avant toute authentification (SEC-002).
   - Le relais n'impose aucune cadence (SEC-015).
   - Le bus d'événements est amplifiable (SEC-016).
   - Une bombe GIF bloque le traitement d'image (SEC-017).
   - La file Argon2 est globale (SEC-018).
3. **Révocations et sanctions incomplètes.**
   - Un nom jumeau Unicode remet à zéro le verrouillage d'un autre compte (SEC-007).
   - Les robots d'un compte suspendu restent actifs (SEC-009).
   - La voix survit à la révocation d'une session (SEC-010).
   - Le blocage ne couvre pas toutes les écritures d'un MP (SEC-011).
   - La place au tableau blanc survit au bannissement (SEC-012).
   - La clé E2EE se remplace avec le seul jeton de session (SEC-008).

### 1.1 Synthèse par sévérité

| Sévérité | Nombre |
|---|---|
| Critique | 0 |
| Haute | 2 |
| Moyenne | 16 |
| Faible | 29 |
| Informationnelle | 19 |
| **Total** | **66** |

### 1.2 Liste des vulnérabilités

| Identifiant | Sévérité | Catégorie | Titre |
|---|---|---|---|
| SEC-001 | Haute | BFLA, élévation de privilèges, fuite de données | Un membre qui a « Gérer les salons » s'ouvre n'importe quel salon qui lui est caché |
| SEC-002 | Haute | déni de service | Les places des WebSockets (gateway, relais, voix des robots) sont prises avant toute authentification |
| SEC-003 | Moyenne | élévation de privilèges, BFLA | Un membre qui a « Gérer le serveur » s'attribue le rôle dédié d'un robot et devient administrateur |
| SEC-004 | Moyenne | BFLA, contournement d'une restriction de modération | Le droit « Parler » (`SPEAK`) n'est jamais appliqué aux personnes |
| SEC-005 | Moyenne | contournement de modération | L'exclusion temporaire et la sourdine serveur s'effacent en quittant puis en rejoignant le serveur |
| SEC-006 | Moyenne | contournement de modération, BFLA | L'exclusion temporaire et le règlement d'accueil sont appliqués route par route, et plusieurs chemins d'écriture les oublient |
| SEC-007 | Moyenne | authentification (force brute en ligne), usurpation de nom | Un nom « jumeau » Unicode remet à zéro le verrouillage progressif d'un autre compte |
| SEC-008 | Moyenne | cryptographie, authentification | La clé publique E2EE se remplace avec le seul jeton de session, et l'alerte côté correspondant est éphémère |
| SEC-009 | Moyenne | authentification, contournement de sanction | Les robots d'un compte suspendu par l'administration restent actifs |
| SEC-010 | Moyenne | authentification (révocation incomplète) | Révoquer une session ne coupe ni la voix ni le relais qu'elle a ouverts |
| SEC-011 | Moyenne | BFLA, contournement du blocage (harcèlement) | Le blocage n'empêche ni la modification, ni les réactions, ni les épingles dans un MP existant |
| SEC-012 | Moyenne | contournement de modération, fuite en direct | La place au tableau blanc survit à l'expulsion, au bannissement, au retrait d'un groupe et au blocage |
| SEC-013 | Moyenne | contournement de modération | AutoMod est contourné par le transfert de message et par les noms de fil |
| SEC-014 | Moyenne | BFLA, contournement de la hiérarchie | L'action « exclusion temporaire » d'AutoMod se configure avec « Gérer le serveur » seul, sans droit de modération ni hiérarchie |
| SEC-015 | Moyenne | déni de service (amplification) | Relais WebSocket : messages de contrôle sans aucune cadence et audio amplifié vers tout le salon |
| SEC-016 | Moyenne | déni de service (amplification) | Une rafale de présences sature le bus d'événements commun et déconnecte toutes les sessions sans reprise possible |
| SEC-017 | Moyenne | déni de service (bombe de décompression) | Bombe GIF : toutes les images d'une animation sont décodées avant le contrôle du budget de pixels |
| SEC-018 | Moyenne | déni de service | La file Argon2 globale est saturable par un attaquant réparti : toutes les connexions répondent 503 |
| SEC-019 | Faible | BFLA (défense en profondeur) | Plusieurs actions d'administration mutatrices échappent au mode sudo, dont une sauvegarde complète jamais élaguée par le serveur |
| SEC-020 | Faible | énumération de comptes, déni de service | Inscription `invite_only` : le nom pris est révélé et Argon2 tourne avant la validation du code |
| SEC-021 | Faible | authentification (oracle de mot de passe) | Le mot de passe actuel est vérifié sans verrouillage progressif sur les routes authentifiées |
| SEC-022 | Faible | effacement de traces (répudiation) | Le journal de sécurité de l'administration peut être vidé par un anonyme |
| SEC-023 | Faible | authentification (condition de course) | Compteurs anti-force brute lus puis écrits sans atomicité |
| SEC-024 | Faible | CSRF de liaison inversé | Un lien de départ de connexion transmis lie le compte externe de la victime au compte de l'attaquant (aggravation Spotify) |
| SEC-025 | Faible | fuite (reconnaissance du réseau interne) | Oracle DNS interne par la vérification de domaine, les flux RSS et les abonnements Web Push |
| SEC-026 | Faible | fuite d'informations | Le sujet des scènes privées et les sons joués dans un salon privé sont diffusés à toute la guilde |
| SEC-027 | Faible | BFLA, usurpation | Webhooks créés avec la permission du serveur dans des salons invisibles ou en lecture seule |
| SEC-028 | Faible | révocation absente, fuite | Les suivis de salons d'annonces ne sont jamais revérifiés |
| SEC-029 | Faible | élévation de privilèges locale | Le propriétaire d'un salon temporaire reçoit des droits qu'il n'a pas |
| SEC-030 | Faible | fuite entre niveaux du staff | Tout modérateur lit les extraits des signalements faits dans des salons qu'il ne voit pas |
| SEC-031 | Faible | déni de service (processeur, journal) | Aucune limite de débit par trame pour les sockets humaines ou non identifiées du gateway |
| SEC-032 | Faible | intégrité, fausse attribution | Les fichiers d'un transfert sont choisis par le client |
| SEC-033 | Faible | déni de service (fonctionnalité) | Les 16 places vocales de robots de l'instance sont monopolisables |
| SEC-034 | Faible | contournement de modération | La sourdine serveur ne coupe pas le « son de l'écran » |
| SEC-035 | Faible | contournement de quota (TOCTOU) | Quotas de stockage contrôlés sans réservation (course entre envois parallèles) |
| SEC-036 | Faible | déni de service, amplification de bande passante | Relais GIF public, sans cache, sur un seau global unique |
| SEC-037 | Faible | fuite | Une alerte AutoMod recopie le contenu de salons invisibles pour l'auteur de la règle |
| SEC-038 | Faible | BFLA | Automatisations : le salon de repli n'est pas contrôlé et rien n'est revérifié à l'exécution |
| SEC-039 | Faible | contournement de modération | Mots-clés AutoMod sans normalisation Unicode |
| SEC-040 | Faible | déni de service (requêtes coûteuses) | Recherche FTS5 : préfixes d'une lettre sur tout l'index de l'instance |
| SEC-041 | Faible | contournement de quota (course) | Plafonds d'applications et de webhooks comptés hors transaction |
| SEC-042 | Faible | déni de service (mémoire) | Cache des réponses éphémères plafonné en nombre et non en octets |
| SEC-043 | Faible | hameçonnage, interface trompeuse | Liens des embeds de robots, webhooks et flux ouverts sans la confirmation des liens masqués |
| SEC-044 | Faible | cryptographie (durcissement) | Clé privée d'identité E2EE extractible, sans confidentialité persistante, fichier de récupération en PBKDF2 à 310 000 itérations |
| SEC-045 | Faible | configuration, fuite de frappes, déni de service local | Des raccourcis globaux sur touches nues peuvent être imposés à l'application de bureau |
| SEC-046 | Faible | transport, fuite de secret | SDK TypeScript et Python : le jeton de robot part en clair vers une URL `http://` distante |
| SEC-047 | Faible | injection de chemin (adjoint confus) | SDK TypeScript : un segment `..` dans un identifiant change la route appelée |
| SEC-048 | Informationnelle | fuite de contenu E2EE vers l'hébergeur | Le texte déchiffré d'une conversation secrète déclenche des requêtes vers le serveur |
| SEC-049 | Informationnelle | cryptographie (intégrité face au serveur) | Un message non chiffré ou rejoué s'affiche sans distinction dans une conversation secrète |
| SEC-050 | Informationnelle | interface trompeuse | Un thème CSS importé peut dessiner une fausse invite |
| SEC-051 | Informationnelle | secrets côté client | Jetons stockés dans `localStorage` |
| SEC-052 | Informationnelle | authentification | Les appareils de confiance survivent au changement de mot de passe et à la 2FA |
| SEC-053 | Informationnelle | incohérence de confidentialité | Le statut Spotify ignore le réglage « Partager l'activité sur les serveurs » |
| SEC-054 | Informationnelle | usurpation de présence | Une activité Spotify vérifiée ne se distingue pas d'une activité déclarée |
| SEC-055 | Informationnelle | cryptographie | Les données associées des jetons OAuth ne lient pas le chiffré à sa colonne |
| SEC-056 | Informationnelle | révocation | Les liens signés de MP ne sont pas révoqués au retrait d'un groupe |
| SEC-057 | Informationnelle | fuite mineure | L'export RGPD donne le nom actuel des salons quittés ou devenus invisibles |
| SEC-058 | Informationnelle | contournement de réglage | La confidentialité des MP ne s'applique pas aux conversations déjà ouvertes (limite documentée) |
| SEC-059 | Informationnelle | cryptographie, configuration | Canal de contrôle serveur ↔ SFU rejouable pendant ±30 s (limite documentée, hors périmètre) |
| SEC-060 | Informationnelle | conception | L'intent `MESSAGE_CONTENT` est attribuable par le propriétaire du robot sans validation |
| SEC-061 | Informationnelle | moindre privilège | `rcord-voice` partage l'utilisateur système et tous les secrets du serveur |
| SEC-062 | Informationnelle | défense en profondeur | Application de bureau : pas de manifeste ACL des commandes, capture native acceptant toute fenêtre |
| SEC-063 | Informationnelle | configuration | Durcissement du déploiement (Docker, systemd, modèle d'environnement) |
| SEC-064 | Informationnelle | fuite locale | CLI : secrets en arguments et export écrit avec l'umask |
| SEC-065 | Informationnelle | SSRF côté robot | SDK : `ffmpeg` sans liste blanche de protocoles |
| SEC-066 | Informationnelle | sûreté mémoire (`unsafe`, robustesse) | Capture audio Windows : poignée d'événement fermée avant le rappel COM après un délai dépassé |

**Priorités de correction recommandées :**
1. SEC-001, puis SEC-003 : permissions de salon et rôles gérés.
2. SEC-002 : réserve WebSocket pré-authentification par adresse.
3. SEC-005 et SEC-006 : sanctions persistantes, intégrées au calcul des permissions.
4. SEC-004 : `SPEAK`.
5. SEC-007 : clé de verrouillage par identifiant de compte.
6. SEC-008 : sudo pour republier une clé E2EE.
7. SEC-009 et SEC-010 : révocation complète.

### 1.3 Périmètre et méthode

- **Cible** : tout le dépôt :
  - serveur `crates/rcord-server`, base `crates/rcord-db` (SQLite/sqlx), protocole `crates/rcord-proto`, SFU `crates/rcord-voice` ;
  - CLI et client natif ;
  - interface Svelte/TS `apps/desktop/ui` et application Tauri `apps/desktop/src-tauri` ;
  - SDK `sdk/ts` et `sdk/python` ;
  - déploiement `deploy/` et `tools/scripts/`.
- **Méthode** : analyse statique en boîte blanche.
  - Pour chaque route ou opcode, le chemin a été tracé de l'enregistrement au point d'arrivée : enregistrement, couches globales (`crates/rcord-server/src/app.rs`, fonction `router`), extracteur d'authentification (`AuthUser` ou `Caller`), contrôle de permission, requête SQL, diffusion gateway.
  - Neuf domaines ont été audités en parallèle par des sous-auditeurs. Les trouvailles de sévérité haute et moyenne ont ensuite été revérifiées ligne par ligne dans le code ; les trouvailles faibles et informationnelles reposent sur la passe d'un sous-auditeur, avec leurs lignes clés relues pour la plupart et toutes leurs références `fichier:ligne` contrôlées (fichier existant, ligne présente) au commit audité.
  - Les protections existantes ont été recherchées activement : handler, helpers, dépôt SQL, middlewares, tests e2e existants. Les candidats déjà bloqués ont été écartés.
- **Ce qui n'a pas été fait** : aucune instance n'a été lancée et aucune preuve de concept n'a été rejouée (contrainte : ne rien casser, ne rien modifier). Les débits et durées cités pour les dénis de service sont calculés à partir des constantes du code, pas mesurés.
- **Modèle de menace** (`SECURITY.md`) :
  - Attaquants : inconnus anonymes, membres, modérateurs, propriétaires de robots, sites tiers (CSRF/XSS), voleurs de jeton.
  - Hors périmètre : compromission de l'hôte, du compte système ou du proxy TLS. Les points qui l'exigent sont classés « Informationnelle ».
  - Les limites déjà documentées (`SECURITY.md` « Limites connues », `ETAT_PROJET.md` section 9) sont signalées comme telles et ne sont pas présentées comme des découvertes.
- **Échelle de sévérité** :

  | Sévérité | Ce qu'elle désigne |
  |---|---|
  | Critique | Prise de contrôle de compte ou d'instance, ou fuite massive, sans prérequis notable |
  | Haute | Accès non autorisé à des données privées d'autrui, élévation de privilèges, ou déni de service anonyme de toute l'instance depuis une seule adresse |
  | Moyenne | Fuite partielle, contournement d'une sanction ou d'une restriction, ou déni de service peu coûteux |
  | Faible | Durcissement manquant ou impact limité |
  | Informationnelle | Bonne pratique, ou accès hors périmètre requis |
## 2. Détail des vulnérabilités

Les vulnérabilités sont classées de la plus grave à la moins grave. Les chemins sont relatifs à la racine du dépôt ; les routes REST sont sous `/api/v1`. Sauf mention contraire, chaque trouvaille a été établie par lecture du code à `d4d3faf` et n'a pas été rejouée contre une instance (voir 1.3, Périmètre et méthode).

### 2.1 Sévérité haute

### SEC-001 — Un membre qui a « Gérer les salons » s'ouvre n'importe quel salon qui lui est caché

- **Sévérité** : Haute — **Catégorie** : BFLA, élévation de privilèges, fuite de données
- **Prérequis de l'attaquant** : membre d'un serveur qui détient `MANAGE_CHANNELS` au niveau du serveur, sans `ADMINISTRATOR`, et à qui `VIEW_CHANNEL` est retiré sur le salon visé (salon du staff, salon d'administration, ticket).
- **Localisation** :
  - `crates/rcord-server/src/api/roles.rs:606` (`require_sight`) : la vérification de visibilité ne s'applique qu'aux robots (`if !caller.is_bot() { return Ok(()); }`, l.611-613) ;
  - `crates/rcord-server/src/api/roles.rs:644` (`managed_or_owned`) : n'exige que `MANAGE_CHANNELS` au niveau du serveur ;
  - `crates/rcord-server/src/api/roles.rs:673` (`put_overwrite`), l.681-682 : `validated_overwrite` compare la surcharge demandée aux permissions **du serveur** (`guilds::member_permissions`), et non à celles du salon ;
  - `crates/rcord-server/src/api/roles.rs:592` (`validated_overwrite`) ;
  - même cause dans `delete_overwrite` (`crates/rcord-server/src/api/roles.rs:743`), `sync_permissions` (`crates/rcord-server/src/api/roles.rs:764`), `channels::update` (`crates/rcord-server/src/api/channels.rs:339`), `channels::remove` (`crates/rcord-server/src/api/channels.rs:404`) et `channels::reorder` (`crates/rcord-server/src/api/channels.rs:374`).
- **Description technique** : les permissions du serveur d'un membre contiennent `VIEW_CHANNEL` (droit par défaut de `@everyone`). Comme `validated_overwrite` accepte toute surcharge dont le champ `allow` est inclus dans ces permissions de serveur, un membre qui a `MANAGE_CHANNELS` peut poser sur un salon qu'il ne voit pas une surcharge « membre » qui lui accorde `VIEW_CHANNEL`. Les surcharges de membre étant appliquées en dernier (`crates/rcord-db/src/repos/roles.rs:115-117`), elle l'emporte sur le refus posé pour ses rôles. Discord, à l'inverse, calcule les droits de gestion **dans le salon** (sans `VIEW_CHANNEL`, aucun droit de salon ne subsiste) et n'autorise à accorder que ce que l'on détient dans ce salon. Les gardes voisines de rcord le font aussi : `forums::configure` (`crates/rcord-server/src/api/forums.rs:129-130`), `stage_channel` (`crates/rcord-server/src/api/stage.rs:54-55`), `announcements::follow` (`crates/rcord-server/src/api/announcements.rs:110`). La restriction de `require_sight` aux robots suit une recette documentée de J45 (`docs/etat/07-recettes.md:273`, `ETAT_PROJET.md:203` : « garde propre aux robots »), mais aucune décision n'autorise une personne à gérer un salon qu'elle ne voit pas : le cas humain n'a simplement pas été couvert.
- **Scénario d'exploitation** :
  1. `GET /api/v1/guilds/{g}/channels` liste aussi les salons cachés avec leur identifiant et leur nom (choix documenté, `ETAT_PROJET.md:405` : seul le sujet est vidé, `crates/rcord-server/src/api/channels.rs:265-274`).
  2. `PUT /api/v1/channels/{salon_caché}/overwrites/{mon_id}` avec `Authorization: Bearer <jeton>` et le corps `{"target_kind":"member","allow":1,"deny":0}` (bit `VIEW_CHANNEL` = `1 << 0`, `crates/rcord-proto/src/permissions.rs:7` ; les permissions se sérialisent en entier) : réponse 200.
  3. `GET /api/v1/channels/{salon_caché}/messages?limit=100` renvoie l'historique ; l'événement `CHANNEL_OVERWRITE_UPDATE` vide le cache de visibilité du gateway (`crates/rcord-server/src/gateway/dispatcher.rs:14-23`) et le direct suit.
  4. Variantes : `POST /api/v1/channels/{salon_caché}/sync-permissions` (le salon hérite d'une catégorie publique, donc s'ouvre à tous), `PATCH /api/v1/channels/{salon_caché}` avec `{"parent_id":"<catégorie publique>"}`, ou `DELETE /api/v1/channels/{salon_caché}` (destruction).
- **Impact réel** : lecture de tous les salons privés du serveur (staff, administration, tickets) et de leurs pièces jointes, exposition de ces salons à tout le serveur ou leur destruction. Le journal d'audit enregistre la surcharge, mais après coup.
- **Piste de correction structurelle** : la cause racine est que les routes de gestion de salon raisonnent au niveau du serveur. Rendre `require_sight` inconditionnel (humains compris) pour `put_overwrite`, `delete_overwrite`, `sync_permissions`, `update`, `remove`, et pour chaque salon déplacé par `reorder` ; valider `allow` **et** `deny` contre `roles::channel_permissions` du salon (on n'accorde ni ne retire que ce que l'on détient dans ce salon). Risques de régression : conserver l'exception du propriétaire d'un salon temporaire (`managed_or_owned` renvoie `owned`) ; l'administrateur et le propriétaire du serveur doivent rester couverts par le court-circuit `ADMINISTRATOR` ; l'interface ne doit plus proposer d'éditer un salon invisible ; ajouter un e2e « MANAGE_CHANNELS sans VIEW_CHANNEL → 404 » (aujourd'hui seul le robot est testé, `crates/rcord-server/tests/e2e/e2e_bots_webhooks_interactions.rs:1404-1470`).
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e existant pour un humain : aucun.

### SEC-002 — Les places des WebSockets (gateway, relais, voix des robots) sont prises avant toute authentification

- **Sévérité** : Haute — **Catégorie** : déni de service
- **Prérequis de l'attaquant** : anonyme, depuis une seule adresse IPv4 (ou un seul /64 IPv6). Variante : un compte quelconque.
- **Localisation** :
  - `crates/rcord-server/src/gateway/mod.rs:31` (`ws_handler`) : `state.ws_connections.clone().try_acquire_owned()` avant la mise à niveau ;
  - `crates/rcord-server/src/gateway/connection.rs:32` (`IDENTIFY_TIMEOUT` = 10 s) et l.790 (attente de l'`IDENTIFY`) ;
  - `crates/rcord-server/src/state.rs:114-115` et `crates/rcord-server/src/config.rs:240` (`RCORD_MAX_WS_CONNECTIONS`, 200 par défaut, une réserve pour le gateway et une autre partagée par le relais et la voix des robots) ;
  - `crates/rcord-server/src/gateway/relay.rs:572` (relais) et `crates/rcord-proto/src/relay.rs:6` (`RELAY_HELLO_TIMEOUT_MS` = 5 s) ;
  - `crates/rcord-server/src/gateway/bot_voice.rs:430` (voix des robots, même sémaphore que le relais) ;
  - `crates/rcord-server/src/middleware/rate_limit.rs:17-18` (seul frein : le seau général de 120 requêtes puis 20 par seconde et par adresse) ;
  - `crates/rcord-server/src/gateway/resume.rs:42` : `MAX_SESSIONS_PER_USER` n'évince que des sessions détachées, il ne refuse jamais une connexion.
- **Description technique** : chaque `GET /gateway` (mise à niveau WebSocket) prend une des 200 places globales **avant** l'authentification, puis le serveur attend l'`IDENTIFY` jusqu'à 10 secondes. Une requête sans en-tête `Origin` est admise (`websocket_origin_allowed`, voulu pour les clients natifs). Le seau HTTP par adresse laisse passer 120 mises à niveau d'un coup puis 20 par seconde : en régime établi, 20 × 10 s = 200 sockets tenus par une seule adresse, soit exactement le plafond. Le relais (`/api/v1/voice/relay`) et la voix des robots (`/api/v1/voice/bot`) partagent une seconde réserve de 200 places, tenues 5 s chacune avant le premier message. Aucun plafond par adresse ni par compte n'existe pour les humains (seuls les robots ont `BOT_GATEWAY_SESSIONS_MAX`).
- **Scénario d'exploitation** :
  1. Depuis une seule machine, ouvrir en boucle des connexions `GET /gateway` avec `Connection: Upgrade`, `Upgrade: websocket`, `Sec-WebSocket-Version: 13` et une clé quelconque, sans en-tête `Origin`, à 20 par seconde ; ne rien envoyer après le `HELLO`.
  2. Chaque socket garde sa place 10 s ; au bout de 10 s environ, les 200 places sont occupées en permanence.
  3. Tout client légitime qui (re)charge la page reçoit `503 Service Unavailable` sur `/gateway` : plus de messages en direct, de présences, d'appels ni de signalisation voix.
  4. Même procédé sur `/api/v1/voice/relay` et `/api/v1/voice/bot` : plus de média relayé pour les clients sans WebRTC et plus de voix pour les robots.
  5. Variante authentifiée, sans limite de durée : un compte envoie 200 `IDENTIFY` valides (`{"op":2,"d":{"token":"<jeton>"}}`) suivis de battements `{"op":1}`.
- **Impact réel** : indisponibilité totale du temps réel de l'instance pour un coût dérisoire (20 connexions par seconde depuis une seule adresse). Le modèle de menace de `SECURITY.md` cite explicitement l'épuisement du Pi 4.
- **Piste de correction structurelle** : ne compter une socket dans la réserve globale qu'une fois authentifiée : accepter la mise à niveau dans une petite réserve pré-authentification bornée par adresse (par exemple 4 sockets non identifiées par /64), avec un délai d'identification court (2 à 3 s), puis transférer la place vers la réserve authentifiée. Ajouter un plafond par compte humain à l'`IDENTIFY` (fermeture 4014) et séparer les réserves du relais et de la voix des robots. Risques de régression : plusieurs appareils d'un même compte, foyers derrière un NAT partagé (choisir un plafond par adresse assez large), vagues de reconnexion après redémarrage, tests e2e qui attendent un 503 au plafond (`docs/guide-admin.md:67` décrit le plafond).
- **Statut** : confirmé par lecture du code (débit calculé, non mesuré) ; limite documentée : non ; test e2e : aucun.

### 2.2 Sévérité moyenne

### SEC-003 — Un membre qui a « Gérer le serveur » s'attribue le rôle dédié d'un robot et devient administrateur

- **Sévérité** : Moyenne — **Catégorie** : élévation de privilèges, BFLA
- **Prérequis de l'attaquant** : membre qui détient `MANAGE_GUILD` (l'autorité exigée pour gérer les rôles, `crates/rcord-server/src/api/roles.rs:106-107`) et un rôle de position 2 ou plus, sur un serveur où le propriétaire ou un administrateur a installé un robot avec des permissions fortes.
- **Localisation** :
  - `crates/rcord-server/src/api/roles.rs:500-512` (`assignable`) : `can_grant` n'est exigé que d'un robot (`if actor.is_bot() && !authority.can_grant(role.permissions)`) ;
  - `crates/rcord-server/src/api/roles.rs:337-351` (`managed_role`) : seul le rang compte (`authority.outranks(role.position)`) ;
  - `crates/rcord-server/src/api/roles.rs:244-267` (`create_application_role`) : le rôle dédié reçoit toutes les permissions demandées quand l'installateur est propriétaire ou administrateur, et il est créé en **position 1**, donc sous tous les rôles.
- **Description technique** : l'attribution manuelle d'un rôle ne vérifie que la hiérarchie, ce qui est documenté (`ETAT_PROJET.md:959`). Le rôle d'un robot est placé tout en bas par conception (`ETAT_PROJET.md:986`). La combinaison des deux n'est pas couverte : tout gestionnaire de rôles surclasse le rôle d'un robot installé avec `ADMINISTRATOR` et peut se l'attribuer. Aucun marqueur « rôle géré » n'empêche l'attribution (`application_installs.role_id` n'est pas consulté). Les autres chemins (`authorize`, `may_delegate_role`) exigent pourtant `can_grant`.
- **Scénario d'exploitation** :
  1. Le propriétaire installe un robot : `POST /api/v1/applications/{app}/install` avec `{"guild_id":"<g>","permissions":2048}` (`ADMINISTRATOR` = `1 << 11`). Le rôle R est créé en position 1 avec `ADMINISTRATOR`.
  2. L'attaquant (rôle de position 5 avec `MANAGE_GUILD`) lit `GET /api/v1/guilds/{g}/roles` et repère R.
  3. `PUT /api/v1/guilds/{g}/members/{mon_id}/roles/{R}` répond `"ok"`.
  4. L'attaquant est administrateur du serveur : il voit tous les salons, échappe aux exclusions temporaires (`crates/rcord-server/src/api/moderation.rs:469-475`) et peut modérer tout membre placé sous lui.
- **Impact réel** : prise de contrôle du serveur (hors transfert de propriété) par un gestionnaire de rôles.
- **Piste de correction structurelle** : appliquer `authority.can_grant(role.permissions)` aux humains dans `assignable` (comme pour la création et la modification d'un rôle), ou marquer les rôles d'application comme gérés et non attribuables à la main (comportement de Discord). Risques de régression : le propriétaire et les administrateurs doivent rester libres ; la décision documentée de J32 sur l'attribution « par position » doit être reformulée ; garder l'e2e qui refuse ce cas aux robots (`crates/rcord-server/tests/e2e/e2e_j45_bots_modals_voice.rs:973-979`) et en ajouter un pour un humain.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle (les deux règles le sont séparément, pas leur combinaison) ; test e2e pour un humain : aucun.

### SEC-004 — Le droit « Parler » (`SPEAK`) n'est jamais appliqué aux personnes

- **Sévérité** : Moyenne — **Catégorie** : BFLA, contournement d'une restriction de modération
- **Prérequis de l'attaquant** : membre qui a `CONNECT` et `VIEW_CHANNEL` sur un salon vocal où `SPEAK` lui est refusé.
- **Localisation** :
  - `crates/rcord-server/src/api/voice.rs:66-67` (`join`) : seul `CONNECT` est exigé ;
  - `crates/rcord-server/src/gateway/voice_state.rs:65-67` (`VoiceState::muted`) : `self_mute || server_mute || stage_listener()`, sans `SPEAK` ; c'est la seule source du drapeau `mute` envoyé au SFU, du refus de `VOICE_SPEAKING` et du refus de la table de sons ;
  - `crates/rcord-server/src/gateway/voice_state.rs:1447-1451` (`reconcile`) : `SPEAK` n'est exigé que des robots ;
  - `crates/rcord-server/src/gateway/relay.rs:47` (`MemberFlags::of`) ;
  - `crates/rcord-voice/src/engine.rs:1227-1231` : le SFU ne coupe que sur `flags.mute`.
- **Description technique** : la recherche de `Permissions::SPEAK` dans tout le serveur, le SFU et la base ne trouve que les robots (`crates/rcord-server/src/gateway/bot_voice.rs:199`, `crates/rcord-server/src/gateway/voice_state.rs:1448`) et le statut vocal (`crates/rcord-server/src/api/voice_channels.rs:57`, `:246`). Le jeton vocal, l'offre SFU, le relais, l'opcode 13 (`VOICE_SPEAKING`) et `POST /voice/soundboard` ignorent donc ce droit. En pair-à-pair, l'événement `VoiceStateEvent` ne porte aucun drapeau de suppression : les autres clients ne peuvent pas couper la piste non plus.
- **Scénario d'exploitation** :
  1. L'administrateur pose `deny: SPEAK` (`16`) pour `@everyone` sur un salon « Annonces vocales » en gardant `CONNECT`.
  2. Le membre appelle `POST /api/v1/voice/join` avec `{"guild_id":"G","channel_id":"C"}` et reçoit un jeton SFU.
  3. `POST /api/v1/voice/sfu` avec `{"token":"…","sdp":"<offre audio>"}` : le SFU reçoit `mute:false` et route sa voix vers tout le salon.
  4. Variantes : relais WebSocket (`{"op":"hello","token":"…"}` puis trames binaires audio `0x01`), table de sons, opcode 13 `{"speaking":true}`.
- **Impact réel** : aucun salon « écoute seule » n'est possible pour des personnes ; toute personne connectable parle (SFU, relais et pair-à-pair).
- **Piste de correction structurelle** : calculer à l'admission un drapeau `speak_denied` dans `VoiceState`, l'inclure dans `muted()`, l'exposer dans `VoiceStateEvent` (champ `suppress`) pour le pair-à-pair, et le recalculer dans `reconcile` et `move_to` sans expulser les humains (seulement `apply_flags`, synchronisation SFU et annonce). Risques de régression : décider explicitement du cas des orateurs de conférence (scène), ne pas toucher aux appels privés, ajouter des e2e « deny SPEAK → trames rejetées » côté SFU et relais.
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e : aucun pour les personnes (`SPEAK` n'est testé que pour les robots).

### SEC-005 — L'exclusion temporaire et la sourdine serveur s'effacent en quittant puis en rejoignant le serveur

- **Sévérité** : Moyenne — **Catégorie** : contournement de modération
- **Prérequis de l'attaquant** : membre exclu temporairement (ou rendu muet/sourd côté serveur), disposant d'une invitation valide ; il peut la créer lui-même avant de partir, car la création d'invitation ne vérifie pas l'exclusion (voir SEC-006).
- **Localisation** :
  - `crates/rcord-db/migrations/0011_j5_moderation_admin.sql:10` et `crates/rcord-db/migrations/0010_voice_moderation.sql:1` : l'échéance `communication_disabled_until` et `server_mute`/`server_deaf` sont des **colonnes de `guild_members`** ;
  - `crates/rcord-db/src/repos/moderation.rs:200-224` (`timeout_of`, `set_timeout`) ;
  - `crates/rcord-db/src/repos/guilds.rs:223` : le départ supprime la ligne de membre ;
  - `crates/rcord-server/src/api/invites.rs:60-75` (`create`) : `require_member` seulement ;
  - `crates/rcord-db/src/repos/invites.rs:180-183` : le retour réinsère une ligne neuve (échéance `NULL`, `server_mute = 0`).
- **Description technique** : la sanction est stockée sur la ligne d'appartenance, qui disparaît au départ. Contrairement au bannissement (table `guild_bans`, revérifié par `crates/rcord-server/src/api/invites.rs:190` et le SQL de `crates/rcord-db/src/repos/invites.rs:167-169`), rien ne la conserve.
- **Scénario d'exploitation** :
  1. Avant ou pendant l'exclusion : `POST /api/v1/guilds/{g}/invites` avec `{"max_uses":1,"ttl_secs":300}` → `{"code":"c"}`.
  2. `DELETE /api/v1/guilds/{g}/members/me`.
  3. `POST /api/v1/invites/c` : nouvelle ligne de membre sans sanction.
  4. Si un règlement est actif : `POST /api/v1/guilds/{g}/screening/accept`.
  5. `POST /api/v1/channels/{c}/messages` répond 200.
- **Impact réel** : toute exclusion temporaire et toute sourdine serveur se lèvent en quelques secondes, sans modérateur ni trace d'audit ; seuls les rôles sont perdus.
- **Piste de correction structurelle** : déplacer les sanctions dans une table propre (`guild_member_sanctions (guild_id, user_id, until, mute, deaf)`), lue par jointure et purgée à l'expiration, ou refuser le retour tant qu'une sanction court. Risques de régression : `apply_timeout` répond aujourd'hui 404 pour un non-membre (à conserver ou non selon le choix) ; l'événement `GUILD_MEMBER_UPDATE` et le registre vocal doivent relire la nouvelle source ; migration des échéances en cours.
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e : aucun (le test d'exclusion ne fait jamais quitter le serveur).

### SEC-006 — L'exclusion temporaire et le règlement d'accueil sont appliqués route par route, et plusieurs chemins d'écriture les oublient

- **Sévérité** : Moyenne — **Catégorie** : contournement de modération, BFLA
- **Prérequis de l'attaquant** : membre exclu temporairement ou en attente du règlement ; pour le volet le plus grave, un modérateur exclu qui détient `MANAGE_WEBHOOKS`, `MANAGE_GUILD`, `KICK_MEMBERS`, `BAN_MEMBERS` ou `MANAGE_MESSAGES`.
- **Localisation** :
  - `crates/rcord-server/src/api/moderation.rs:87-99` (`require_participation`) : la seule garde, à appeler dans chaque handler ; `guilds::member_permissions` ignore l'échéance ;
  - chemins sans cette garde : `crates/rcord-server/src/api/webhooks.rs:51-59` et `:76` (création de webhook) puis `:175` (exécution) ; `crates/rcord-server/src/api/invites.rs:60` (invitations) ; `crates/rcord-server/src/api/threads.rs:182-188` (renommage et archivage d'un fil) ; modification d'un post de forum (`crates/rcord-server/src/api/forums.rs:456-470`) ; profil de serveur (`crates/rcord-server/src/api/profiles.rs:117-124`) ; gestion d'un salon temporaire par son propriétaire (`crates/rcord-server/src/api/channels.rs:345`, `crates/rcord-server/src/api/roles.rs:679`, `crates/rcord-server/src/api/roles.rs:748`, `crates/rcord-server/src/api/channels.rs:409`) ; actions de modération (`crates/rcord-server/src/api/moderation.rs:218-224`, `:298`, `:446`, `:673-681`), épinglage (`crates/rcord-server/src/api/reactions.rs:316-318`), suppression du message d'autrui (`crates/rcord-server/src/api/messages.rs:807-812`).
- **Description technique** : une exclusion ne retire aucune permission ; chaque route doit appeler `require_participation`. Les messages, réactions, votes, fils, posts, transferts, interactions, uploads et la voix le font ; les routes ci-dessus non. Incohérence interne : l'ajout d'emoji, d'autocollant ou de son (aussi sous `MANAGE_GUILD`) est gardé (`crates/rcord-server/src/api/emojis.rs:254`, `crates/rcord-server/src/api/stickers.rs:201`, `crates/rcord-server/src/api/sounds.rs:183`).
- **Scénario d'exploitation** :
  1. Le modérateur M (rang 3, `MANAGE_WEBHOOKS`) est exclu par l'administrateur A ; `POST /api/v1/channels/{c}/messages` lui répond 403 `40035`.
  2. `POST /api/v1/guilds/{g}/webhooks` avec `{"name":"Annonces","channel_id":"c"}` → webhook W.
  3. `POST /api/v1/webhooks/{W}/{jeton}` avec `{"content":"…"}` : le message est publié.
  4. M continue aussi de bannir, d'expulser, de purger des messages ou d'exclure d'autres membres placés sous lui, et peut créer des invitations (maillon de SEC-005).
- **Impact réel** : l'exclusion temporaire n'arrête ni un modérateur ni un membre outillé ; elle devient auto-levable par le départ et le retour.
- **Piste de correction structurelle** : intégrer l'exclusion et le règlement au **calcul des permissions** (un membre exclu ou en attente, ni propriétaire ni administrateur, est réduit à `VIEW_CHANNEL` et à la lecture), plutôt qu'une garde à répéter dans chaque handler ; à défaut, ajouter `require_participation` aux chemins listés. Risques de régression : garder les codes `40035` et `40079` attendus par l'interface ; la réconciliation vocale ; `role_preview` ne doit pas appliquer la réduction.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle (`ETAT_PROJET.md:800` liste les refus couverts, sans les webhooks, invitations ni la modération) ; test e2e : aucun avec un modérateur exclu.

### SEC-007 — Un nom « jumeau » Unicode remet à zéro le verrouillage progressif d'un autre compte

- **Sévérité** : Moyenne — **Catégorie** : authentification (force brute en ligne), usurpation de nom
- **Prérequis de l'attaquant** : anonyme si l'inscription est ouverte (sinon un compte) ; la victime a un nom qui contient `k`/`K` ou une lettre non ASCII à casse (`é`, `à`, `ç`, grec, cyrillique…).
- **Localisation** :
  - `crates/rcord-server/src/api/auth.rs:46-51` (`valid_username`) : `is_alphanumeric()` admet toute lettre Unicode ;
  - `crates/rcord-server/src/api/auth.rs:224-226` (`untrusted_login_key`) : `format!("login:{}", username.to_lowercase())`, pliage de casse **Unicode** de Rust ;
  - `crates/rcord-db/migrations/0001_users.sql:3` et `crates/rcord-db/src/repos/users.rs:99` : unicité et recherche par `COLLATE NOCASE`, qui ne plie **que l'ASCII** ;
  - `crates/rcord-server/src/api/auth.rs:288` : `lockouts::clear(pool, &key)` à chaque connexion réussie ;
  - `crates/rcord-server/src/api/auth.rs:323` : l'alerte n'est émise qu'à l'égalité exacte avec le seuil.
- **Description technique** : `"\u{212A}evin"` (K du signe kelvin, lettre majuscule) et `"kevin"` sont deux lignes distinctes pour SQLite, mais partagent la clé `login:kevin`. De même `Émile`/`émile`. Une connexion réussie sur le compte jumeau vide le compteur de la victime.
- **Scénario d'exploitation** :
  1. `POST /api/v1/auth/register` avec `{"username":"\u212Aevin","password":"<mot de passe conforme>"}` → 200.
  2. Quatre `POST /api/v1/auth/login` avec `{"username":"kevin","password":"<essai i>"}` → 401 `40061`, compteur `login:kevin` à 4.
  3. `POST /api/v1/auth/login` avec `{"username":"\u212Aevin","password":"<le sien>"}` sans `device_token` (pour rester sur la clé partagée) → 200 et remise à zéro de `login:kevin`.
  4. Recommencer : le seuil de 5 n'est jamais atteint, donc ni `40064` ni alerte « Tentatives de connexion bloquées ».
- **Impact réel** : le verrouillage par compte ne protège plus ces comptes ; seul reste le seau par adresse (30 puis 0,1 par seconde, environ 6 900 essais utiles par jour et par adresse, une tentative sur cinq servant à la connexion de remise à zéro, contre une centaine visée par compte). Contre un mot de passe faible mais conforme, c'est une prise de contrôle (les administrateurs restent protégés par leur TOTP obligatoire). Effet de bord de la même cause : des noms homographes coexistent (`kevin` et `K` kelvin + `evin`, `аlice` cyrillique) et permettent l'usurpation dans les demandes d'ami et les mentions.
- **Piste de correction structurelle** : clé de verrouillage fondée sur l'identifiant du compte quand il existe (`login:{user_id}`), clé par nom canonique (NFKC puis repli de casse complet) pour les noms inconnus ; colonne `username_canonical UNIQUE` pour refuser à l'inscription un nom dont la forme canonique est prise (ou restreindre les noms à `[a-z0-9_.-]`). Risques de régression : la migration doit détecter, sans renommer en silence, les comptes existants dont les formes canoniques entrent en collision ; ne jamais vider une clé partagée par plusieurs comptes ; la réponse doit rester identique pour un nom inconnu (pas d'énumération).
- **Statut** : confirmé par lecture du code (pliage Unicode argumenté par les tables Unicode, non exécuté) ; limite documentée : non ; test e2e : aucun (`brute_force_locks_the_account_after_five_failures_and_answers_alike`, `crates/rcord-server/tests/e2e/e2e_security_hardening.rs:734`, ne couvre pas les jumeaux).

### SEC-008 — La clé publique E2EE se remplace avec le seul jeton de session, et l'alerte côté correspondant est éphémère

- **Sévérité** : Moyenne — **Catégorie** : cryptographie, authentification
- **Prérequis de l'attaquant** : jeton d'accès volé (scénario prévu par `SECURITY.md`).
- **Localisation** :
  - `crates/rcord-server/src/api/e2ee.rs:89-117` (`publish`) : `AuthUser` et une limite de débit, sans mot de passe, TOTP ni fenêtre sudo ;
  - `apps/desktop/ui/src/lib/secretDm.ts:214-228` (`fetchPeerKey`) : `flagChanged` n'est levé que si la clé mémorisée diffère, puis `rememberPeerKey` enregistre aussitôt la nouvelle clé en tête ;
  - `apps/desktop/ui/src/lib/secretDm.ts:340` (`sendSecretMessage`) : le chiffrement vise la clé courante du serveur sans consulter l'état « changé ».
- **Description technique** : la promesse des conversations secrètes est que ni le serveur ni un voleur de session ne lisent les messages. Or un voleur de jeton peut publier sa propre clé publique ; le correspondant reçoit `E2EE_KEY_UPDATE`, voit une bannière acquittable, et ses messages suivants partent chiffrés vers la clé de l'attaquant. L'état « clé changée » ne vit qu'en mémoire : après un rechargement, la nouvelle clé est déjà mémorisée et l'alerte disparaît. Aucun état « clé vérifiée » persistant ne bloque l'envoi.
- **Scénario d'exploitation** :
  1. Avec le jeton volé : `PUT /api/v1/users/@me/e2ee-key` avec `{"public_key_jwk":{<clé P-256 de l'attaquant>}}` → 200.
  2. Le correspondant écrit ; son client chiffre vers la clé de l'attaquant.
  3. L'attaquant lit `GET /api/v1/dms/{id}/messages` avec le même jeton et déchiffre avec sa clé privée.
  4. La victime ne s'en aperçoit que si elle ouvre la conversation (état « conflit » sur ses propres appareils).
- **Impact réel** : un vol de session suffit à lire les futurs messages secrets du correspondant, ce que l'E2EE devait empêcher.
- **Piste de correction structurelle** : exiger une réauthentification (mot de passe, TOTP ou fenêtre sudo) sur `PUT /users/@me/e2ee-key` quand une clé existe déjà ; côté client, persister par pair la clé vue et son statut de vérification (IndexedDB), garder l'alerte jusqu'à acquittement explicite et bloquer l'envoi vers une clé changée tant que l'utilisateur n'a pas revérifié le code de sécurité. Risques de régression : la première publication et la restauration par fichier de récupération (`restoreRecovery`) ne doivent pas exiger sudo de façon bloquante ; prévoir le changement d'appareil légitime.
- **Statut** : confirmé par lecture du code (serveur et client) ; limite documentée : partielle (une seule clé par compte, avertissement « jamais vu dans l'interface ») ; test e2e : aucun.

### SEC-009 — Les robots d'un compte suspendu par l'administration restent actifs

- **Sévérité** : Moyenne — **Catégorie** : authentification, contournement de sanction
- **Prérequis de l'attaquant** : propriétaire d'au moins une application suspendu par un administrateur d'instance (`is_disabled`).
- **Localisation** :
  - `crates/rcord-db/src/repos/applications.rs:186-200` (`authenticate`) : seule la ligne du **compte robot** est vérifiée (`u.is_bot = 1 AND u.is_disabled = 0 AND u.deleted_at IS NULL`), pas celle du propriétaire (`applications.owner_id`) ;
  - `crates/rcord-server/src/api/admin.rs:375-381` (`cut_off`) : révoque les sessions humaines et la voix du compte, rien pour ses robots.
- **Description technique** : la suspension d'instance est la seule sanction globale. La suppression d'un compte appelle `applications::remove_owned` (`crates/rcord-server/src/api/account.rs:157`), la suspension non. L'extracteur `Caller`, la résolution du gateway et la revérification de session n'interrogent jamais le propriétaire.
- **Scénario d'exploitation** :
  1. Mallory possède un robot (jeton `B`) membre du serveur G.
  2. L'administrateur suspend Mallory (`PATCH /api/v1/admin/users/{mallory}` avec `{"is_disabled":true}` sous sudo).
  3. Mallory continue : `POST /api/v1/channels/{c}/messages` avec `Authorization: Bot B` est accepté ; `/gateway` avec `IDENTIFY {"token":"Bot B"}` aussi.
- **Impact réel** : un compte banni de l'instance garde sa capacité de nuisance (spam, harcèlement, actions de modération du robot) sans limite de durée, le jeton n'expirant pas.
- **Piste de correction structurelle** : joindre le propriétaire dans `applications::authenticate` (`JOIN users o ON o.id = a.owner_id AND o.is_disabled = 0 AND o.deleted_at IS NULL`) ; dans `cut_off`, fermer aussi les sessions gateway et vocales des robots possédés et annoncer leur révocation. Risque de régression : à la réactivation, les robots doivent refonctionner sans régénérer leur jeton.
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e : aucun.

### SEC-010 — Révoquer une session ne coupe ni la voix ni le relais qu'elle a ouverts

- **Sévérité** : Moyenne — **Catégorie** : authentification (révocation incomplète)
- **Prérequis de l'attaquant** : jeton d'accès volé, déjà utilisé pour rejoindre un salon vocal avant la révocation.
- **Localisation** :
  - `crates/rcord-server/src/gateway/connection.rs:889-892` : à la fermeture du gateway, la voix n'est quittée que si l'utilisateur n'a **plus aucune** connexion (`!presence::is_connected`) ;
  - `crates/rcord-server/src/gateway/relay.rs:619-621` : le relais authentifie la session une seule fois au `hello` ; sa boucle (`crates/rcord-server/src/gateway/relay.rs:766-774`) ne vérifie ensuite que l'état vocal de l'utilisateur ;
  - routes de révocation qui n'appellent pas `voice_state::leave` : `crates/rcord-server/src/api/security.rs:200-237`, `:287-290`, `:320-324`, `crates/rcord-server/src/api/account.rs:112-113`, `crates/rcord-server/src/api/notices.rs`, `revoke_notice_session` (« Ce n'était pas moi », déplacé d’`api/echo.rs` en J51d-2) ;
  - `crates/rcord-server/src/api/auth.rs:337-347` (`logout`) : pas d'annonce de révocation au gateway.
- **Description technique** : `VoiceState` n'est pas lié à la session qui l'a ouvert. Quand la victime révoque la session suspecte depuis une autre session encore connectée, l'état vocal survit et le relais (comme la session SFU) continue.
- **Scénario d'exploitation** :
  1. Avec le jeton volé T (session S_a) : `/gateway` + opcode 4 pour rejoindre le salon privé C, puis relais `{"op":"hello","token":T}`.
  2. La victime, connectée par S_v, clique « Ce n'était pas moi » ou appelle `DELETE /api/v1/auth/sessions/{S_a}`, ou change son mot de passe.
  3. Le gateway de S_a se ferme, mais `is_connected(victime)` reste vrai grâce à S_v : l'état vocal est conservé ; l'attaquant continue d'entendre et de voir C par le relais, et peut y parler au nom de la victime.
- **Impact réel** : la révocation, y compris après changement de mot de passe, ne chasse pas un voleur déjà en vocal.
- **Piste de correction structurelle** : lier `VoiceState`, la session SFU et le relais au `SessionId` d'origine ; sur `SESSIONS_REVOKED` (et à chaque tic de revérification du relais via `sessions::alive`), quitter la voix si la session porteuse n'est plus vivante ; annoncer la révocation dans `logout`. Risque de régression : la reprise du gateway sur la **même** session (la voix reste en attente pendant une reconnexion, comportement J30) ne doit pas couper la voix.
- **Statut** : confirmé par lecture du code (réaction de l'interface de la victime non vérifiée) ; limite documentée : non ; test e2e : aucun.

### SEC-011 — Le blocage n'empêche ni la modification, ni les réactions, ni les épingles dans un MP existant

- **Sévérité** : Moyenne — **Catégorie** : BFLA, contournement du blocage (harcèlement)
- **Prérequis de l'attaquant** : compte qui avait un MP 1:1 avec la victime avant d'être bloqué.
- **Localisation** :
  - `crates/rcord-server/src/api/dms.rs:132-140` (`writable_channel`) : appartenance et refus du compte système seulement ;
  - `crates/rcord-server/src/api/dms.rs:227-241` (`refuse_blocked`), appelée par l'envoi (`:957`), l'envoi chiffré (`:397`), la frappe (`:1275`), les votes (`:910`) et les appels (`:256`), mais **pas** par `edit` (`:1041-1052`), `react` (`:1144-1154`) ni `set_pinned` (`:1210-1218`).
- **Description technique** : le blocage laisse la conversation en place (voulu) ; les routes d'écriture secondaires ne consultent pas `friends::blocked_between`. La modification remplace aussi les mentions (`crates/rcord-db/src/repos/dms.rs:751-758`) et la boîte de réception ne filtre pas les auteurs bloqués (`crates/rcord-db/src/repos/inbox.rs:157-186`).
- **Scénario d'exploitation** :
  1. Alice bloque Bob (`PUT /api/v1/friends/{bob}/block`). Le MP D contient un ancien message M de Bob.
  2. `PATCH /api/v1/dms/D/messages/M` avec `{"content":"<texte de harcèlement> <@alice>"}` : `DM_MESSAGE_UPDATE` part vers Alice et la mention s'ajoute à sa boîte de réception.
  3. `PUT /api/v1/dms/D/messages/{msg d'Alice}/reactions/<emoji>` (jusqu'à 40 par 10 s), y compris avec un emoji personnalisé, donc une image choisie par Bob.
  4. `PUT`/`DELETE /api/v1/dms/D/pins/{id}` : Bob manipule les épingles d'Alice.
- **Impact réel** : le bloqué garde un canal de harcèlement vers sa victime (texte réécrit à volonté, mentions, images, épingles).
- **Piste de correction structurelle** : un accesseur commun pour toute écriture interactive d'un MP 1:1 (`writable_channel` suivi de `refuse_blocked`), utilisé par `edit`, `react` et `set_pinned`, et aussi par la jonction au tableau blanc d'un MP (voir SEC-012). Risques de régression : laisser permis le retrait de ses propres réactions et la suppression de ses propres messages ; ne pas étendre aux groupes (comportement Discord) ; ajouter un e2e dans `crates/rcord-server/tests/e2e/e2e_social.rs` (aujourd'hui seul l'envoi est testé, l.745-766).
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e : partiel (envoi seulement).

### SEC-012 — La place au tableau blanc survit à l'expulsion, au bannissement, au retrait d'un groupe et au blocage

- **Sévérité** : Moyenne — **Catégorie** : contournement de modération, fuite en direct
- **Prérequis de l'attaquant** : avoir rejoint un tableau blanc (`POST /api/v1/channels/{id}/whiteboard` ou `/dms/{id}/whiteboard`) avant la sanction, et garder son gateway ouvert.
- **Localisation** :
  - `crates/rcord-server/src/gateway/whiteboard.rs:164-175` (`Board::apply`) : seule la place compte ;
  - le hub n'est nettoyé qu'à la déconnexion totale (`crates/rcord-server/src/gateway/connection.rs:891`) et par le balayage d'inactivité (`crates/rcord-server/src/timers.rs:171`) ; aucun appel depuis l'expulsion/le bannissement (`crates/rcord-server/src/api/guilds.rs:362-374`), le blocage (`crates/rcord-server/src/api/friends.rs:232-233`) ni le retrait d'un groupe (`crates/rcord-server/src/api/dms.rs:715`).
- **Description technique** : `WHITEBOARD_OP` est livré en portée utilisateur, sans contrôle d'appartenance au moment de la diffusion. La documentation reconnaît que les droits sont figés à la jonction (`ETAT_PROJET.md:1367`), mais pas que l'expulsion ou le bannissement laissent la place.
- **Scénario d'exploitation** :
  1. Mallory rejoint le tableau du salon C.
  2. Elle est bannie (`PUT /api/v1/guilds/G/bans/{mallory}`) ; son socket reste ouvert.
  3. Elle reçoit toujours chaque `WHITEBOARD_OP` et `WHITEBOARD_PRESENCE`, et peut envoyer l'opcode 14 avec des tracés, ou un effacement complet si elle a ouvert le tableau.
- **Impact réel** : un membre sanctionné garde la lecture en direct d'un contenu privé et peut le vandaliser tant que le tableau vit (jusqu'à 2 heures d'inactivité).
- **Piste de correction structurelle** : méthodes `evict_guild_member` et `evict(channel, user)` sur le hub, appelées par le départ, l'expulsion, le bannissement, le retrait de groupe, le blocage et la réconciliation des permissions ; ne plus donner un droit de modération permanent à l'ouvreur. Risque de régression : ne pas fermer le tableau des autres participants ; garder la présence correcte.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle ; test e2e : aucun.

### SEC-013 — AutoMod est contourné par le transfert de message et par les noms de fil

- **Sévérité** : Moyenne — **Catégorie** : contournement de modération
- **Prérequis de l'attaquant** : membre ayant `SEND_MESSAGES` dans un salon d'un serveur doté de règles AutoMod.
- **Localisation** :
  - `crates/rcord-server/src/api/forwards.rs:123-134` (`deliver`) : le transfert crée un message au contenu vide portant un instantané `forwarded` ;
  - `crates/rcord-server/src/api/messages.rs:369-375` et `:504-513` (`screened_text`) : AutoMod ne reçoit que `content` et les textes d'embeds d'application, jamais `forwarded.content` ;
  - `crates/rcord-server/src/api/threads.rs:102` (création) et `:185` (renommage) : aucun appel à AutoMod pour le nom d'un fil, alors que les titres de post de forum sont filtrés (`crates/rcord-server/src/api/forums.rs:404`, `:472-486`).
- **Scénario d'exploitation** :
  1. Le serveur S bloque le mot X (ou les liens d'invitation externes).
  2. L'attaquant écrit « X … » dans ses Messages enregistrés (`POST /api/v1/dms/{saved}/messages`), ou dans un serveur sans AutoMod.
  3. `POST /api/v1/dms/{saved}/messages/{id}/forward` avec `{"channel_id":"<salon de S>"}` : le salon affiche le texte transféré en entier.
  4. Variante : `POST /api/v1/channels/{c}/messages/{m}/threads` avec `{"name":"<X>"}`.
- **Impact réel** : les règles par mot-clé, lien et invitation (blocage et sanctions) sont contournées, à raison de 10 transferts par minute.
- **Piste de correction structurelle** : dans `post`, ajouter `body.forwarded.content` (et `author_name`) au texte filtré, comme pour les embeds ; appeler `automod::screen` à la création et au renommage d'un fil. Risque de régression : ne pas filtrer à nouveau la recopie des annonces suivies (`crates/rcord-server/src/api/announcements.rs:370-381`), qui relève d'un choix produit et passe déjà par l'AutoMod de la cible.
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e : aucun.

### SEC-014 — L'action « exclusion temporaire » d'AutoMod se configure avec « Gérer le serveur » seul, sans droit de modération ni hiérarchie

- **Sévérité** : Moyenne — **Catégorie** : BFLA, contournement de la hiérarchie
- **Prérequis de l'attaquant** : membre qui a `MANAGE_GUILD` mais pas `MODERATE_MEMBERS`.
- **Localisation** :
  - `crates/rcord-server/src/api/automod.rs:137-150` (`create`) et `:89-108` (`checked_actions`) : `MANAGE_GUILD` suffit, quelle que soit l'action ;
  - `crates/rcord-server/src/api/automod.rs:412-420` : `apply_timeout(state, guild_id, None, …)` sans acteur ;
  - `crates/rcord-server/src/api/moderation.rs:469-475` : seule une cible `ADMINISTRATOR` est refusée ;
  - `crates/rcord-server/src/api/automod.rs:335-349` : seuls les auteurs ayant `MANAGE_GUILD` et le propriétaire sont exemptés.
- **Description technique** : la voie manuelle exige `MODERATE_MEMBERS` et la hiérarchie (`crates/rcord-server/src/api/moderation.rs:446`, `:451`) ; Discord impose aussi `MODERATE_MEMBERS` pour l'action d'exclusion d'AutoMod. Ici, un gestionnaire du serveur fabrique une règle qui exclut 24 h n'importe quel membre sans `MANAGE_GUILD`, y compris un modérateur mieux classé, et choisit ses cibles par les exemptions de rôles.
- **Scénario d'exploitation** : `POST /api/v1/guilds/{g}/automod/rules` avec `{"name":"x","enabled":true,"trigger_type":"keyword","trigger_metadata":{"keywords":["*e*"]},"actions":[{"type":"timeout","duration_secs":86400}],"exempt_role_ids":["<rôles à épargner>"]}` : chaque message contenant « e » d'un membre non exempté le réduit au silence 24 h ; le journal d'audit affiche l'acteur « système ».
- **Impact réel** : réduction au silence en masse ou ciblée de membres et de modérateurs supérieurs, hors hiérarchie.
- **Piste de correction structurelle** : exiger `MODERATE_MEMBERS` à la création et à la modification d'une règle qui contient l'action d'exclusion ; mémoriser le créateur et refuser à l'exécution une cible qu'il ne surclasse pas (même logique que `change_role` des automatisations). Risque de régression : les règles existantes créées par des non-modérateurs (les signaler plutôt que les supprimer).
- **Statut** : confirmé par lecture du code ; limite documentée : non ; test e2e : aucun sur la permission du créateur.

### SEC-015 — Relais WebSocket : messages de contrôle sans aucune cadence et audio amplifié vers tout le salon

- **Sévérité** : Moyenne — **Catégorie** : déni de service (amplification)
- **Prérequis de l'attaquant** : membre ayant `CONNECT` sur un salon vocal, ou participant d'un appel privé.
- **Localisation** :
  - `crates/rcord-server/src/gateway/relay.rs:757-761` : la branche texte (`control`) n'a pas de budget, contrairement aux trames binaires (`budget.admit`, l.740) ;
  - `crates/rcord-server/src/gateway/relay.rs:326-342` (`set_status`) et `:307-324` (`with_member`, qui appelle `announce`) ; `:139-158` (`announce`) : chaque bascule de `webrtc` change `relay_only` et renvoie `Peers` à **tous** les membres ;
  - `crates/rcord-server/src/gateway/relay.rs:449-475` : une trame audio part vers tous les auditeurs dès que l'émetteur se déclare sans WebRTC ;
  - `crates/rcord-proto/src/relay.rs:7` et `:15` : budget unique de 1,5 Mio/s par connexion, audio de 1 500 octets par trame.
- **Description technique** : (a) un client envoie en boucle `{"op":"status","webrtc":false}` puis `{"op":"status","webrtc":true}` ; chaque trame prend le verrou global des salons du relais et pousse un message `Peers` dans les N files (256 places, partagées avec le média, `try_send`) : le média légitime est évincé. (b) En se déclarant sans WebRTC au `hello`, un client fait relayer son audio à tous les participants au débit du budget vidéo, sans contrôle de durée Opus (contrairement aux robots, `crates/rcord-server/src/gateway/bot_voice.rs:358-388`).
- **Scénario d'exploitation** :
  1. Rejoindre un salon de N personnes, ouvrir le relais et envoyer `{"op":"hello","token":"…","webrtc":false}`.
  2. Variante (a) : boucle de messages `status` alternés, des milliers par seconde.
  3. Variante (b) : trames `01 00 <horodatage sur 8 octets> <1 490 octets>` à environ 1 000 par seconde : environ 1,5 Mio/s × (N − 1) sortent du Pi (environ 30 Mio/s pour 20 personnes).
- **Impact réel** : perte de l'audio et de la vidéo relayés du salon, contention du verrou qui dégrade tous les salons, saturation de la liaison montante du Pi (qui touche aussi l'API, le gateway et le SFU).
- **Piste de correction structurelle** : seau de jetons par connexion pour les messages texte (fermeture en cas d'abus) ; n'appeler `announce` que si l'état a changé ; file de contrôle séparée en « dernière valeur » pour ne jamais évincer le média ; budget par sorte de trame (pour l'audio, la règle des robots : environ 50 trames par seconde, débit d'une voix, durée Opus vérifiée par `opus_packet_duration_us`) ; verrou par salon. Risques de régression : `ScreenAudio` en stéréo ; envois légitimes de `status` et `watch` ; tests `crates/rcord-server/tests/e2e/e2e_voice_relay.rs`.
- **Statut** : confirmé par lecture du code (débits calculés, non mesurés) ; limite documentée : non ; test e2e : aucun.

### SEC-016 — Une rafale de présences sature le bus d'événements commun et déconnecte toutes les sessions sans reprise possible

- **Sévérité** : Moyenne — **Catégorie** : déni de service (amplification)
- **Prérequis de l'attaquant** : compte membre de nombreux serveurs (jusqu'à 200 possédés, rejoints sans plafond) ou ayant beaucoup d'amis.
- **Localisation** :
  - `crates/rcord-server/src/gateway/presence.rs:364-383` (`fan_out`) : un événement par serveur et par ami à chaque changement ;
  - `crates/rcord-server/src/config.rs:27` (`DEFAULT_GATEWAY_EVENT_BUFFER` = 1 024) : un seul canal `broadcast` pour toute l'instance ;
  - `crates/rcord-server/src/gateway/connection.rs:245-252` : sur `RecvError::Lagged`, la pompe s'arrête, puis `resume::close` (l.271) détruit la session au lieu de la détacher.
- **Description technique** : chaque pompe de session reçoit tout le bus puis filtre. Un utilisateur présent dans N serveurs produit N + amis événements par changement de statut ; les limites existantes (opcode 3 : 5 par 10 s ; `PUT /users/@me/status` : 10 par minute) ne bornent pas le nombre d'événements produits. Au-delà de 1 024 événements en retard, chaque session lente est fermée et doit refaire un `IDENTIFY` complet.
- **Scénario d'exploitation** : avec N ≈ 200 serveurs, alterner l'opcode 3 `{"op":3,"d":{"status":"dnd"}}`/`online` et des `PUT /api/v1/users/@me/status` ; plus de 1 024 événements partent en moins d'une seconde ; les sessions en retard reçoivent `Lagged`, sont fermées et se reconnectent toutes ensemble (`load_snapshot` coûteux en SQLite).
- **Impact réel** : déconnexions répétées de toute l'instance et charge SQLite élevée à chaque vague de reconnexion.
- **Piste de correction structurelle** : un seul événement par changement ciblé sur un ensemble d'utilisateurs calculé une fois (ou index serveur → sessions), seau d'événements par émetteur, et sur `Lagged` détacher la session (reprise possible) au lieu de la fermer. Risque de régression : ordre des événements après reprise ; mesure de la mémoire du bus.
- **Statut** : confirmé par lecture du code (course non mesurée, fermeture sans reprise certaine) ; limite documentée : partielle (`ETAT_PROJET.md:1366`, pour le tableau blanc seulement) ; test e2e : aucun.

### SEC-017 — Bombe GIF : toutes les images d'une animation sont décodées avant le contrôle du budget de pixels

- **Sévérité** : Moyenne — **Catégorie** : déni de service (bombe de décompression)
- **Prérequis de l'attaquant** : compte quelconque (avatar, bannière) ; pour une icône, une bannière ou un emoji de serveur, son propre serveur suffit.
- **Localisation** :
  - `crates/rcord-server/src/storage/media.rs:789-806` (`frame_count`) : `read_next_frame()` décode chaque image (jusqu'à 2 001, 64 Mio de mémoire par image) sans cumul de pixels ;
  - `crates/rcord-server/src/storage/media.rs:929` : appelée par `render` **avant** `composited_budget` (`:808`, vérifié seulement dans `resize_animation`, `:832-842`) ;
  - chemins `keep_animation: true` : `crates/rcord-server/src/api/profile_media.rs:68` (avatars, bannières, icônes, icônes de groupe, avatars d'application) et `crates/rcord-server/src/api/emojis.rs:239` ;
  - `crates/rcord-server/src/state.rs:27` (`IMAGE_JOB_SLOTS` = 2).
- **Description technique** : le chemin des pièces jointes (`copy_animation`, `crates/rcord-server/src/storage/media.rs:649-656`) cumule bien les pixels ; le chemin de rendu des images de profil compte d'abord toutes les images en les décodant, puis seulement refuse. `ETAT_PROJET.md:1626` affirme pourtant un contrôle « avant tout décodage ».
- **Scénario d'exploitation** :
  1. Fabriquer un GIF à écran logique 6 000 × 6 000 (36 Mpx, sous la limite de 40 Mpx), palette de 2 couleurs, des centaines d'images pleines unies (LZW les compresse à quelques dizaines de kilo-octets chacune) : environ 400 images dans 8 Mio.
  2. `POST /api/v1/users/@me/avatar` (multipart, `file=bombe.gif`) : `frame_count` décode environ 14 milliards de pixels avant que `composited_budget` ne réponde « trop grand ».
  3. Répéter avec avatar, bannière, emoji et icône (limites de 10 par 10 minutes chacune) pour tenir les deux créneaux occupés en continu.
- **Impact réel** : deux cœurs du Pi à 100 % ; tous les autres traitements d'image (pièces jointes, avatars, emojis, miniatures d'aperçu) attendent 20 s puis échouent en 503.
- **Piste de correction structurelle** : dans `frame_count`, lire `next_frame_info()` et vérifier le budget cumulé (toile × images et somme largeur × hauteur ≤ `GIF_MAX_TOTAL_PIXELS`) **avant** de décoder chaque image ; mieux, une seule passe partagée avec `copy_animation`. Risque de régression : les GIF légitimes à petite toile et nombreuses images doivent rester acceptés (même budget que `composited_budget`).
- **Statut** : confirmé par lecture du code (durée non mesurée) ; limite documentée : non (contredite par `ETAT_PROJET.md:1626`) ; test : le test unitaire `huge_canvases_with_many_tiny_frames_are_refused_before_compositing` ne couvre que des images de 1 × 1.

### SEC-018 — La file Argon2 globale est saturable par un attaquant réparti : toutes les connexions répondent 503

- **Sévérité** : Moyenne — **Catégorie** : déni de service
- **Prérequis de l'attaquant** : anonyme, disposant de nombreux /64 IPv6 (un /48 gratuit par un tunnel) ou d'environ 150 adresses IPv4.
- **Localisation** :
  - `crates/rcord-server/src/api/auth.rs:98-110` (2 hachages simultanés, file de 6, refus 503 `50004` au-delà) ;
  - `crates/rcord-server/src/api/auth.rs:259-263` : un nom inconnu coûte un hachage factice ;
  - `crates/rcord-server/src/middleware/rate_limit.rs:35-39` (palier de connexion par /64) et `crates/rcord-server/src/middleware/client_ip.rs:223-230`.
- **Description technique** : aucune capacité n'est réservée aux titulaires légitimes (appareils connus) ; un nom aléatoire n'est jamais verrouillé (clé neuve à chaque fois) ; aucun seau agrégé au /48.
- **Scénario d'exploitation** : depuis N ≈ 160 sous-réseaux /64, `POST /api/v1/auth/login` avec `{"username":"<nom aléatoire valide>","password":"x"}` (30 d'un coup puis 0,1 par seconde chacun) : environ 16 hachages par seconde soutenus, la file reste pleine.
- **Impact réel** : connexions, inscriptions, sudo par mot de passe, changement de mot de passe et activation de la 2FA impossibles pour toute l'instance pendant l'attaque (les sessions existantes et le rafraîchissement continuent).
- **Piste de correction structurelle** : réserver une place Argon2 aux requêtes qui présentent un jeton d'appareil reconnu (contrôle bon marché par `devices::owner`), ajouter un seau hiérarchique /64 puis /48, plafonner globalement les essais sur noms inconnus, et valider l'invitation avant de hacher (voir SEC-020). Risque de régression : CGNAT et réseaux partagés.
- **Statut** : confirmé par lecture du code (débit Argon2 sur Pi non mesuré) ; limite documentée : partielle (`ETAT_PROJET.md:1558` évoque l'attaquant réparti sans nommer le déni de service) ; test e2e : aucun.

### 2.3 Sévérité faible

### SEC-019 — Plusieurs actions d'administration mutatrices échappent au mode sudo, dont une sauvegarde complète jamais élaguée par le serveur

- **Sévérité** : Faible — **Catégorie** : BFLA (défense en profondeur)
- **Prérequis de l'attaquant** : jeton d'accès volé d'un administrateur d'instance (2FA active, fenêtre sudo fermée).
- **Localisation** : `crates/rcord-server/src/api/admin.rs:323` (`create_invite`), `:346` (`revoke_invite`), `:514` (`backup`) sans `require_sudo` (seules `update_privacy` `:262`, `update_settings` `:280`, `update_user` `:395`, `revoke_sessions` `:451`, `reset_password` `:468`, `delete_guild` `:498`, `purge` `:528` l'exigent) ; `crates/rcord-server/src/maintenance.rs:279` (`backup` : copie complète, aucune rotation côté serveur) ; `crates/rcord-server/src/api/discovery.rs:38-42` (vérification Découvrir sans sudo ni limite de débit) ; `crates/rcord-server/src/api/system_announcements.rs:43-45` (annonce ciblée sans sudo).
- **Description technique** : `SECURITY.md` énumère les actions soumises à sudo ; ces routes n'y figurent pas, mais elles permettent d'ouvrir l'inscription, de remplir le disque ou d'hameçonner au nom du compte officiel avec un simple jeton volé.
- **Scénario d'exploitation** : `POST /api/v1/admin/invites` avec `{"max_uses":10000,"ttl_secs":7776000}` (contourne `invite_only`) ; `POST /api/v1/admin/backup` répété (chaque appel copie la base et tous les fichiers dans `data/backups/`, et la rotation n'existe que dans `tools/scripts/backup.sh`, qui ne garde ensuite que les 7 copies les plus récentes, donc évince l'historique antérieur à la compromission) ; `POST /api/v1/admin/system-announcements` avec `{"title":"…","body":"…","target_user_id":"…"}` (message du compte officiel `rcord`).
- **Impact réel** : contournement de `invite_only`, saturation du disque du Pi, perte de l'historique des sauvegardes, hameçonnage crédible.
- **Piste de correction structurelle** : exiger sudo pour toute méthode autre que `GET` sous `/admin`, au niveau de l'extracteur `InstanceAdmin` ou du middleware d'audit ; faire tourner les sauvegardes côté serveur (N copies ou quota) ; limiter le débit des routes Découvrir. Risque de régression : relire les e2e d'administration ; l'interface rejoue déjà les refus `40058`.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-020 — Inscription `invite_only` : le nom pris est révélé et Argon2 tourne avant la validation du code

- **Sévérité** : Faible — **Catégorie** : énumération de comptes, déni de service
- **Prérequis de l'attaquant** : anonyme, sans code d'invitation valide.
- **Localisation** : `crates/rcord-server/src/api/auth.rs:166-182` (`register`) : le code n'est contrôlé que sur sa forme, puis `find_by_username` répond `"username already taken"` et `hash_blocking` tourne ; la validité réelle n'est vérifiée qu'à la fin par `instance::register_with_invite` (`crates/rcord-db/src/repos/instance.rs:405-438`).
- **Scénario d'exploitation** : `POST /api/v1/auth/register` avec `{"username":"alice","password":"<conforme>","invite_code":"x"}` : 400 « username already taken » si le compte existe, sinon un hachage Argon2 puis 403.
- **Impact réel** : un inconnu confirme l'existence de comptes d'une instance privée (ciblage de SEC-007 et SEC-021) et consomme des places Argon2 (SEC-018).
- **Piste de correction structurelle** : vérifier le code en lecture (existe, non expiré, `uses < max_uses`) avant la recherche du nom et le hachage ; même réponse pour « nom pris » et « code invalide » ; garder la consommation atomique dans `register_with_invite`.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-021 — Le mot de passe actuel est vérifié sans verrouillage progressif sur les routes authentifiées

- **Sévérité** : Faible — **Catégorie** : authentification (oracle de mot de passe)
- **Prérequis de l'attaquant** : jeton d'accès volé (1 h) ou de rafraîchissement volé (14 jours).
- **Localisation** : `crates/rcord-server/src/api/auth.rs:612-628` (`confirm_fresh`) et `crates/rcord-server/src/api/account.rs:76-89` (`require_password`) : ni `lockouts` ni alerte, seulement des fenêtres en mémoire (5 essais par 5 minutes pour le mot de passe, 10 pour `totp/setup`, 5 pour la suppression du compte) ; à comparer à `/auth/sudo` (`crates/rcord-server/src/api/auth.rs:575-603`), qui partage le verrouillage `sudo:{user}`.
- **Scénario d'exploitation** : `POST /api/v1/auth/totp/setup` avec `{"password":"<essai>"}` (403 si faux), en parallèle `POST /api/v1/auth/password` et la route de suppression : environ 4 300 essais par jour sans verrouillage ni alerte.
- **Impact réel** : un accès temporaire se transforme en connaissance du mot de passe (persistance, réutilisation ailleurs).
- **Piste de correction structurelle** : un seul `verify_current_password` partagé qui utilise la clé `sudo:{user}` (statut, échec, remise à zéro) et alerte au cinquième échec ; ou n'accepter que la fenêtre sudo. Risque de régression : l'interface envoie aujourd'hui `current_password` directement.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-022 — Le journal de sécurité de l'administration peut être vidé par un anonyme

- **Sévérité** : Faible — **Catégorie** : effacement de traces (répudiation)
- **Prérequis de l'attaquant** : anonyme.
- **Localisation** : `crates/rcord-server/src/middleware/hardening.rs:116-127` : la limite de 30 refus journalisés par minute porte sur l'adresse IP **complète** (et non sur le /64 comme le seau général) ; `crates/rcord-db/src/repos/security_log.rs:63-77` : file unique de 20 000 lignes, élaguée par l'identifiant le plus ancien, qui mélange refus, actions autorisées et promotions par l'hôte.
- **Scénario d'exploitation** : `GET /api/v1/admin/overview` sans `Authorization` (401 journalisé) en changeant d'adresse à l'intérieur d'un /64 : 20 000 lignes en une vingtaine de minutes ; l'élagage efface alors les actions d'administration et les promotions antérieures.
- **Impact réel** : la piste d'audit décrite par `SECURITY.md` peut être effacée par un flot anonyme.
- **Piste de correction structurelle** : clé `rate_network(ip)` plus un plafond global ; rétention séparée (élaguer d'abord les refus anonymes) ; agrégation des 401 anonymes. Risque de régression : le Panneau Admin pagine ce journal.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-023 — Compteurs anti-force brute lus puis écrits sans atomicité

- **Sévérité** : Faible — **Catégorie** : authentification (condition de course)
- **Prérequis de l'attaquant** : anonyme (connexion) ; jeton volé (sudo par code TOTP).
- **Localisation** : `crates/rcord-server/src/api/auth.rs:255-263` (statut lu avant Argon2, échec écrit après) ; `crates/rcord-server/src/api/security.rs:156-163` (second facteur) ; `crates/rcord-db/src/repos/lockouts.rs` et `crates/rcord-db/src/repos/throttle.rs`.
- **Scénario d'exploitation** : à chaque expiration du verrou, 8 `POST /auth/login` simultanés (la file Argon2 en laisse 8 en vol) ; jusqu'à 30 `POST /auth/sudo` avec `{"totp_code":"NNNNNN"}` simultanés, qui lisent tous le compteur avant la première écriture.
- **Impact réel** : les plafonds documentés (5 essais, 10 codes par 15 minutes) sont dépassés d'un facteur égal à la taille des rafales.
- **Piste de correction structurelle** : réserver l'essai avant de vérifier (`INSERT … ON CONFLICT DO UPDATE SET hits = hits + 1 RETURNING hits`), refuser au-delà du seuil, annuler en cas de succès ; ou un verrou en mémoire par compte. Risque de régression : tests de redémarrage des compteurs (`crates/rcord-server/tests/e2e/e2e_j15_hardening.rs:638`).
- **Statut** : mécanisme confirmé par lecture du code, ampleur non mesurée ; limite documentée : non.

### SEC-024 — Un lien de départ de connexion transmis lie le compte externe de la victime au compte de l'attaquant (aggravation Spotify)

- **Sévérité** : Faible — **Catégorie** : CSRF de liaison inversé
- **Prérequis de l'attaquant** : un compte quelconque et une victime qui suit un lien puis accepte l'écran de consentement du fournisseur.
- **Localisation** : `crates/rcord-server/src/api/connections.rs:119-155` (`authorize` : ticket créé pour le compte appelant) ; `:180-244` (`start_page`, sans authentification : lie le navigateur qui ouvre le lien au compte du ticket) ; `:340-346` (le cookie prouve seulement « même navigateur que la page de départ ») ; `crates/rcord-server/src/connections/activity.rs:124-143` (relevé Spotify toutes les 30 s).
- **Description technique** : la limite est documentée (`ETAT_PROJET.md:1142`). Deux aggravations ne le sont pas : le serveur de l'attaquant peut frapper un ticket neuf à chaque visite (`POST …/spotify/authorize` puis `302` vers `…/spotify/start?ticket=T`), donc le délai d'une minute ne protège pas ; et une connexion Spotify ainsi liée, avec « Afficher Spotify comme statut », fait lire au serveur l'écoute de la victime toutes les 30 s et l'afficher dans la présence de l'attaquant, le jeton de rafraîchissement prolongeant l'accès sans limite.
- **Scénario d'exploitation** : 1) page piégée qui appelle `authorize` avec le jeton de l'attaquant et redirige la victime vers la page de départ ; 2) la victime accepte l'application rcord officielle de l'instance ; 3) les jetons de la victime sont scellés sous le compte de l'attaquant ; 4) `PATCH /api/v1/users/@me/connections/{id}` avec `{"show_activity":true}`.
- **Impact réel** : badge vérifié usurpé (GitHub, Twitch) ; surveillance continue de l'écoute Spotify de la victime, qui ne peut révoquer qu'en retirant l'application chez Spotify.
- **Piste de correction structurelle** : supprimer le ticket transférable : sur le web, `authorize` (appelé avec `credentials: "include"`) pose lui-même le cookie de liaison et renvoie l'URL du fournisseur ; sur le bureau, le retour émet un code d'achèvement présenté par l'application avec son `Bearer`, et le serveur exige `appelant == propriétaire du flux`. À défaut, une page intermédiaire qui nomme le compte destinataire et demande un clic. Risques de régression : flux du bureau, Steam, assistant `approve` des e2e.
- **Statut** : confirmé par lecture du code ; limite documentée : oui (sans les aggravations) ; test e2e : aucun pour ce scénario.

### SEC-025 — Oracle DNS interne par la vérification de domaine, les flux RSS et les abonnements Web Push

- **Sévérité** : Faible — **Catégorie** : fuite (reconnaissance du réseau interne)
- **Prérequis de l'attaquant** : compte quelconque (Web Push, domaine) ; gérant de son propre serveur (flux).
- **Localisation** : `crates/rcord-server/src/connections/domain.rs:135-201` (`fetch_well_known`) : l'hôte de **redirection** ne passe que par `checked_addresses` (`:72-90`), qui résout avec le résolveur de l'instance sans `validated_domain` (noms courts et suffixes `.lan`, `.home`, `.internal` admis) ; `crates/rcord-server/src/api/connections.rs:461-470` (trois réponses distinguables) ; `crates/rcord-server/src/storage/unfurl.rs:232-245` et leurs messages repris en clair par `crates/rcord-server/src/api/feeds.rs:104` et `crates/rcord-server/src/api/push.rs:50`.
- **Scénario d'exploitation** : le fichier `/.well-known/rcord-verification.txt` d'un domaine de l'attaquant répond `302 https://nas.lan/` ; `POST /api/v1/users/@me/connections/domain/verify` répond `40094` (nom existant pointant vers le privé), `40093` « could not be reached » (NXDOMAIN) ou « record was not found » (nom public) ; même procédé avec `POST /api/v1/push/subscribe` et `{"endpoint":"https://nas.lan/x",…}`.
- **Impact réel** : énumération, un bit par requête, des noms du réseau local du Pi (routeur, NAS, baux DHCP). Aucune requête ne part vers une adresse privée.
- **Piste de correction structurelle** : appliquer `validated_domain` à chaque saut de redirection ; une seule erreur opaque pour « non public » et « injoignable » ; aligner le débit de la réactualisation d'un domaine sur celui de la vérification. Risque de régression : l'e2e `plain-redirect.org` attend `40094`.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-026 — Le sujet des scènes privées et les sons joués dans un salon privé sont diffusés à toute la guilde

- **Sévérité** : Faible — **Catégorie** : fuite d'informations
- **Prérequis de l'attaquant** : membre du serveur sans `VIEW_CHANNEL` sur le salon concerné, connecté au gateway.
- **Localisation** : `crates/rcord-server/src/api/stage.rs:126-134` (`announce` : `STAGE_STATE_UPDATE` en portée guilde, avec le sujet, les orateurs, le public et la file des demandes), alors que la lecture REST de la scène est réservée aux membres qui voient le salon ; `crates/rcord-server/src/gateway/voice_state.rs:1146-1147` (`VOICE_SOUNDBOARD` en portée guilde).
- **Description technique** : la règle documentée est que le sujet d'un salon n'est jamais envoyé à un membre qui ne le voit pas (`ETAT_PROJET.md:405`, appliquée au sujet des salons et au statut vocal, `ETAT_PROJET.md:797`). Le sujet d'une scène y échappe. Les noms des salons privés, eux, sont visibles de tous les membres par choix documenté (`ETAT_PROJET.md:405`) et ne sont pas retenus ici.
- **Scénario d'exploitation** : rester connecté en simple membre ; chaque mise à jour d'une scène privée (`PATCH` du sujet, demande de parole, passage sur scène) et chaque son joué dans un salon vocal privé arrivent en direct.
- **Impact réel** : fuite du sujet des conférences privées et de l'activité de la table de sons ; les états vocaux diffusés à toute la guilde sont, eux, une limite documentée (`ETAT_PROJET.md:1642`, `:1288`).
- **Piste de correction structurelle** : émettre `STAGE_STATE_UPDATE` en `GatewayEvent::channel` (ou une vue sans sujet pour la guilde, comme `announce_update` le fait pour les salons) et `VOICE_SOUNDBOARD` en portée salon. Risque de régression : l'indicateur « scène en direct » de la liste des salons pour les membres qui voient le salon.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle (états vocaux seulement).

### SEC-027 — Webhooks créés avec la permission du serveur dans des salons invisibles ou en lecture seule

- **Sévérité** : Faible — **Catégorie** : BFLA, usurpation
- **Prérequis de l'attaquant** : `MANAGE_WEBHOOKS` ou `MANAGE_GUILD` au niveau du serveur (humain ou robot).
- **Localisation** : `crates/rcord-server/src/api/webhooks.rs:51-59` (`require_manager` : permissions du serveur) et `:92-100` (`create` : le salon n'est contrôlé que pour son appartenance au serveur et son type) ; ni `require_channel_permission` ni `require_sight` (alors que la route accepte `Caller`) ; `list` montre aussi les webhooks des salons cachés (`:65-73`).
- **Scénario d'exploitation** : `POST /api/v1/guilds/{g}/webhooks` avec `{"name":"Annonces","channel_id":"<#staff caché ou #annonces en lecture seule>"}`, puis `POST /api/v1/webhooks/{id}/{jeton}` avec `{"username":"<pseudo d'un admin>","content":"…"}`.
- **Impact réel** : messages usurpés (nom et avatar libres, hors noms réservés) dans des salons privés ou en lecture seule, sans possibilité de lecture.
- **Piste de correction structurelle** : vérifier `VIEW_CHANNEL`, `SEND_MESSAGES` et `MANAGE_WEBHOOKS` au niveau du salon à la création (et `require_sight` pour un robot), filtrer `list` ; option : désactiver un webhook dont le créateur perd l'accès. Risque de régression : webhooks existants.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-028 — Les suivis de salons d'annonces ne sont jamais revérifiés

- **Sévérité** : Faible — **Catégorie** : révocation absente, fuite
- **Prérequis de l'attaquant** : avoir vu un salon d'annonces du serveur A et avoir `MANAGE_WEBHOOKS` dans un salon du serveur B.
- **Localisation** : `crates/rcord-server/src/api/announcements.rs:94-110` (vue contrôlée seulement à la création) ; `:279-286` (le relais ne revérifie pas le créateur du suivi) ; aucune route ne liste ni ne révoque les suiveurs côté source ; seule la conversion du salon purge les suivis (`:384-386`).
- **Scénario d'exploitation** : `POST /api/v1/channels/{ann_A}/followers` avec `{"target_channel_id":"<salon_B>"}` ; A bannit ensuite l'attaquant ou réserve le salon à un rôle ; chaque publication suivante est toujours recopiée dans le salon de B.
- **Impact réel** : fuite continue des annonces publiées après la restriction (la publication reste un geste volontaire).
- **Piste de correction structurelle** : revérifier l'accès du créateur dans `follows::for_source` à chaque relais, purger au bannissement, ajouter une gestion des suiveurs côté source.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-029 — Le propriétaire d'un salon temporaire reçoit des droits qu'il n'a pas

- **Sévérité** : Faible — **Catégorie** : élévation de privilèges locale
- **Prérequis de l'attaquant** : `CONNECT` sur un générateur de salons temporaires.
- **Localisation** : `crates/rcord-db/src/repos/temp_voice.rs:52-66` (surcharge initiale du propriétaire, non bornée par ses droits) ; `crates/rcord-proto/src/channel_tools.rs:86-93` (`temp_owner_grants` inclut `STREAM`, `MOVE_MEMBERS`, `PRIORITY_SPEAKER`).
- **Scénario d'exploitation** : sur un serveur où `@everyone` n'a pas `STREAM`, `POST /api/v1/voice/join` vers le générateur, puis opcode 4 avec `self_stream: true` : le partage d'écran est accepté ; `MOVE_MEMBERS` dispense en plus de la limite d'utilisateurs.
- **Impact réel** : partage d'écran et voix prioritaire hors de la politique du serveur.
- **Piste de correction structurelle** : limiter la surcharge du propriétaire à `temp_owner_grants() & droits effectifs sur le générateur | VIEW_CHANNEL | CONNECT`.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle (`ETAT_PROJET.md:799`).

### SEC-030 — Tout modérateur lit les extraits des signalements faits dans des salons qu'il ne voit pas

- **Sévérité** : Faible — **Catégorie** : fuite entre niveaux du staff
- **Prérequis de l'attaquant** : l'un des droits `MANAGE_MESSAGES`, `KICK_MEMBERS`, `BAN_MEMBERS` ou `MODERATE_MEMBERS`.
- **Localisation** : `crates/rcord-server/src/api/moderation.rs:611-634` (`require_moderator` puis liste complète) ; le DTO `Report` expose `message_content` (`crates/rcord-proto/src/moderation.rs:359`).
- **Scénario d'exploitation** : `GET /api/v1/guilds/{g}/reports` renvoie le contenu des messages signalés dans des salons cachés au lecteur.
- **Impact réel** : fuite partielle de messages de salons privés vers des modérateurs de rang inférieur.
- **Piste de correction structurelle** : filtrer avec `visible_channel_ids` comme les signets, rappels et boîte de réception, ou masquer l'extrait quand le salon n'est pas visible.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-031 — Aucune limite de débit par trame pour les sockets humaines ou non identifiées du gateway

- **Sévérité** : Faible — **Catégorie** : déni de service (processeur, journal)
- **Prérequis de l'attaquant** : anonyme (pendant les 10 s qui précèdent l'`IDENTIFY`) ou compte quelconque.
- **Localisation** : `crates/rcord-server/src/gateway/connection.rs:815-830` : chaque trame est analysée en JSON (jusqu'à 64 Kio) et une trame invalide produit un `warn!("invalid gateway frame")` ; la limite `BOT_GATEWAY_FRAME_LIMIT` ne vise que les robots.
- **Scénario d'exploitation** : sur `/gateway`, envoyer en continu des trames de 64 Kio invalides ou `{"op":99}` ; sans authentification, la socket tombe après 10 s et il suffit de la rouvrir ; l'effet se multiplie par le nombre de sockets (SEC-002).
- **Impact réel** : processeur du Pi occupé par l'analyse JSON et journal qui gonfle, hors du limiteur HTTP.
- **Piste de correction structurelle** : seau par connexion appliqué avant l'analyse (fermeture `4008`), calibré pour laisser passer la signalisation WebRTC légitime ; journalisation échantillonnée des trames invalides.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-032 — Les fichiers d'un transfert sont choisis par le client

- **Sévérité** : Faible — **Catégorie** : intégrité, fausse attribution
- **Prérequis de l'attaquant** : voir un message source qui contient au moins un fichier.
- **Localisation** : `crates/rcord-server/src/api/forwards.rs:113-118` : seul le **nombre** de fichiers est comparé à la source.
- **Scénario d'exploitation** : téléverser une image U, puis `POST /api/v1/channels/C/messages/M/forward` avec `{"channel_id":"T","attachment_ids":["U"]}` où M (d'Alice) contenait un fichier : le salon T affiche « Transféré — Alice » suivi de l'image de l'attaquant.
- **Impact réel** : un fichier faussement attribué à l'auteur du message source (l'en-tête nomme toutefois le transféreur).
- **Piste de correction structurelle** : recopier côté serveur les pièces jointes de la source et ignorer les identifiants fournis, ou comparer taille, type et empreinte.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle (`ETAT_PROJET.md:1250` : recopie par le client).

### SEC-033 — Les 16 places vocales de robots de l'instance sont monopolisables

- **Sévérité** : Faible — **Catégorie** : déni de service (fonctionnalité)
- **Prérequis de l'attaquant** : deux comptes (10 applications au plus chacun) et un serveur à soi avec 8 salons vocaux.
- **Localisation** : `crates/rcord-server/src/gateway/voice_state.rs:310-321` (`bots_crowd` : plafond global `BOT_VOICE_PER_INSTANCE`, aucun plafond par propriétaire) ; un robot dont le gateway reste connecté n'est jamais considéré comme orphelin (`crates/rcord-server/src/gateway/voice_state.rs:576-589`).
- **Scénario d'exploitation** : 16 robots envoient l'opcode 4 vers les salons de l'attaquant et gardent leur gateway ouvert : tout autre robot de l'instance reçoit `40088`.
- **Impact réel** : voix des robots indisponible pour les autres propriétaires, sans limite de durée.
- **Piste de correction structurelle** : plafond par propriétaire et libération d'une place sans session `/voice/bot` 60 s après le ticket. Risque de régression : robot de musique légitimement en pause.
- **Statut** : confirmé par lecture du code ; limite documentée : non (le plafond l'est, pas le monopole).

### SEC-034 — La sourdine serveur ne coupe pas le « son de l'écran »

- **Sévérité** : Faible — **Catégorie** : contournement de modération
- **Prérequis de l'attaquant** : membre avec `STREAM`, rendu muet par un modérateur mais pas déconnecté.
- **Localisation** : `crates/rcord-voice/src/engine.rs:1554-1567` (la publication est autorisée par `flags.allows(source)`, sans test de sourdine pour la piste audio d'écran) ; `crates/rcord-server/src/gateway/relay.rs:423-447` (même chose pour les trames `ScreenAudio`) ; `docs/protocol/voice.md` annonce pourtant que le SFU cesse de relayer le son d'un participant muet.
- **Scénario d'exploitation** : `PATCH /api/v1/voice/state` avec `{"self_stream":true}`, puis renégocier une publication `{"source":"screen","track":"audio"}` alimentée par un câble audio virtuel qui porte le micro.
- **Impact réel** : une voie audio reste ouverte vers les spectateurs de l'écran malgré la sourdine.
- **Piste de correction structurelle** : transmettre au SFU la sourdine serveur séparément de la sourdine volontaire et l'appliquer à `ScreenAudio` (SFU et relais). Risque de régression : ne pas couper le son d'écran de quelqu'un qui a seulement coupé son propre micro.
- **Statut** : confirmé par lecture du code ; intention de conception incertaine ; limite documentée : non.

### SEC-035 — Quotas de stockage contrôlés sans réservation (course entre envois parallèles)

- **Sévérité** : Faible — **Catégorie** : contournement de quota (TOCTOU)
- **Prérequis de l'attaquant** : compte quelconque, sur une instance où un quota est fixé (aucun par défaut).
- **Localisation** : `crates/rcord-server/src/api/uploads.rs:442` (`limit` calculé avant l'écriture en flux) ; le compteur n'augmente qu'à l'`INSERT` (`:584`, déclencheur de la migration `0011`) ; `count_pending` lu hors transaction (`:537-542`).
- **Scénario d'exploitation** : avec un quota restant R, lancer simultanément jusqu'à 30 `POST /api/v1/uploads` de taille R : tous passent et l'empreinte dépasse le quota de (N − 1) × R ; idem pour le quota de l'instance.
- **Impact réel** : dépassement borné du quota personnel ou d'instance, remplissage de la carte SD du Pi.
- **Piste de correction structurelle** : réserver la taille admise dans un compteur atomique (utilisateur et instance) avant le flux, libérée par une garde ; ou un à deux envois simultanés par compte ; `count_pending` dans la transaction d'insertion ; délai de lecture du corps sur `/uploads`.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-036 — Relais GIF public, sans cache, sur un seau global unique

- **Sévérité** : Faible — **Catégorie** : déni de service, amplification de bande passante
- **Prérequis de l'attaquant** : un jeton de média GIF (obtenu par n'importe quel compte via `GET /api/v1/gifs/search`), puis anonyme ; GIPHY activé.
- **Localisation** : `crates/rcord-server/src/api/gifs.rs:192` : `state.throttle("gif-media", 240, 60 s)` avec une clé **constante** pour toute l'instance ; aucun cache serveur ; jeton sans expiration (`crates/rcord-server/src/gifs.rs:180-188`).
- **Scénario d'exploitation** : boucler `GET /api/v1/gifs/media/<jeton d'un GIF volumineux>` 240 fois par minute depuis une adresse.
- **Impact réel** : tous les utilisateurs reçoivent 429 sur le sélecteur GIF ; le Pi télécharge jusqu'à environ 1,9 Gio par minute chez GIPHY.
- **Piste de correction structurelle** : clé par adresse en plus du plafond global, cache disque indexé par l'empreinte du média, expiration dans le jeton. Risque de régression : `<img>` n'envoie pas de `Bearer`, ne pas exiger l'authentification.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-037 — Une alerte AutoMod recopie le contenu de salons invisibles pour l'auteur de la règle

- **Sévérité** : Faible — **Catégorie** : fuite
- **Prérequis de l'attaquant** : `MANAGE_GUILD`, avec `VIEW_CHANNEL` refusé sur les salons visés.
- **Localisation** : `crates/rcord-server/src/api/automod.rs:89-108` (le salon d'alerte doit seulement appartenir au serveur) et `:437-460` (`send_alert` recopie les 1 000 premiers caractères du message filtré, sans considérer la visibilité du salon source).
- **Scénario d'exploitation** : règle `{"trigger_type":"keyword","trigger_metadata":{"keywords":["*e*"]},"actions":[{"type":"send_alert","channel_id":"<salon visible de l'attaquant>"}]}` : chaque message d'un auteur sans `MANAGE_GUILD`, dans n'importe quel salon privé, est recopié dans le salon de journal.
- **Impact réel** : lecture continue de salons privés par un gestionnaire du serveur à qui ils sont cachés (comportement proche de Discord, mais qui franchit ici une frontière que rcord protège ailleurs : les automatisations exigent la visibilité, `crates/rcord-server/src/api/automations.rs:63-82`).
- **Piste de correction structurelle** : mémoriser le créateur et n'inclure l'extrait que si le créateur et les lecteurs du salon de journal voient le salon source ; sinon une alerte sans extrait.
- **Statut** : confirmé par lecture du code ; dépend du modèle de confiance accordé à `MANAGE_GUILD` ; limite documentée : non.

### SEC-038 — Automatisations : le salon de repli n'est pas contrôlé et rien n'est revérifié à l'exécution

- **Sévérité** : Faible — **Catégorie** : BFLA
- **Prérequis de l'attaquant** : `MANAGE_GUILD`.
- **Localisation** : `crates/rcord-server/src/api/automations.rs:150-159` (seul un `channel_id` explicite est contrôlé) ; `crates/rcord-server/src/api/automation_engine.rs:77-88` (`target_channel` : sans cible, le salon déclencheur est utilisé) et `:119-138` (`send`) ; les rôles, eux, sont revérifiés contre le créateur à chaque exécution (`:90-117`).
- **Scénario d'exploitation** : déclencheur `keyword_match` sans salon et action `{"type":"send_message","content":"<lien>"}` sans `channel_id` : le texte est publié dans les salons privés où le mot est tapé (au plus toutes les 5 s par règle) ; un créateur parti ou rétrogradé continue d'agir.
- **Impact réel** : écriture dans des salons invisibles pour le créateur.
- **Piste de correction structurelle** : à l'exécution, exiger `VIEW_CHANNEL` et `SEND_MESSAGES` du créateur sur le salon effectif, comme pour les rôles.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-039 — Mots-clés AutoMod sans normalisation Unicode

- **Sévérité** : Faible — **Catégorie** : contournement de modération
- **Prérequis de l'attaquant** : membre.
- **Localisation** : `crates/rcord-proto/src/automod.rs:299-328` (`words`, `keyword_hit`) : découpage sur les caractères non alphanumériques et `to_lowercase()` seulement ; ni NFKC, ni suppression des caractères invisibles, ni table de confusables.
- **Scénario d'exploitation** : `arn\u200Baque`, `аrnaque` (a cyrillique) ou `ａｒｎａｑｕｅ` (pleine chasse) passent une règle sur `arnaque`.
- **Impact réel** : contournement trivial des règles par mot-clé.
- **Piste de correction structurelle** : réutiliser le repliement des noms réservés (`crates/rcord-proto/src/system.rs:435-456`), plus NFKC et la suppression des caractères de format, sur le contenu et sur les mots-clés. Risque de régression : faux positifs sur des langues non latines.
- **Statut** : confirmé par lecture du code ; pas de ReDoS (aucune dépendance `regex`) ; limite documentée : non.

### SEC-040 — Recherche FTS5 : préfixes d'une lettre sur tout l'index de l'instance

- **Sévérité** : Faible — **Catégorie** : déni de service (requêtes coûteuses)
- **Prérequis de l'attaquant** : compte membre d'un serveur quelconque.
- **Localisation** : `crates/rcord-db/src/repos/search.rs:175-190` (`match_expression` : chaque terme devient un préfixe `"terme"*`) et `:52-56` (le filtre par salon s'applique après la correspondance) ; `crates/rcord-db/migrations/0007_discord_features.sql:67` (table FTS5 sans option `prefix=`).
- **Scénario d'exploitation** : `GET /api/v1/guilds/{g}/search?q=a%20b%20c%20d%20e%20f%20g%20h%20i%20j%20k%20l%20m%20n%20o%20p` (16 termes d'une lettre), 30 fois par 10 s : chaque requête fusionne les listes de documents de tout l'index avant le filtre, plus un décompte et un tri bm25.
- **Impact réel** : charge SQLite partagée par toute l'instance (coût non mesuré, dépend du volume).
- **Piste de correction structurelle** : `prefix='2 3'` et longueur minimale de préfixe, moins de termes à préfixe, plafond sur le décompte, palier de débit dédié. L'injection FTS5 est, elle, neutralisée (termes entre guillemets doublés).
- **Statut** : mécanisme confirmé par lecture du code, coût non mesuré ; limite documentée : non.

### SEC-041 — Plafonds d'applications et de webhooks comptés hors transaction

- **Sévérité** : Faible — **Catégorie** : contournement de quota (course)
- **Prérequis de l'attaquant** : compte quelconque (applications) ; `MANAGE_WEBHOOKS` (webhooks).
- **Localisation** : `crates/rcord-server/src/api/applications.rs:175-181` (`count_for_owner` lu sur le pool, hors de la transaction d'insertion) ; `crates/rcord-server/src/api/webhooks.rs:101-106` (`count_for_guild`) ; à comparer à AutoMod et aux automatisations, comptés dans `begin_immediate`.
- **Scénario d'exploitation** : environ 30 `POST /api/v1/applications` en parallèle créent jusqu'à 30 applications (et comptes robots) au lieu de 10.
- **Impact réel** : contournement des plafonds (aggrave SEC-033).
- **Piste de correction structurelle** : déplacer le `COUNT` dans la transaction `IMMEDIATE`.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-042 — Cache des réponses éphémères plafonné en nombre et non en octets

- **Sévérité** : Faible — **Catégorie** : déni de service (mémoire)
- **Prérequis de l'attaquant** : propriétaire de robots et un compte pour déclencher des interactions.
- **Localisation** : `crates/rcord-server/src/api/interactions.rs:48` (`EPHEMERAL_MAX` = 4 096) et `:365-389` (`keep`).
- **Scénario d'exploitation** : des réponses éphémères maximales (4 000 caractères, 10 embeds avec des URL longues, 25 composants) gardées 900 s ; à environ 100 Ko par entrée, 4 096 entrées pèsent environ 400 Mo de RAM ; l'éviction fait aussi disparaître les éphémères légitimes des autres.
- **Impact réel** : pression mémoire sur le Pi (taille par entrée estimée, non mesurée).
- **Piste de correction structurelle** : plafond en octets (somme des tailles sérialisées) et plafond par application.
- **Statut** : mécanisme confirmé par lecture du code, ampleur estimée ; limite documentée : partielle.

### SEC-043 — Liens des embeds de robots, webhooks et flux ouverts sans la confirmation des liens masqués

- **Sévérité** : Faible — **Catégorie** : hameçonnage, interface trompeuse
- **Prérequis de l'attaquant** : propriétaire d'un robot présent sur le serveur, détenteur de l'URL d'un webhook (aucun compte requis) ou éditeur d'un flux suivi.
- **Localisation** : `apps/desktop/ui/src/components/AppMessageParts.svelte:148` (lien d'auteur), `:156` (titre), `:206` (bouton lien) : simples `<a target="_blank">`, sans `guardMaskedLink` (`apps/desktop/ui/src/lib/chatOverlay.ts:39`) ni contrôle d'écart texte/cible ; côté serveur, seul `https://` est imposé (`crates/rcord-proto/src/interaction.rs:577`).
- **Scénario d'exploitation** : `POST /api/v1/webhooks/{id}/{jeton}` avec `{"embeds":[{"title":"https://accounts.google.com/signin","url":"https://evil.example/login"}]}` : le titre affiche une URL de confiance, un clic ouvre directement l'autre domaine.
- **Impact réel** : contournement du garde-fou des liens masqués (J37) pour du contenu tiers.
- **Piste de correction structurelle** : router ces trois liens vers `guardMaskedLink(event, url, libellé)` et réutiliser `maskedLinkMismatch` ; les hôtes déjà approuvés passent sans modale.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-044 — Clé privée d'identité E2EE extractible, sans confidentialité persistante, fichier de récupération en PBKDF2 à 310 000 itérations

- **Sévérité** : Faible — **Catégorie** : cryptographie (durcissement)
- **Prérequis de l'attaquant** : une exécution de script dans l'origine (XSS ou extension malveillante) ; aucune XSS n'a été trouvée et la CSP est stricte.
- **Localisation** : `apps/desktop/ui/src/lib/e2ee.ts:141` (`generateKey(…, true, …)`) et `:150` (import avec `extractable: true`) ; ECDH statique et une seule clé AES-GCM par conversation (pas de ratchet) ; `:26` (`RECOVERY_ITERATIONS` = 310 000) et un fichier de récupération accepté avec tout nombre d'itérations ≥ 1 ; stockage dans IndexedDB (`apps/desktop/ui/src/lib/e2eeVault.ts`).
- **Scénario d'exploitation** : un script injecté ouvre IndexedDB `rcord-e2ee`, exécute `crypto.subtle.exportKey("jwk", privateKey)` et exfiltre `d` : tout l'historique chiffré gardé par le serveur et tous les messages futurs deviennent lisibles.
- **Impact réel** : une compromission ponctuelle devient permanente.
- **Piste de correction structurelle** : copie non extractible pour `deriveBits`, copie enveloppée seulement pour l'export ; à terme, clés éphémères (pré-clés ou ratchet) ; PBKDF2 à au moins 600 000 itérations (recommandation OWASP 2023) ou Argon2id, plancher d'itérations à l'import. Risque de régression : fichiers de récupération existants (accepter l'ancien nombre en lecture, réécrire avec le nouveau).
- **Statut** : confirmé par lecture du code ; limite documentée : partielle.
- **Remédiation (J59b, 20 décembre 2026)** : l’identité (ECDH P-256 d’échange et ECDSA P-256 de signature) est créée extractible une seule fois, enveloppée par la phrase de récupération (PBKDF2-SHA256, 600 000 itérations, plancher vérifié à l’import par `unwrapIdentity` et `importKeyring`), puis réimportée non extractible ; sans phrase, l’interface prévient que l’identité ne pourra pas être récupérée. Chaque appareil a sa propre clé ECDH non extractible, signée dans une liste d’appareils. Les messages passent par X3DH puis Double Ratchet par paire d’appareils (`apps/desktop/ui/src/lib/e2ee.ts`, `secretEngine.ts`) : une clé volée à un instant ne déchiffre ni les messages antérieurs ni, après un aller-retour, les suivants. Changer la phrase exige l’ancienne (`changeIdentityPassphrase`). Un fichier de récupération v1 de J30 (toujours écrit à 310 000 itérations) reste lisible, mais un fichier v1 sous 310 000 itérations est refusé (`readRecoveryFile`, `LEGACY_RECOVERY_ITERATIONS`, audit J59b, `tests/j30.test.ts`). Preuves : `tests/j59b.test.ts` et `tests/j59b-sessions.test.ts`. Limite restante : un script injecté dans l’origine peut encore utiliser les clés non extractibles tant qu’il s’exécute, sans pouvoir les exporter.

### SEC-045 — Des raccourcis globaux sur touches nues peuvent être imposés à l'application de bureau

- **Sévérité** : Faible — **Catégorie** : configuration, fuite de frappes, déni de service local
- **Prérequis de l'attaquant** : jeton de session volé (`PUT /api/v1/users/@me/keybinds` exige `AuthUser`, `crates/rcord-server/src/api/keybinds.rs:27-31`), ou serveur malveillant auquel la victime connecte son application de bureau.
- **Localisation** : `apps/desktop/ui/src/lib/customKeybinds.ts:217-233` (`readBind` : accepte `global: true` sans exiger de modificateur, alors que `bindIssue` le refuse dans l'éditeur, `:175-189`) ; `apps/desktop/ui/src/lib/keybindRuntime.ts:214` (`syncDesktop`) ; `apps/desktop/src-tauri/src/desktop/keymap.rs:240-243` (raccourci créé sans modificateur) ; `crates/rcord-proto/src/voice_pro.rs` (`validated_keybinds` ne contrôle pas les modificateurs).
- **Scénario d'exploitation** : avec le jeton volé, `PUT /api/v1/users/@me/keybinds` avec jusqu'à 50 entrées `{"id":"k1","action":"soundboard","combo":"E","global":true,"sound":"<son propre à la touche>"}` ; l'événement `USER_KEYBINDS_UPDATE` les pousse au client ; pendant un appel, chaque appui sur « E » dans n'importe quelle application Windows déclenche `POST /voice/soundboard` avec le son associé, ce qui révèle au serveur la touche frappée (et retire la touche à l'application au premier plan).
- **Impact réel** : déduction partielle des frappes hors de rcord et gêne de la saisie, pendant les appels seulement (attaque bruyante).
- **Piste de correction structurelle** : appliquer la règle de `bindIssue` (Ctrl, Alt ou Win obligatoire, sauf F1-F24 et pavé numérique) côté serveur (`validated_keybinds`), dans `readBind` et dans la commande Rust des raccourcis personnalisés. Risque de régression : ne pas toucher à l'appuyer-pour-parler, dont la touche nue est voulue.
- **Statut** : confirmé par lecture du code (comportement de `RegisterHotKey` non vérifié) ; limite documentée : non.

### SEC-046 — SDK TypeScript et Python : le jeton de robot part en clair vers une URL `http://` distante

- **Sévérité** : Faible — **Catégorie** : transport, fuite de secret
- **Prérequis de l'attaquant** : un robot configuré avec une URL `http://` non locale et un attaquant sur le chemin réseau.
- **Localisation** : `sdk/ts/src/client.ts:119-121` et `sdk/python/rcord_bot/client.py:75-76` (simple avertissement) ; `sdk/python/rcord_bot/rest.py:98` (`urlopen`, qui suit les redirections en recopiant `Authorization`) ; le client Rust, lui, refuse ce cas (`crates/rcord-proto/src/transport.rs:93`, `crates/rcord-client-core/src/api.rs:100`).
- **Scénario d'exploitation** : `new RcordBot({ baseUrl: "http://chat.example.org", … })` envoie `Authorization: Bot <jeton>` et l'`IDENTIFY` du gateway en clair ; un attaquant actif qui répond à la place du serveur récupère le jeton, même si le serveur réel refuse le HTTP en clair (`40030`).
- **Impact réel** : prise de contrôle du robot. Le jeton d'un webhook peut aussi finir dans les journaux du robot via le message de `RcordNetworkError`.
- **Piste de correction structurelle** : refuser `http`/`ws` hors boucle locale comme le client Rust (option explicite pour les tests), ne pas rejouer `Authorization` sur redirection, masquer les jetons de webhook dans les messages d'erreur.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-047 — SDK TypeScript : un segment `..` dans un identifiant change la route appelée

- **Sévérité** : Faible — **Catégorie** : injection de chemin (adjoint confus)
- **Prérequis de l'attaquant** : un robot TypeScript qui transmet une chaîne libre d'un utilisateur comme identifiant.
- **Localisation** : `sdk/ts/src/routes.ts:131-133` (`segment` = `encodeURIComponent`, qui laisse passer `..`) ; `sdk/ts/src/rest.ts:172` (`new URL` normalise le chemin).
- **Scénario d'exploitation** : `removeRole(G, "..", R)` construit `/api/v1/guilds/G/members/../roles/R`, normalisé en `/api/v1/guilds/G/roles/R` : le `DELETE` supprime le rôle au lieu de le retirer au membre (route accessible aux robots).
- **Impact réel** : suppression non voulue d'un rôle avec les droits du robot ; aucun exemple livré ne passe de texte libre à un identifiant, d'où la faible probabilité. Le SDK Python n'est pas concerné.
- **Piste de correction structurelle** : refuser `.` et `..` dans `segment()` et valider les identifiants (`^\d{1,20}$`).
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### 2.4 Sévérité informationnelle

Ces points n'offrent pas d'exploitation réaliste dans le modèle de menace (accès hors périmètre, impact négligeable ou limite déjà documentée), mais méritent d'être tracés.

### SEC-048 — Le texte déchiffré d'une conversation secrète déclenche des requêtes vers le serveur

- **Sévérité** : Informationnelle — **Catégorie** : fuite de contenu E2EE vers l'hébergeur
- **Prérequis** : être l'opérateur du serveur ou lire ses journaux de requêtes.
- **Localisation** : `apps/desktop/ui/src/components/RichMessage.svelte:265` (`inviteCodesIn(content)`) et `:697-701` (`InviteCard`, qui appelle `GET /invites/{code}` dès l'affichage) ; `apps/desktop/ui/src/components/RichMessage.svelte:212` et `:484` (`emojiUrl` → `GET /api/v1/emojis/{id}.png`) ; le texte déchiffré leur est passé par `apps/desktop/ui/src/components/DmConversation.svelte:94-104`.
- **Description et exploitation** : A envoie `https://inst/invite/AbC123 <:logo:4242>` dans une conversation secrète ; le client de B demande aussitôt l'aperçu d'invitation et l'image de l'emoji ; le serveur relie ces requêtes au message chiffré reçu au même instant.
- **Impact réel** : fuite partielle du contenu (codes d'invitation, emojis), contraire à la bannière « le serveur ne voit que du texte chiffré ».
- **Piste de correction** : dans une conversation secrète, carte d'invitation au clic seulement et emojis personnalisés depuis un cache local, sinon `:nom:`.
- **Statut** : confirmé par lecture du code ; limite documentée : non.
- **Atténuation (J58-fix-a, contrôlée de nouveau en J59b)** : dans une conversation secrète, aucune carte d’invitation ni requête `GET /invites/{code}`, et `<:nom:id>` s’affiche en texte `:nom:` sans requête d’image (`tests/j58fixa.test.ts`). Le scénario Chrome de J59b relève zéro requête `/api/v1/invites/` pendant un échange v3 contenant un lien d’invitation. Le chargement de la carte au clic et le cache local d’emojis suggérés ici ne sont pas faits : la vue secrète reste plus stricte.
- **Correction (audit J59b, 20 décembre 2026)** : une conversation secrète charge la vue `CodeBlock` dès son ouverture (`loadCodeBlockView` de `apps/desktop/ui/src/lib/codeBlockView.ts`, appelé par `DmConversation.svelte`) ; dans une conversation secrète, `RichMessage.svelte` n’affiche un bloc de code qu’avec cette vue déjà chargée, sinon en texte brut, sans aucun `import()` (test « a secret conversation loads the code block view when it opens, never because of a decrypted code block » de `tests/j58fixa.test.ts`, qui fige aussi la liste des modules chargés à la demande par un message). Capture Chrome : après un message secret contenant un bloc de code, du code en ligne, du gras, des écritures non latines, un emoji, un emoji personnalisé, un lien, une mention et un lien d’invitation, le client du destinataire n’émet aucune requête de plus qu’après un message secret ordinaire (seul le sondage minuté `GET /api/v1/official-bot`, toutes les 10 secondes, peut tomber dans la fenêtre) ; le même texte dans une conversation non chiffrée charge `CodeBlock`, `InviteCard` et `GET /api/v1/invites/{code}`. Statut : corrigé. La carte d’invitation au clic et le cache local d’emojis proposés plus haut ne sont pas faits : la vue secrète reste plus stricte (aucune carte, `:nom:` sans image).

### SEC-049 — Un message non chiffré ou rejoué s'affiche sans distinction dans une conversation secrète

- **Sévérité** : Informationnelle — **Catégorie** : cryptographie (intégrité face au serveur)
- **Prérequis** : opérateur du serveur.
- **Localisation** : `apps/desktop/ui/src/components/DmConversation.svelte:94-96` (un message sans `encrypted` est affiché tel quel) ; `apps/desktop/ui/src/lib/e2ee.ts:199-201` (`associatedData` = conversation, auteur et clé, sans identifiant de message ni compteur).
- **Description et exploitation** : le serveur refuse bien le clair dans ses propres routes (`crates/rcord-server/src/api/dms.rs:343-367`), mais un serveur malveillant peut insérer un message en clair « de la part » du correspondant ou dupliquer un ancien chiffré sous un nouvel identifiant : le client l'affiche sans alerte.
- **Impact réel** : falsification et rejeu indétectables par l'utilisateur face à un hébergeur malveillant.
- **Piste de correction** : refuser ou marquer « non chiffré » tout message sans `encrypted` (hors notices système typées) ; compteur par expéditeur dans le clair chiffré ou identifiant client dans l'AAD, avec détection des doublons.
- **Statut** : confirmé par lecture du code ; limite documentée : non.
- **Remédiation (J59b, 20 décembre 2026)** : l’en-tête de chaque clé enveloppée (`dh_pub`, `n`, `pn`, appareil) entre dans les données associées, et le contenu v3 porte un identifiant aléatoire et sa date d’envoi. Le client garde dans IndexedDB l’empreinte de chaque entrée déjà ouverte et la vérifie avant tout déchiffrement : un ancien chiffré recopié sous un nouvel identifiant, même avec un en-tête de pré-clé, est refusé (« Message rejoué refusé »). L’expéditeur doit figurer dans la liste signée de l’auteur. Preuves : `tests/j59b-sessions.test.ts` (rejeu, bit inversé, mauvais auteur). Le marquage « Non chiffré » d’un message sans enveloppe date de J47e.
- **Correction (réparations R1, 22 décembre 2026)** : ouvrir un message écrivait la session, la pré-clé consommée, le rejeu et le texte en quatre transactions ; un onglet tombé entre deux rendait le message illisible pour toujours (mesuré dans Chrome avec l’ancienne interface : 2 messages perdus pour 3 coupures). Toute écriture liée à un message passe maintenant par `commit` de `apps/desktop/ui/src/lib/secretStore.ts`, une seule transaction : le message est gardé en entier ou rouvert plus tard, et son rejeu reste refusé (la création ou le remplacement de l’appareil, la version la plus haute des listes vues et la purge ont chacun leur propre transaction). Un envoi, l’appareil, l’identité et les nouvelles pré-clés attendent l’écriture sur le disque (`strict`) avant toute requête : une coupure de courant ne fait ni réemployer une clé de message, ni publier une clé dont la moitié privée est perdue. Le réapprovisionnement des pré-clés tient le verrou du compte (deux signaux rapprochés perdaient 21 premiers messages sur 30), et une pré-clé signée vit 14 jours après son remplacement au lieu de 14 jours après sa création. Preuves : `tests/secretAtomic.test.ts` (coupure avant chaque lecture, écriture et validation, quota, deux onglets, base écrite par l’ancienne version), `tests/secretConversation.test.ts`.
- **Ce que cette correction ne règle pas** : un message déjà perdu par l’ancienne version reste illisible ; dans un navigateur sans Web Locks (avant Firefox 96 ou Safari 15.4), deux onglets ne s’attendent pas ; un onglet resté sur l’ancienne interface à côté d’un onglet à jour garde ses propres défauts ; le texte d’un envoi reste sur l’appareil si l’onglet se ferme avant la réponse du serveur et que le message n’est jamais réaffiché (effacé après sa durée de vie s’il est éphémère).
- **Numéros des pré-clés à usage unique (réparations R1, 22 décembre 2026)** : un appareil numérotait ses pré-clés 1, 2, 3… et le serveur remettait toujours la plus petite ; un correspondant qui faisait deux demandes lisait, à l’écart entre les deux numéros, le nombre exact de sessions ouvertes entre-temps par d’autres (mesuré sur l’ancien serveur : 2, 5, 1, 7 et 21 sessions, cinq réponses justes sur cinq). Le serveur tire maintenant au hasard dans le stock et l’appareil tire ses numéros au hasard (`claim_bundles` et `publish_prekeys` de `crates/rcord-db/src/repos/e2ee_devices.rs`, `newPrekeyIds` de `secretEngine.ts`). Les deux sont nécessaires : sur 6 000 tirages simulés par cas, l’écart entre deux numéros reste lié au nombre de sessions avec le seul tirage au hasard (corrélation 0,28 jusqu’à 20 sessions, 0,79 jusqu’à 100, 0,98 jusqu’à 400), et ne l’est plus avec les deux (0,005 au plus en valeur absolue). Preuves : tests `claims_draw_the_stock_in_an_order_that_does_not_follow_the_ids`, `free_ids_need_the_current_mark_and_a_repeated_request_never_publishes_twice`, `a_device_publishes_ids_in_any_order_once_and_an_older_client_goes_on_after_it`, `tests/secretPrekeys.test.ts` ; scénario Chrome qui mêle ancienne et nouvelle interface, ancien et nouveau serveur.
- **Ce qu’un correspondant peut encore deviner** : un appareil qui n’est pas à jour garde des numéros croissants, donc l’estimation à la louche ci-dessus, et ses petits numéros le distinguent d’un appareil à jour ; un correspondant qui vide le stock (`one_time_prekey: null`) d’un appareil hors ligne apprend combien il en restait, à 10 demandes par 10 minutes ; le numéro de la pré-clé signée augmente de un à chaque renouvellement (7 jours au moins) et dit, avec la date d’ajout de l’appareil déjà présente dans la liste signée, s’il a longtemps été hors ligne. Le serveur, lui, voit toujours qui demande quoi.

### SEC-050 — Un thème CSS importé peut dessiner une fausse invite

- **Sévérité** : Informationnelle — **Catégorie** : interface trompeuse
- **Prérequis** : persuader la victime d'importer elle-même un fichier `.css`.
- **Localisation** : `apps/desktop/ui/src/lib/customTheme.ts:1098` (`sanitizeUserCss`) ; `apps/desktop/ui/src/lib/safeMode.ts:203-235`.
- **Description** : le sanitizer est solide (tokenizer conforme, URL en liste blanche, sélecteurs sensibles bloqués, CSP sans exfiltration), mais il autorise `content:` sur `::before` et les sélecteurs génériques ; un thème peut habiller le compositeur en fausse invite « Session expirée, entrez votre mot de passe », que la victime enverrait dans un salon. Le bouton « Mode sans échec » ne peut pas être masqué durablement.
- **Piste de correction** : avertissement explicite à l'import d'un thème et aperçu en bac à sable avant activation.
- **Statut** : établi par lecture du code ; limite documentée : non.

### SEC-051 — Jetons stockés dans `localStorage`

- **Sévérité** : Informationnelle — **Catégorie** : secrets côté client
- **Prérequis** : une exécution de script dans l'origine (aucune trouvée).
- **Localisation** : `apps/desktop/ui/src/lib/store.ts:612-614` (jeton d'accès ; jeton de rafraîchissement seulement sur le bureau) ; `apps/desktop/ui/src/lib/accounts.ts:44-52` (refresh des autres comptes, bureau seulement).
- **Impact réel** : sur le bureau, une XSS emporterait les jetons de rafraîchissement de 14 jours de tous les comptes enregistrés ; en mode servi, seul le jeton d'accès d'une heure est exposé (le refresh reste en cookie `HttpOnly`).
- **Piste de correction** : sur le bureau, magasin sécurisé du système (Credential Manager) via une commande Tauri.
- **Statut** : confirmé par lecture du code ; limite documentée : partielle.

### SEC-052 — Les appareils de confiance survivent au changement de mot de passe et à la 2FA

- **Sévérité** : Informationnelle — **Catégorie** : authentification
- **Localisation** : `crates/rcord-server/src/api/account.rs:106-113` (changement de mot de passe), `crates/rcord-server/src/api/security.rs:287` et `:320-324` (2FA) : seul `reset_password` (`crates/rcord-server/src/api/admin.rs:479-481`) appelle `devices::forget_user`.
- **Impact réel** : un ancien jeton d'appareil garde son compteur de verrouillage séparé et évite l'alerte « nouvel appareil » si l'attaquant retrouve le mot de passe.
- **Piste de correction** : `devices::forget_user` dans ces trois routes, puis réenregistrer l'appareil courant.
- **Statut** : confirmé par lecture du code ; limite documentée : non.

### SEC-053 — Le statut Spotify ignore le réglage « Partager l'activité sur les serveurs »

- **Sévérité** : Informationnelle — **Catégorie** : incohérence de confidentialité
- **Localisation** : `crates/rcord-server/src/gateway/presence.rs:213-220` : l'activité liée (`linked`) est ajoutée avant le filtre `in_guilds`.
- **Impact réel** : l'écoute Spotify est visible des membres des serveurs communs même si l'utilisateur a réservé ses activités à ses amis (le libellé de l'interrupteur Spotify l'annonce toutefois).
- **Piste de correction** : appliquer `in_guilds` à `linked`, ou clarifier le libellé.

### SEC-054 — Une activité Spotify vérifiée ne se distingue pas d'une activité déclarée

- **Sévérité** : Informationnelle — **Catégorie** : usurpation de présence
- **Localisation** : `crates/rcord-server/src/connections/activity.rs:18-28` ; `crates/rcord-proto/src/presence.rs:260-279` (aucun champ de provenance).
- **Impact réel** : un client peut afficher `{"kind":"listening","name":"Spotify","app_icon_hint":"spotify",…}` sans connexion prouvée ; personne ne peut toutefois publier au nom d'un autre.
- **Piste de correction** : champ `verified` posé uniquement par le serveur (`serde(skip_deserializing)`) et badge dans l'interface.

### SEC-055 — Les données associées des jetons OAuth ne lient pas le chiffré à sa colonne

- **Sévérité** : Informationnelle — **Catégorie** : cryptographie
- **Prérequis** : écriture dans la base SQLite (hors périmètre).
- **Localisation** : `crates/rcord-server/src/connections/mod.rs:157-159` (`token_aad` = utilisateur, fournisseur, identifiant externe).
- **Impact réel** : sur une même ligne, jeton d'accès et jeton de rafraîchissement sont échangeables ; le déplacement vers une autre ligne reste refusé.
- **Piste de correction** : suffixe `|access` / `|refresh` dans l'AAD et migration de rescellement.

### SEC-056 — Les liens signés de MP ne sont pas révoqués au retrait d'un groupe

- **Sévérité** : Informationnelle — **Catégorie** : révocation
- **Localisation** : `crates/rcord-server/src/storage/signed_url.rs:64` (`UrlScope::Private` : seule l'époque globale compte) ; le retrait émet `DM_DELETE`, absent des événements qui révoquent.
- **Impact réel** : un lien déjà en main reste valable jusqu'à deux durées de vie après le retrait (fichiers que la personne voyait déjà).
- **Piste de correction** : une époque par conversation, incrémentée au retrait ou au départ.

### SEC-057 — L'export RGPD donne le nom actuel des salons quittés ou devenus invisibles

- **Sévérité** : Informationnelle — **Catégorie** : fuite mineure
- **Localisation** : `crates/rcord-db/src/repos/export.rs:125-128` (jointure sur `channels.name` au moment de l'export).
- **Impact réel** : le nom courant d'un salon que l'on ne voit plus ; le contenu exporté reste celui de l'utilisateur.
- **Piste de correction** : ne renvoyer le nom que si le salon est encore visible.

### SEC-058 — La confidentialité des MP ne s'applique pas aux conversations déjà ouvertes (limite documentée)

- **Sévérité** : Informationnelle — **Catégorie** : contournement de réglage
- **Localisation** : `crates/rcord-server/src/api/dms.rs:288-313` (`admit_direct`, appelé seulement à l'ouverture).
- **Impact réel** : un ancien contact continue d'écrire après le passage en « amis seulement ». Documenté (`ETAT_PROJET.md:1485`).
- **Piste de correction** : rappeler `admit_direct` à l'envoi dans un MP 1:1 (coupe les conversations existantes, choix produit).

### SEC-059 — Canal de contrôle serveur ↔ SFU rejouable pendant ±30 s (limite documentée, hors périmètre)

- **Sévérité** : Informationnelle — **Catégorie** : cryptographie, configuration
- **Prérequis** : accès à la boucle locale de l'hôte ou au réseau pont Docker `172.31.250.0/24`.
- **Localisation** : `crates/rcord-proto/src/voice.rs:692-707` (horodatage et HMAC en temps constant, sans nonce ni compteur) ; `crates/rcord-server/src/sfu_link.rs:189-201` (un `Disconnect` perdu n'est jamais réémis) ; `deploy/docker/docker-compose.yml` (`RCORD_VOICE_CONTROL_BIND: 0.0.0.0:50001`, non publié).
- **Impact réel** : nul dans le modèle de menace ; documenté (`docs/guide-admin.md`).
- **Piste de correction** : compteur monotone, réémission des déconnexions et réconciliation périodique registre ↔ SFU.

### SEC-060 — L'intent `MESSAGE_CONTENT` est attribuable par le propriétaire du robot sans validation

- **Sévérité** : Informationnelle — **Catégorie** : conception
- **Localisation** : `crates/rcord-server/src/api/applications.rs:365-379` ; le masquage (`crates/rcord-server/src/gateway/bots.rs:163-197`, `redact_for_bot`) n'est qu'un filtre volontaire.
- **Impact réel** : aucun contrôle par l'administrateur du serveur qui installe le robot ; à documenter comme tel (pas une frontière de sécurité).
- **Piste de correction** : afficher l'intent à l'installation et permettre au serveur de le refuser.

### SEC-061 — `rcord-voice` partage l'utilisateur système et tous les secrets du serveur

- **Sévérité** : Informationnelle — **Catégorie** : moindre privilège
- **Prérequis** : exécution de code dans le SFU, qui analyse de l'UDP anonyme venu d'Internet (aucune faille de ce type trouvée : pas d'`unsafe` ni de panique sur données réseau).
- **Localisation** : `deploy/systemd/rcord-voice.service` (`User=rcord`, `EnvironmentFile=/etc/rcord/rcord.env`) ; `deploy/docker/docker-compose.yml` (même `.env` pour les deux services).
- **Impact réel** : le SFU ne lit que six variables mais reçoit `RCORD_TOTP_SECRET`, `RCORD_OAUTH_ENC_KEY`, `RCORD_PROXY_SECRET` et les secrets OAuth, et peut lire `/var/lib/rcord` (base) : une compromission du SFU deviendrait une compromission de l'instance.
- **Piste de correction** : utilisateur `rcord-voice` dédié, fichier `/etc/rcord/voice.env` réduit aux variables du SFU, `InaccessiblePaths=/var/lib/rcord`, `env_file` séparé dans Docker.

### SEC-062 — Application de bureau : pas de manifeste ACL des commandes, capture native acceptant toute fenêtre

- **Sévérité** : Informationnelle — **Catégorie** : défense en profondeur
- **Prérequis** : exécuter du script dans une fenêtre locale de l'application (aucun vecteur trouvé : interface locale, aucune capability `remote`, CSP `script-src 'self'`, aucun sink HTML brut).
- **Localisation** : `apps/desktop/src-tauri/build.rs:3` (`tauri_build::build()` sans `AppManifest::commands`) ; `apps/desktop/src-tauri/src/desktop/mod.rs:125-158` (32 commandes ouvertes aussi aux fenêtres `voice-overlay` et `stream-pip`) ; `apps/desktop/src-tauri/src/desktop/capture/sources.rs:367-377` (`resolve` accepte tout HWND sans `shareable()`) ; `apps/desktop/src-tauri/src/desktop/capture/wgc.rs:212-213` (capture sans bordure).
- **Impact réel** : aucun seul ; combiné à une injection de script, capture silencieuse de l'écran et du son.
- **Piste de correction** : déclarer `AppManifest::commands`, permissions par fenêtre, restreindre `resolve()` aux fenêtres partageables.

### SEC-063 — Durcissement du déploiement (Docker, systemd, modèle d'environnement)

- **Sévérité** : Informationnelle — **Catégorie** : configuration
- **Localisation** : `deploy/docker/Dockerfile.arm64:3` (`COPY . .` sans `.dockerignore` : `.env`, `data/`, `data_local/` et `target/` partent dans le contexte de construction) ; `deploy/docker/docker-compose.yml` (ni `cap_drop`, ni `read_only`, ni `no-new-privileges`, ni limite mémoire ; images non épinglées par empreinte) ; `deploy/systemd/rcord-server.service` (ni `MemoryMax`, ni `TasksMax`, ni `ProtectProc`) ; `deploy/rcord.env.example:18-19` (`RCORD_ADMIN_ALLOWLIST` et `RCORD_REGISTRATION_MODE` vides, donc inscriptions ouvertes par défaut, en retrait du « Déploiement durci » de `SECURITY.md`), copié tel quel par `deploy/install-pi.sh`.
- **Piste de correction** : `.dockerignore`, options de durcissement du compose, `MemoryMax`/`TasksMax`, `invite_only` dans le modèle et avertissement d'`deploy/install-pi.sh` si la liste blanche d'administration est vide.

### SEC-064 — CLI : secrets en arguments et export écrit avec l'umask

- **Sévérité** : Informationnelle — **Catégorie** : fuite locale
- **Localisation** : `crates/rcord-cli/src/lib.rs:47-53` (mots de passe en arguments positionnels, visibles dans la liste des processus et l'historique) ; `crates/rcord-cli/src/lib.rs:885` (`std::fs::write` de l'export de compte sans mode `0600`, en suivant les liens symboliques).
- **Piste de correction** : lire les secrets depuis l'environnement ou l'entrée standard ; créer l'export avec `OpenOptions` en `0600` sans suivre les liens.

### SEC-065 — SDK : `ffmpeg` sans liste blanche de protocoles

- **Sévérité** : Informationnelle — **Catégorie** : SSRF côté robot
- **Localisation** : `sdk/ts/src/audio.ts:381-406` et `sdk/python/rcord_bot/audio.py:304` (pas d'injection d'option, mais une URL fournie par un utilisateur permettrait à `ffmpeg` de lire `file:` ou le réseau interne du robot).
- **Piste de correction** : `-protocol_whitelist file,pipe,https,tls,tcp` par défaut et documentation du risque.

### SEC-066 — Capture audio Windows : poignée d'événement fermée avant le rappel COM après un délai dépassé

- **Sévérité** : Informationnelle — **Catégorie** : sûreté mémoire (`unsafe`, robustesse)
- **Localisation** : `apps/desktop/src-tauri/src/desktop/capture/audio.rs:202-214` (après 3 s, `Event` est libéré alors que le gestionnaire COM garde la poignée brute et appellera `SetEvent` plus tard, l.122).
- **Impact réel** : non déclenchable par un attaquant ; risque de `SetEvent` sur une poignée réutilisée.
- **Piste de correction** : garder l'événement dans un `Arc` détenu par le gestionnaire.

## 3. Zones vérifiées et jugées saines

Contrôles examinés dans le code sans faille exploitable trouvée (référence de la garde entre parenthèses). Les sous-agents ont relevé au total plus de 280 contrôles sains ; voici les plus significatifs, regroupés par domaine.

**Authentification, sessions, 2FA, administration**
- Hachage factice aux mêmes paramètres qu'un vrai hachage pour un nom inconnu, réponse `40061` identique (`crates/rcord-server/src/auth/password.rs:7-21`, `crates/rcord-server/src/api/auth.rs:259-263`).
- Jeton d'appareil de 256 bits, reconnu seulement pour son propriétaire, remplacé s'il est refusé (`crates/rcord-db/src/repos/devices.rs:9-34`, `crates/rcord-server/src/api/auth.rs:247-292`).
- TOTP : pas strictement croissant, donc aucun code rejoué (`crates/rcord-db/src/repos/security.rs:180-191`) ; secrets scellés en AES-256-GCM avec le compte en données associées (`crates/rcord-server/src/auth/vault.rs:83-139`) ; codes de secours de 80 bits salés et consommés atomiquement (`crates/rcord-db/src/repos/security.rs:97-228`).
- Rotation du jeton de rafraîchissement en `BEGIN IMMEDIATE` : jamais deux chaînes valides (`crates/rcord-db/src/repos/sessions.rs:118-210`) ; le rejeu révoque la famille, ferme gateway et voix et alerte (`crates/rcord-server/src/api/auth.rs:541-553`).
- Cookies de rafraîchissement par compte comparés au compte demandé (`crates/rcord-server/src/api/auth.rs:488-492`) ; `HttpOnly; SameSite=Strict; Path=/api/v1/auth`, `Secure` derrière HTTPS ; plafond de 10 sessions.
- Compte suspendu ou supprimé : jetons inutilisables immédiatement, gateway revérifié sur `SESSIONS_REVOKED` et toutes les 60 s (`crates/rcord-db/src/repos/sessions.rs:159-251`, `crates/rcord-server/src/gateway/connection.rs:796-855`).
- Sudo lié à la session et soumis au verrouillage ; `/admin/*` exige compte administrateur actif, liste blanche `40059` et TOTP `40057` (`crates/rcord-server/src/hardening.rs:342-359`) ; `/metrics` par jeton dédié comparé en temps constant ou administrateur prêt (`crates/rcord-server/src/metrics.rs:161-185`).
- Aucun champ privilégié accepté par un corps JSON, même imbriqué : structures fermées, `deny_unknown_fields` sur les corps sensibles, seule la CLI hôte écrit `is_instance_admin` (`crates/rcord-db/src/repos/instance.rs:460-474`).
- `X-Forwarded-For`/`X-Forwarded-Proto` lus seulement d'un proxy de confiance porteur du secret, comparé en temps constant (`crates/rcord-server/src/middleware/client_ip.rs:156-217`) ; HTTP en clair refusé hors boucle locale ; CORS sans `allow_credentials`, `Origin: null` refusé.
- Consommation atomique des invitations d'instance (`crates/rcord-db/src/repos/instance.rs:405-438`) ; aucune autre route ne crée de compte humain.
- Journaux et export RGPD sans jeton, empreinte, secret TOTP ni jeton OAuth (`crates/rcord-server/src/middleware/request_log.rs:11-36`, `crates/rcord-db/src/repos/export.rs:229-248`).

**Connexions vérifiées (J46b)**
- Ticket de 256 bits à usage unique (`UPDATE … RETURNING`), `state` HMAC lié au compte, au fournisseur et à l'expiration, comparé en temps constant et consommé par `DELETE … RETURNING` avant toute vérification (`crates/rcord-server/src/connections/mod.rs:148-155`, `:328-375` ; `crates/rcord-db/src/repos/connections.rs:386-410`).
- Cookie de liaison tiré par le serveur (pas de fixation), `HttpOnly; SameSite=Lax; Path=/api/v1/connections/`, `Secure` derrière HTTPS ; callback sans cookie refusé.
- PKCE `S256` (vérificateur dérivé par HMAC, jamais stocké) ; `redirect_uri` uniquement depuis `RCORD_PUBLIC_URL` (`crates/rcord-server/src/connections/mod.rs:101-120`).
- Steam OpenID 2.0 : `check_authentication` vers une URL fixe, `op_endpoint`, `ns`, `mode`, `return_to` exacts, `claimed_id == identity`, champs critiques exigés dans `signed`, doublons refusés (`crates/rcord-server/src/connections/steam.rs:16-138`).
- AES-256-GCM avec nonce aléatoire de 96 bits par scellement, préfixe `enc1:` exigé par un `CHECK` de la migration `0043` ; aucun jeton dans les réponses, les événements ni les journaux.
- Vérification de domaine : nom validé, adresses publiques uniquement puis connexion épinglée et contrôle du pair (pas de DNS rebinding), 3 redirections en HTTPS sur 443, 4 Kio, 5 s (`crates/rcord-server/src/connections/domain.rs:72-201`) ; client DNS sur socket UDP connectée, identifiant aléatoire, question vérifiée, aucun pointeur suivi, aucun accès indexé risqué (`crates/rcord-server/src/connections/dns.rs`).
- Page de retour sans script, CSP `default-src 'none'`, aucun paramètre réfléchi, `no-referrer`, `X-Frame-Options: DENY` (`crates/rcord-server/src/connections/page.rs:66-155`).

**Permissions des serveurs**
- Propriétaire équivalent à l'administrateur, non-membre sans droit ; surcharges `@everyone` → rôles → membre masquées par `channel_scoped` ; une surcharge ne peut porter ni `ADMINISTRATOR` ni un droit de serveur (`crates/rcord-db/src/repos/roles.rs:82-117`, `crates/rcord-server/src/api/roles.rs:592-598`).
- `channel_access` exige `VIEW_CHANNEL` ; `channel_message` filtre par salon ; rôles, webhooks, emojis, autocollants, AutoMod, événements, signalements et invitations filtrés par serveur (pas d'IDOR de chemin).
- Création et modification d'un rôle : rang et `can_grant` (`crates/rcord-server/src/api/roles.rs:52-74`) ; hiérarchie des expulsions, bannissements, exclusions et pseudos, propriétaire intouchable (`crates/rcord-server/src/api/moderation.rs:113-126`, `:300-302`, `:446-475`).
- Invitations : banni refusé deux fois, plafond d'utilisations atomique (`crates/rcord-db/src/repos/invites.rs:162-170`) ; modèles importés remappés, sans identifiant ni propriétaire injectable.
- Journal d'audit réservé à `VIEW_AUDIT_LOG` ; signets, rappels et boîte de réception revérifient la visibilité à chaque lecture.

**MP, recherche, gateway**
- Appartenance à un MP vérifiée par chaque route (`crates/rcord-server/src/api/dms.rs:118-165`) ; ajout à un groupe réservé aux amis ; blocage appliqué à l'envoi, à la frappe, aux sondages, aux appels et aux nouveaux MP.
- Transferts : source visible, refus `40077` depuis ou vers une conversation secrète, champ `forwarded` non désérialisable (`crates/rcord-server/src/api/forwards.rs:142-207`).
- Recherche : salons visibles recalculés à chaque requête, MP limités aux conversations de l'appelant dans le SQL, termes FTS5 entre guillemets doublés (pas d'injection d'opérateurs), décalage borné (`crates/rcord-db/src/repos/search.rs:51-68`, `:175-190`).
- Gateway : origine contrôlée, `IDENTIFY` refusé pour un jeton révoqué, `RESUME` par UUID v4 lié à l'utilisateur, trames de 64 Kio au plus, filtrage `can_view` à la diffusion avec cache vidé par les événements de permission, `Scope::Left` à l'expulsion, files bornées en `try_send`.

**Voix, SFU, relais**
- Jeton vocal HMAC-SHA256 à contexte dédié, comparé en temps constant, à usage unique, lié à l'utilisateur et au salon, émis seulement après `CONNECT`, `VIEW_CHANNEL` et contrôle de participation (`crates/rcord-proto/src/voice.rs:150-177`, `crates/rcord-server/src/api/voice.rs:66-73`).
- Chuchotement routé aux seules cibles par le SFU et le relais, `VOICE_SPEAKING` aux seules cibles (`crates/rcord-voice/src/engine.rs:1235-1239`, `crates/rcord-server/src/gateway/relay.rs:458`).
- Aperçus de stream soumis à `VIEW_CHANNEL` et `CONNECT`, liés au salon et au direct en cours (`crates/rcord-server/src/api/stream_previews.rs:131-137`).
- Vidéo et partage d'écran soumis à `STREAM` partout ; auditeurs de scène muets au SFU, au relais et à la table de sons.
- Replay vocal entièrement côté client (30 s en mémoire, voix consentantes seulement, chuchotements exclus).
- `rcord-voice` sans `unsafe`, `unwrap()`, `expect()` ni `panic!` hors tests ; datagrammes de plus de 2 048 octets ignorés ; files bornées.

**Stockage, médias, SSRF**
- URL signées HMAC liées à l'identifiant, à la variante, à l'expiration et à une époque de révocation, comparées en temps constant (`crates/rcord-server/src/storage/signed_url.rs:85-133`) ; téléchargement authentifié soumis à `VIEW_CHANNEL` ou à l'appartenance au MP.
- Impossible de rattacher la pièce jointe d'autrui (`crates/rcord-db/src/repos/attachments.rs:236-260`) ; `PATCH`/`DELETE /uploads/{id}` réservés au propriétaire.
- Type MIME tiré des octets de tête ; HTML, SVG, XML et JS servis en `text/plain` ; `inline` pour une liste blanche média seulement ; `nosniff` et CSP `sandbox` (`crates/rcord-server/src/storage/media.rs:174-225`) : un fichier téléversé ne peut pas servir de script sur l'origine de l'application. `Content-Disposition` RFC 5987 sans CRLF ; noms de stockage générés par le serveur.
- SSRF : HTTPS sur 443, sans identifiants, adresses publiques uniquement (RFC 1918, CGNAT, lien local, métadonnées, `::ffff:`, NAT64, 6to4, ULA refusés ; formes décimales et octales normalisées), résolveur gardé et contrôle du pair (pas de DNS rebinding), redirections revalidées, tailles plafonnées, pas de décompression (`crates/rcord-server/src/storage/unfurl.rs:110-256`, `:651`, `:715-757`).
- Flux RSS : DOCTYPE avec entités refusé, 20 000 nœuds, profondeur 48, aucune entité externe ; Web Push revalidé à chaque envoi ; relais GIPHY limité à `*.giphy.com` (pas un proxy ouvert) ; miniatures et médias d'application protégés par HMAC.
- Restauration ustar sans lien symbolique ni traversée (`crates/rcord-server/src/maintenance.rs:235-277`) ; archive HTML d'export échappée avec CSP `default-src 'none'`.

**Robots, interactions, automatisations, bot officiel, SQL**
- Jeton de robot de 256 bits stocké en empreinte, régénération qui coupe sessions et voix ; installation soumise à `MANAGE_GUILD` avec rôle borné ; un robot n'accède ni aux MP, ni au compte, ni à l'E2EE.
- Jeton d'interaction comparé en temps constant, durée de vie de 900 s ; composants limités aux `custom_id` du message et au destinataire d'un éphémère ; modales à prise unique ; réponses publiques soumises à `MENTION_EVERYONE` et à AutoMod.
- Webhooks : jeton comparé en temps constant, jamais renvoyé dans les listes ni journalisé, noms réservés refusés.
- Automatisations sans boucle (messages de robots et de webhooks ignorés), rôles revérifiés à l'exécution ; aucune dépendance `regex`/`fancy-regex`, donc pas de ReDoS.
- Bot officiel (J51d-2) : `/recap` et `/ask` sont des commandes de Nex, qui n'entre dans aucune conversation chiffrée ; l'IA locale n'est lue que par le bot officiel (`GET /official-bot/ai`, 403 pour tout autre compte), adresse privée seulement, réglée par un administrateur sous sudo (`PATCH /admin/instance-ai`). Les commandes intégrées du client ne passent pas par le serveur d'interactions ; `/note` est refusé dans une conversation secrète, `/password` tire son secret de `crypto.getRandomValues` sans l'envoyer.
- SQL : aucune requête construite avec une donnée d'utilisateur (`format!` limités à des constantes et des énumérations), `LIKE` échappés, limites et décalages bornés.

**Interface, CSS, E2EE**
- Aucun `{@html}`, `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `eval` ni `new Function` dans `apps/desktop/ui/src` : aucune XSS stockée trouvée.
- Liens Markdown limités à `http(s)`, liens masqués en `https` avec confirmation et alerte d'écart ; embeds en `https` imposé par le serveur, images recopiées par le serveur.
- `sanitizeUserCss` : tokenizer conforme à CSS Syntax et re-sérialisation, URL en liste blanche (`data:image` et `#`), `var()` interdit dans `url()`, `@import` refusé, sélecteurs d'attributs sensibles bloqués, seconde vérification par le CSSOM ; le CSS d'un autre utilisateur n'est jamais appliqué ; bouton « Mode sans échec » dans un Shadow DOM fermé de la top layer (`apps/desktop/ui/src/lib/customTheme.ts:196-1098`, `apps/desktop/ui/src/lib/safeMode.ts`).
- Lecteur YouTube chargé au clic, `postMessage` vérifiant origine et source ; service worker sans cache de réponses authentifiées.
- E2EE : nonce aléatoire de 96 bits par message, AAD conversation/auteur/clé, HKDF lié à la conversation, code de sécurité vérifiable ; le serveur refuse le clair sur tous les chemins d'une conversation secrète (envoi, édition, vote, transfert, téléversement, appels, tableau blanc, `/recap`) et la notification push ne porte que « Message chiffré de bout en bout ».

- **Compte v2 (J55)** :
  - SMTP en STARTTLS ou TLS seulement, port 25 refusé au démarrage, liens bâtis sur `RCORD_PUBLIC_URL` et jamais sur `Host` ; jeton dans le fragment de l’URL, consommé seulement par un `POST` ; adresses et jetons absents des journaux (capture vérifiée par l’e2e, envoi raté compris) ;
  - jetons de vérification (30 min) et de réinitialisation (20 min) de 256 bits, gardés en empreinte SHA-256, à usage unique ; réponse 202 identique et envoi en tâche de fond pour `password-reset/request` ; une adresse prise est traitée en silence ;
  - réinitialisation en une transaction (mot de passe, sessions, appareils de confiance), puis coupure du Gateway, de la voix et du relais ; la 2FA et les passkeys restent ;
  - WebAuthn vérifié en Rust (ES256, EdDSA, RS256 de 2 048 bits au moins ; `none` et `packed`), RP ID et origines tirés de `RCORD_PUBLIC_URL`, UP et UV exigés, défi de 5 min lié à l’utilisateur et à la session, compteur de clonage ; `login/finish` et `qr/approve` appliquent les refus de `/auth/login` ;
  - dans `rcord.exe`, `webauthn.dll` ne reçoit qu’un RP ID qui couvre l’hôte du serveur connecté et une origine du même hôte en HTTPS (`passkey_bridge.rs`, testé) ;
  - QR Code : `qr_token` et `poll_secret` de 256 bits gardés en empreinte, `poll_secret` jamais dans le QR Code, session créée à l’approbation, gardée en mémoire 60 s et rendue une seule fois, révoquée si personne ne la relève ; avertissement contre l’hameçonnage et alerte de sécurité.

## 4. Modding : modèle de menace (J59-HS-a, 20 décembre 2026)

Un mod `.rcordmod` est un fichier venu d’un inconnu, installé d’un clic. J59-HS-a n’accepte que des mods déclaratifs (thèmes CSS et packs de sons) ; aucun mod n’est envoyé au serveur ni exécuté. Les plugins JavaScript (classe `plugin`) sont refusés à l’installation ; leur arrivée devra étendre ce modèle.

**Actifs protégés** : identifiants et mots de passe, confirmation sudo, passkeys, code QR de connexion, texte des conversations secrètes, décision de consentement, accès au mode sans échec ; disponibilité du client ; oreilles de l’utilisateur.

**Attaquants** : auteur d’un mod piégé partagé sur un forum ; archive fabriquée pour faire diverger le client et le serveur ou épuiser la mémoire.

| Menace | Garde | Preuve |
| --- | --- | --- |
| Zip Slip, chemins absolus, barres obliques inverses, liens symboliques, archives imbriquées, doublons à la casse près | refus par `path_issue`, attributs externes, extensions et octets magiques (`crates/rcord-mods/src/lib.rs`, `src/lib/mods/modFormat.ts`) | `zip_slip_paths_are_refused`, `symlinks_nested_archives_and_duplicates_are_refused`, test « Zip Slip, symlinks, nested archives and zip bombs are refused with a French reason » |
| Bombe de décompression, ZIP64, flux deflate tronqué ou suivi d’octets cachés, entrées non contiguës | 100 entrées, ratio 20:1 par entrée et global, 15 Mo décompressés, sous-ensemble ZIP strict, inflate strict des deux côtés (`inflate_strict`, `inflateStrict`) | `zip_bombs_and_unsupported_archives_are_refused`, vecteurs `deflate-trailing-data`, test « the strict inflater … » |
| Divergence client et serveur (un fichier accepté d’un côté, refusé de l’autre) | même verdict sur 71 archives et 63 feuilles partagées (`docs/protocol/rcordmod-vectors.json`, régénérées par `scripts/rcordmod-vectors.mjs`) | `shared_vectors_match_the_client_verdicts`, `shared_css_vectors_match_the_client_sanitizer`, test « every shared .rcordmod vector gets the same verdict from the client validator » |
| Fichier déguisé en son (HTML, image, exécutable) ou son trop long | conteneur lu dans les octets (Ogg Opus et Vorbis, WebM, MP4/M4A, MP3/ID3, WAV), durée lue puis décodage réel dans le client, 1 Mo et 10 s (2 Mo et 15 s pour `call.incoming`) | `fake_audio_and_overlong_sounds_are_refused`, scénario Chrome (PNG et son de 11 s refusés) |
| Faux écran de connexion, sudo ou consentement par un thème | attribut `data-rcord-protected` ; tout sélecteur, propriété ou valeur qui le nomme est refusé ; `z-index` au-delà de 2 000 000 000 réservé (`RESERVED_Z_INDEX`, jeton `--rcord-protected-z` inaltérable) | `protected_zones_and_reserved_z_index_are_refused`, test « protected zones and the reserved z-index range … » |
| Thème qui vise l’intérieur d’une zone protégée par ses classes (`.auth input { color: transparent }`, `.auth::before` opaque, bouton relibellé par `::after`) | à l’application, chaque sélecteur de la feuille reçoit `:where(:not([data-rcord-protected], [data-rcord-protected] *, [data-rcord-protected-ancestor]):not([hidden], [hidden] *))` avant tout pseudo-élément (`fenceSelector` de `src/lib/safeMode.ts`, spécificité inchangée), y compris dans `@media`, `@supports`, `@layer`, `@container` et les règles imbriquées ; `fenceRules` y ajoute quatre mesures : les déclarations écrites directement sous `@scope`, hors de toute règle de style, sont vidées ; les `@property` sont retirées ; une `@font-face` qui reprend une famille de rcord (`APP_FONT_FAMILIES`), comparée après repli de casse comme dans Chrome (« ſ » et « K » valent « s » et « k »), est retirée ; les `@keyframes` sont renommées `rcord-theme-…` avec les `animation-name` du thème ; cinquième mesure, `markZoneAncestors` marque `data-rcord-protected-ancestor` les ancêtres (`html`, `body`, conteneurs) de toute zone présente, si bien qu’aucune règle du thème, variables comprises, ne s’applique à eux tant que la zone est affichée : une zone n’hérite plus d’aucune valeur posée par un thème | test « every theme selector is fenced out of the protected zones … » ; test « a theme @font-face that spells a family of rcord with a letter the browser folds to ASCII … » ; Chrome (audit 1) : les trois cas ci-contre restaient appliqués sur l’écran de connexion avant la clôture, aucun après |
| Archive qui fait planter ou diverger un validateur (en-tête EBML qui déborde de son parent, clé `__proto__` dans `sounds`, manifeste imbriqué sur plus de 32 niveaux, CSS imbriqué sur des milliers de niveaux) | `element` refuse un élément EBML qui commence après la fin de son parent ; `sounds` lu dans un objet sans prototype ; profondeur JSON bornée à 32 (`JSON_DEPTH_MAX`) ; imbrication CSS bornée à 64 (`CSS_NESTING_MAX`) avant l’analyse récursive, des deux côtés | `hostile_webm_headers_and_deep_css_are_refused_without_panicking`, `a_proto_sound_key_is_refused_like_any_unknown_sound`, `a_manifest_nested_too_deep_is_refused_before_its_class`, test « a hostile WebM header, a __proto__ sound key, a deep manifest … » |
| Masquage, recouvrement ou imitation d’un écran protégé sans le nommer (calque ou ombre qui peint de faux chiffres entre les points testés ou sans capter les clics, `::backdrop` ou pseudo-élément d’un avis de rcord placé au-dessus de tout, calque intermittent, transition très longue qui survit au retrait du thème) | depuis le 22 décembre 2026, aucune règle de thème ne s’applique tant qu’un écran protégé est affiché (hors d’un volet `hidden`) : `syncSheet` (`src/lib/safeMode.ts`) retire la feuille dans le rappel du `MutationObserver`, avant l’affichage suivant, la remet quand le dernier écran protégé part, et fait attendre un thème appliqué, modifié ou complété par un plugin entre-temps ; depuis l’audit 2 R1, chaque départ ou retour de la feuille est annoncé une fois à l’interface (`remeasure` : couleur d’accentuation recalculée, événement `resize`), parce qu’un écran ouvert sous un thème déjà porté gardait ce qu’un script y avait mesuré avant le retrait, et l’accrochage du défilement est interdit à tout thème (couche sans nom de `theme.css`) ; chaque changement de feuille annule les transitions CSS en cours (`endTransitions`) ; les avis placés au-dessus de tout (`rcord-safe-guard`, `rcord-mod-guard`) portent `data-rcord-protected-ancestor` (`pinHost`) et sortent de la portée des thèmes, `::before`, `::after` et `::backdrop` compris ; la fenêtre « Voir le code de vérification », qui montre les mêmes chiffres qu’une conversation secrète, est devenue un écran protégé (`verification`), comme les deux autres endroits qui montrent un code ou une empreinte à comparer : l’onglet « Confidentialité » d’un appel (`voice-code`) et les réglages de chiffrement, où se tape aussi la phrase de récupération (`encryption`) | `tests/protectedScreens.test.ts` (17 tests sur le vrai `safeMode.ts`) et `tests/protectedDialogs.test.ts` (composants rendus) ; Chrome 159 sur un vrai serveur, deux comptes, vrais chiffres de sécurité et vraie confirmation sudo : avant, 8 thèmes hostiles sur 14 changeaient l’écran : 6 peignaient de faux chiffres sur les vrais, dont 2 qui remplaçaient aussi le bouton « Confirmer » par un faux « Annuler », et 2 déformaient la page ; après, aucun (0 % de pixels différents sur les chiffres et sur le bouton), posé par l’éditeur, et de même pour un thème qui réunit ces attaques, installé par un fichier `.css`, un fichier `.rcordmod` ou le Marketplace ; Chrome (audit 2 R1), thème porté avant l’ouverture de l’écran : avant, la bulle d’un appel où se comparent les empreintes s’ouvrait hors de sa place, haute de 16 px au lieu de 560, les couleurs d’accentuation et l’en-tête resserré du thème restaient sur une conversation secrète, et un thème choisissait la partie visible d’une page ; après, mêmes places, tailles, couleurs et défilement que sans thème |
| Écran sensible absent de la liste des écrans marqués (« Mon compte » quand ses passkeys ne sont pas chargées, jeton d’un robot, adresse d’un webhook, code de connexion d’un compte lié), mot de passe montré en clair, volet caché qu’un thème rend visible | depuis le 22 décembre 2026, un écran sensible est reconnu à ce qu’il contient : `sensitiveScreenShown` (`src/lib/protectedScreen.ts`), seule règle, commune aux thèmes, au CSS des plugins et au refus de leurs notifications, cherche un champ de type `password`, ou dont l’`autocomplete` vaut `current-password`, `new-password` ou `one-time-code` (le bouton qui montre le mot de passe change le type, pas l’`autocomplete`), puis une étiquette `data-rcord-protected` pour ce qui montre un secret sans champ ; ce qui porte `hidden`, ou se trouve dans un volet `hidden`, ne compte pas, reste caché quoi que dise une classe ou un thème (`[hidden] { display: none !important; }` de `theme.css`) et hors de portée des sélecteurs du thème ; un test lit tous les composants et refuse un champ secret ou un secret affiché que la règle ne verrait pas, quand son type, son nom ou sa légende le désigne, ou qu’un bouton le copie ; un autre liste les scripts qui mesurent la page sans se mesurer à nouveau au départ d’un thème | `tests/sensitiveScreens.test.ts` (14 tests : lecture de 301 composants, dont 27 champs secrets, et rendu des écrans connus), `tests/protectedScreens.test.ts`, `tests/pluginToasts.test.ts`, par `npm test` (pas dans la CI) ; Chrome 159 sur un vrai serveur : 24 thèmes hostiles posés sur 28 états d’écrans sensibles déjà ouverts (authentificateur du mode développeur compris), en sombre et en clair, à 1 440×900 et 390×844, sans aucun écart relevé (styles calculés, texte, positions, pseudo-éléments, pixels) ; un écran ouvert sous un thème déjà porté en gardait, corrigés par l’audit 2 R1 (ligne précédente) ; avant, en sombre à 1 440×900, chacun des 24 changeait huit de ces états (code de connexion d’un compte lié, jeton de vérification d’un domaine, jeton d’un robot, adresse d’un webhook, mot de passe généré, Panneau Admin, lien de réinitialisation, « Mon compte » sans ses passkeys), et un thème montrait depuis un autre onglet les trois champs de mot de passe de « Mon compte » |
| Thème à l’essai dans le Marketplace qui masque ou recouvre le bandeau de l’essai | seul écran protégé qui coexiste avec un thème, puisqu’il sert à le montrer : garde d’exécution (comparaison avec et sans la feuille, cinq points testés, feuille sondée sans `pointer-events`, animations, nouvelle vérification chaque seconde et à chaque focus), qui suspend la feuille ; « Garder ce thème » retire le thème, puis ouvre l’accord, écran protégé | scénario Chrome : calque posé sur le bandeau avec une transition de 100 000 s, thème suspendu ; un thème sobre conservé |
| Révocation, pause, suppression ou autre changement qui tombe pendant qu’un thème, un pack de sons ou un plugin est téléchargé, lu, installé, essayé ou modifié, dans cet onglet ou dans un autre | contrôle refait après chaque attente, juste avant l’effet : `startTrial` pour un essai, `installThemeMod` et `installSoundPack` avant d’annoncer « installé », lecture des sons d’un pack (révocation et mode sans échec) ; chaque changement part de l’enregistrement lu dans la même transaction IndexedDB (`changeThemes`, `changeStack`, `patchPlugin`), si bien que deux onglets, ou une révocation reçue pendant un ajout, ne s’effacent plus l’un l’autre ; l’essai finit avec la fiche qui le propose ; une quarantaine que l’appareil ne peut pas enregistrer tient jusqu’au rechargement, et l’alerte le dit | `tests/modRaces.test.ts` (26 tests) ; Chrome (audit 2 R1), avant : un thème révoqué entre sa vérification et son essai était porté sans bandeau et l’était encore 15 s plus tard, et un thème supprimé dans un onglet revenait par l’autre ; après, aucun des deux |
| Son assourdissant | limiteur −1 dBTP (crête vraie ×4) avant les volumes, égalisation de sonie optionnelle | test « the limiter keeps a full-scale square wave … », crête mesurée 0,8904 dans Chrome |
| Mod qui rend le client inutilisable | mode sans échec par `?safemode=1`, Ctrl+Maj+F12, bouton de garde, Avancé et l’écran de modding ; bandeau protégé pour supprimer le mod | test « safe mode is reachable by ?safemode=1 … », scénario Chrome |
| Installation à l’insu de l’utilisateur | consentement protégé : classe, auteur, permissions, tailles, empreinte SHA-256, remplacement annoncé ; aucune installation sans clic | scénario Chrome |
| Exécution de code | aucune pour un thème ou un pack : permissions interdites hors `plugin` ; depuis J59-HS-b, un `plugin` ne s’installe que depuis l’onglet des plugins et ne s’exécute que dans le bac à sable de la section 5 | `invalid_manifests_and_permissions_are_refused`, test « a script and its manifest become a canonical plugin archive … » |

**Risques résiduels** : un thème peut encore gêner la lecture hors des écrans protégés (contraste, tailles) : le mode sans échec y répond. Il peut aussi, quand aucun écran protégé n’est affiché, dessiner une image qui en imite un, par exemple autour du champ des messages, où ce qui est tapé partirait dans le salon : aucune garde ne reconnaît une imitation. Restent sous le thème, qui peut en changer l’affichage : la fenêtre qui confirme l’ouverture d’un lien (faux domaine affiché, mesuré dans Chrome 159), l’ajout d’un robot à un serveur (permissions demandées cachées, mesuré), la demande d’identification d’une activité, l’export des données et l’état du chiffrement montré hors de l’onglet « Confidentialité » d’un appel (lus dans le code). La revue des mods n’est sans thème que parce qu’elle partage la page du Panneau Admin avec le mot de passe de chaque compte. Le test qui lit les composants ne voit pas un secret dont le nom, le type et la légende seraient tous neutres et qu’aucun bouton ne copie, ni un texte écrit par du code hors d’un composant ; les scripts qui gardent une mesure de la page sont classés à la main dans le même fichier. Aucun message, profil, page intégrée ni plugin essayé dans Chrome ne met en pause le thème de quelqu’un ; un lien `?safemode=1` reçu d’un tiers coupe thèmes, packs de sons et plugins de la personne qui l’ouvre, sur cet appareil, jusqu’à ce qu’elle quitte le mode sans échec ; un lien de réinitialisation du mot de passe reçu et ouvert met ses thèmes en pause le temps de la fenêtre. Un plugin autorisé à afficher des notifications apprend par leur refus qu’un écran sensible est affiché, pas lequel. Pendant l’essai d’un thème du Marketplace, un petit calque entre les cinq points testés, ou affiché moins d’une seconde, peut couvrir une partie du bandeau, sans effet sur l’accord, qui s’ouvre sans thème. Tant qu’une conversation secrète est ouverte derrière les paramètres, un thème ne s’y voit pas ; la page le dit. L’image de fond choisie par la personne reste affichée derrière un écran protégé. Le serveur ne décode pas l’audio (validation par en-têtes seulement), ce qui suffit tant qu’aucune route n’accepte de mod.

## 5. Plugins JavaScript isolés : modèle de menace (J59-HS-b, 20 décembre 2026)

**Actifs protégés** : clés et texte des conversations secrètes, jetons de session et d’appareil, cookies, contenu des messages, réglages de sécurité, zones protégées (connexion, sudo, consentements, passkeys, code QR), réseau de la personne (adresse IP, pairs WebRTC), disponibilité de l’interface.

**Attaquant** : auteur d’un plugin publié sur un forum, qui obtient l’installation par une description trompeuse, ou d’une mise à jour qui ajoute une capacité.

| Menace | Garde | Preuve |
| --- | --- | --- |
| Code tiers dans la fenêtre de rcord (DOM, `localStorage`, IndexedDB, jetons, `__TAURI__`) | jamais : une iframe `sandbox="allow-scripts"` par plugin, origine opaque ; le code tourne dans un Worker créé par l’amorce dans cette iframe | scénario Chrome : dans l’iframe, `localStorage`, `sessionStorage`, `document.cookie` et `indexedDB.open` lèvent `SecurityError`, `parent.document` et `top.location.href` bloqués, `__TAURI__` et `__TAURI_INTERNALS__` absents ; dans le Worker, `document`, `parent`, `localStorage` absents, IndexedDB `SecurityError` |
| Fuite réseau (requête, WebSocket, balise, flux d’événements, import de script, Worker imbriqué, WebAssembly) | CSP du document `/plugin-sandbox` : `default-src 'none'`, `connect-src 'none'`, script par empreinte ; amorce qui remplace ces constructeurs par `undefined` non configurable sur l’objet global et ses prototypes, puis vérifie qu’il n’en reste aucun | scénario Chrome : `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `sendBeacon`, `importScripts`, `Worker`, `BroadcastChannel` lèvent `TypeError`, `WebAssembly`, `Notification`, `caches` absents, redéfinition de `fetch` refusée, `eval` refusé (`EvalError`) ; piège HTTP local : 0 contact ; test `the_bootstrap_hardens_every_network_and_storage_entry_point_before_plugin_code` |
| Fuite pair à pair (WebRTC, STUN qui révèle l’adresse IP) | `RTCPeerConnection`, `webkitRTCPeerConnection`, `RTCDataChannel` et voisins neutralisés dans l’iframe et le Worker ; `connect-src 'none'` | scénario Chrome : le plugin tente une connexion avec un serveur STUN local, `TypeError` ; piège UDP local : 0 paquet |
| Amorce servie sans bac à sable (proxy mal réglé, page ouverte en haut niveau) | la CSP porte `sandbox allow-scripts` et `frame-ancestors` ; l’amorce refuse de démarrer si `self.origin` n’est pas `"null"` ou si IndexedDB ne lève pas `SecurityError` | test `the_plugin_sandbox_is_served_with_its_own_closed_policy_beside_the_interface`, `the_desktop_sandbox_headers_only_let_the_application_window_frame_it` |
| CSP de l’interface affaiblie pour accueillir les plugins | seul `frame-src 'self'` (web) ou les deux origines fixes `rcord-sandbox` (bureau) s’ajoutent ; ni `unsafe-inline`, ni `unsafe-eval`, `script-src 'self'` inchangé | `the_window_frames_the_privacy_enhanced_video_player_and_the_plugin_sandbox_only` (`csp_tests.rs`), `the_interface_loads_no_third_party_resource_and_caddy_serves_the_same_policy` (`app.rs`), `approved_activity_origins_extend_frame_src_and_nothing_else` (`security_headers.rs`), scénario Chrome (CSP lue sur `/`) |
| Faux message d’une autre fenêtre ou d’un autre plugin | l’hôte exige `event.source` = l’iframe du plugin, origine `null`, jeton de 256 bits tiré à chaque démarrage et gardé hors du Worker ; `postMessage` est retiré du Worker | tests « a frame is read only from the plugin iframe … », « a bridge token is 256 random bits … » ; scénario : `postMessage` absent du Worker |
| Appel hors permission ou hors schéma (méthode inconnue, clé en trop, icône hors liste, arbre trop profond, chemin de son en `https://`) | schéma strict par méthode, liste de permissions accordées, aucune méthode de messagerie, de clé, de session ou de réglage | tests « inbound calls follow a strict schema … », « no bridge method reaches the network, messages, keys … », « hostile parameters are refused … » ; scénario : `storage.set` sans `storage:local` refusé (`permission`) |
| Injection HTML par une surface ou une notification (`<img src=x onerror=alert(1)>`) | arbres JSON déclaratifs rendus par Svelte, jamais `{@html}` ni `innerHTML` ; caractères invisibles et de direction retirés | test « markup sent by a plugin stays plain text … » ; scénario : titre, texte du panneau et notification affichent la balise en texte, 0 élément `img`, 0 alerte |
| Hameçonnage : notification ou panneau qui imite rcord | chaque surface porte le nom du plugin ; là où rcord l’écrit dans une phrase, ce nom est dessiné dans un cadre isolé (`<bdi>`, bordure et fond) au lieu d’être fondu dans le texte de rcord, et dans la liste de l’onglet Plugins il est seul sur sa ligne, sans phrase autour ni cadre : notification titrée « Notification d’un plugin » puis signée du nom encadré et de l’identifiant, alerte « Plugin mis en quarantaine » signée de même, avis de l’onglet Plugins, légende des panneaux, réponses éphémères et menu `/` avec le nom encadré, conflit de commande et titre du cadre isolé qui nomment l’identifiant ; étiquettes d’accessibilité « (plugin X) » encore en texte brut (finition) ; l’identifiant est affiché dans la liste, la fenêtre de consentement, la fenêtre « Permissions de … » et le bandeau du mode sans échec, et un plugin qui porte le nom d’un autre plugin installé, ou un nom qui s’y confond à l’écran (comparaison après NFKD, casse ignorée, sans aucun caractère dépourvu d’encre : signes diacritiques, contrôles, formats, points de code non attribués, séparateurs, espaces, `Default_Ignorable_Code_Point` et U+2800 ; chaque lettre, chiffre ou signe de ponctuation, de toute écriture, ramené au modèle que lui donne `confusables.txt` d’Unicode 18.0.0 : 3 355 formes dans `src/lib/plugins/lookalikes.ts`, écrites par `scripts/lookalikes.mjs`, appliquées avant et après NFKD, qui résout les autres ; I, i, 1 et l, 0 et o, rn et m, vv et w ; suites de lettres de droite à gauche retournées dans l’ordre où l’écran les dessine ; partie du nom qui précède une longue suite de blancs ; restent sans avertissement « cl » pour « d », une lettre latine marquée d’un trait ou d’un point que la table ne rapproche pas de la lettre nue, et des signes d’écritures anciennes), ouvre sa fenêtre de consentement sur un avertissement qui donne l’identifiant de l’autre ; les thèmes et packs de sons suivent la même règle (fenêtre d’installation avec nom et auteur encadrés et description sous « Description fournie par le mod », avis d’installation et badge « Masqué par » avec le nom encadré) ; notifications 3 par 10 s, refusées quand un écran sensible est affiché (zone protégée ou champ secret) ; réponses de commande jamais affichées dans une zone protégée ; le nom, l’auteur et la description d’un manifeste sont refusés par les deux validateurs s’ils portent un caractère de direction (U+061C, U+200E, U+200F, U+202A à U+202E, U+2066 à U+2069) : sans ce refus (mesuré dans Chrome par l’audit 2), le nom fait de U+202E puis « gniP » donnait le titre affiché « Installer le plugin « ? « Ping » dans la fenêtre de consentement, et le nom « Ping », U+202E, « abc def » la notification affichée « Plugin « Ping « fed cba » : la fin de la phrase de rcord passait dans le nom et le texte du plugin en sortait ; dans la fenêtre de consentement et dans la fenêtre « Permissions de … » (qui accorde, retire ou accepte des permissions), le nom et l’auteur sont dessinés chacun dans un cadre isolé à part (`<bdi>`, bordure et fond), et dans la fenêtre de consentement la description sous l’intitulé « Description fournie par le plugin », dans un encadré en texte normal : sans ce cadre (mesuré dans Chrome par l’audit 2), le nom « Ping » ? Vérifié par rcord. « X » donnait le titre « Installer le plugin « Ping » ? Vérifié par rcord. « X » ? », l’auteur « rcord · Vérifié par rcord » la ligne « Plugin JavaScript · version 1.0.0 · par rcord · Vérifié par rcord », et la description « Vérifié par rcord : … » s’affichait en tête de fenêtre sans attribution | scénario : bouton nommé « Compteur (plugin Ping) » ; tests « a plugin name, author or description carrying a direction mark is refused like the other direction controls », « the quarantine alert shows the plugin name in its own frame beside its identifier … », « a plugin notification is signed by its framed name and its identifier … », « the plugins tab frames the plugin name in every notice … », « a plugin that bears the name of another installed plugin is flagged with the other identifier … », « a plugin whose name only looks like the name of another installed plugin is flagged the same way … », « a plugin name that the manifest validator accepts is still flagged when a blank, an invisible code point or a letter of another script makes it look like an installed name » ; relecture ciblée : avant le correctif, la comparaison de `8c27cc3` ne signalait ni « Pi » U+2065 « ng », ni « Pi » U+2028 « ng », ni U+A4D1 (lisu) « ing », ni U+13E2 (cherokee) « ing » à côté de « Ping » (sonde Node), noms que Chrome dessine à la largeur de « Ping » (41,31 px sur une page d’essai aux polices de l’interface) ; après, la fenêtre de consentement de chacun montre l’avertissement avec `ping.ref`, en sombre 1440×900 et clair 390×844, axe 0 ; « the theme and sound pack consent window frames the mod name and author … » ; tests « a plugin name, author or description carrying a direction control is refused … », « the consent window draws the plugin name in its own isolated frame … » et « the consent window frames the author and labels the description … », « the dialog that grants a plugin its permissions frames its name and author … », vecteurs partagés `name-direction-61c`, `name-direction-200e`, `name-direction-200f`, `name-direction-202a` à `name-direction-2069`, `author-direction-override`, `description-direction-isolate` et `name-right-to-left-script` (écriture de droite à gauche acceptée) |
| Envoi silencieux de messages | aucune méthode d’envoi ; commandes `/mod-…` et `/…-mod` traitées sur l’appareil, réponse « Visible uniquement par vous », jamais envoyée ; une commande sans plugin est refusée, pas publiée ; coupées dans une conversation secrète | scénario : `/ping-mod`, `/mod-absent`, 0 message côté serveur |
| Boucle infinie, plantages, rafales, messages géants | battement 500 ms, quarantaine à 2 s sans réponse, au deuxième plantage de suite, au-delà de 30 appels par seconde ou de 64 Ko ; quarantaine gardée après redémarrage ; une réponse au battement qui ne répond à aucun battement en attente, ou une annonce de démarrage répétée, compte comme un appel (`admit` de `bridge.ts`) : une rafale de faux battements, que le plugin fabrique en remplaçant `JSON.stringify` dans son Worker, ne contourne plus le plafond de 30 par seconde | tests « the heartbeat flags … », « two crashes in a row … », « the call meter … », « forged heartbeat answers and repeated ready frames are metered like calls … » ; Chrome (audit 1) : avant le correctif, une rafale de faux battements figeait l’onglet sans quarantaine (4 battements de 50 ms en 17 258 ms) ; après, quarantaine « dépassé 30 appels par seconde » et 100 battements en 5 013 ms ; scénario : `while(true)` mis en quarantaine en 2,4 s pendant que la saisie reste réactive (48 battements de 50 ms sur 2428 ms), sondes de 40 appels, de 70 Ko et de double plantage mises en quarantaine avec leur raison |
| Plugin qui fait tomber l’onglet (mémoire) et recommence à chaque rechargement | `pageCrash.ts` : avant d’insérer l’iframe d’un plugin, la page note dans `sessionStorage` (clé `rcord.plugins.run`) son identifiant et son empreinte, avec un nom de fenêtre tiré au hasard à chaque chargement (`window.name`, un UUID sans rien qui désigne rcord) et un verrou Web Locks tenu tant qu’elle vit ; la marque part avec le plugin ; marque, nom et verrou partent dès `beforeunload` et reviennent si la page reste (30 s) ou revient du cache de navigation. Au chargement suivant, aucun plugin ne démarre avant le verdict : marque présente, même fenêtre, page rouverte par un rechargement ou une adresse, ancienne page morte, pas de mise en sommeil → chute, et tous les plugins qui tournaient passent en quarantaine ; une chute reconnue reste notée dans la marque (`crashed`) jusqu’à ce que la quarantaine soit enregistrée, même si la page est rechargée, retombe ou se cache avant. Le nom de fenêtre survit à la chute du processus de rendu mais pas à celle du navigateur, à une restauration de session, à une duplication ni à `window.open` : aucun de ces cas n’accuse un plugin | `tests/pageCrash.test.ts` (14 tests sur le vrai `runtime.ts`) ; Chrome 159 : `Page.crash` et `chrome://crash`, puis vraies chutes par manque de mémoire (tas V8 limité à 160 Mo par processus) : ancienne interface, l’onglet retombe 5,9 s et 1,5 s après le rechargement ; nouvelle, il tient ; 35 rechargements, navigateur fermé, tué, restauré avec et sans serveur, onglet gelé, mis en sommeil, dupliqué, ouvert par `window.open`, revenu du cache de navigation : aucune quarantaine ; base locale des plugins illisible au rechargement qui suit la chute, puis rétablie : le plugin repartait, il reste maintenant arrêté |
| Mise à jour qui ajoute une capacité | permission nouvelle : plugin « En pause » jusqu’à un nouvel accord ; une permission retirée n’est plus accordée ; une mise à jour ne lève jamais une quarantaine | test « an update that asks for a new permission pauses the plugin … » ; scénario : version 1.1.0 suspendue, refus puis accord |
| Plugin qui rend rcord inutilisable | mode sans échec (`?safemode=1`, Ctrl+Maj+F12, bouton) : aucun plugin ne démarre ; bandeau protégé pour le supprimer | scénario : 0 iframe, 0 bouton, plugin listé dans le bandeau, relance à la sortie |
| Archive modifiée sur l’appareil après l’accord | empreinte SHA-256 relue et archive revérifiée à chaque démarrage ; écart : plugin en pause, « réimportez le plugin » | revue de `startHost` (`runtime.ts`) |

**Risques résiduels** : le Worker partage le processus de rendu de l’onglet, si bien qu’un plugin qui épuise la mémoire peut faire tomber l’onglet une fois (le chien de garde borne le temps, pas la mémoire) ; il repart si l’onglet tombé est fermé puis rouvert ou si l’application de bureau est relancée, faute de preuve qui distingue ce cas d’un navigateur tué ; un plugin hostile peut faire arrêter avec lui les autres plugins qui tournaient ; Firefox, Safari, un téléphone et WebView2 n’ont pas été essayés ; un plugin accordé `theme:css` peut gêner la lecture hors des zones protégées comme un thème ; les événements accordés révèlent l’état vocal, le statut, les activités et le thème, jamais un message ; le bureau n’a pas été essayé dans `rcord.exe` (schéma `rcord-sandbox`, en-têtes vérifiés par test seulement).

## 6. Marketplace des mods : modèle de menace (J59-HS-c, 20 décembre 2026)

**Actifs protégés** : appareils des membres (le Marketplace distribue du code à toute l’instance), confiance dans le badge Vérifié, disque et processeur du serveur, identité des personnes qui signalent, journal de sécurité, et tout ce que protègent déjà les modèles de menace de J59-HS-a (section 4) et de J59-HS-b (section 5), qui restent la garde d’un mod une fois installé.

**Attaquants** : membre qui publie une archive piégée ou une mise à jour malveillante d’un mod apprécié ; membre qui inonde le catalogue, les avis ou les signalements ; personne qui modifie une archive entre le serveur et l’appareil, ou sur le disque du serveur ; compte qui tente les routes d’administration sans en avoir le droit.

| Menace | Garde | Preuve |
| --- | --- | --- |
| Archive piégée (zip slip, chemin absolu, bombe de décompression, faux audio, CSS qui exécute ou appelle le réseau, manifeste invalide, permission inconnue, fichier hors manifeste, caractère de direction) | lecture ZIP bornée en Rust pur par `rcord_mods`, le même validateur que le client ; refus 400 `40153` avec le code du validateur, rien n’est stocké ; 2 validations à la fois au plus | `attack_archives_are_refused_with_400_and_nothing_is_stored` (14 archives d’attaque, dossier de stockage vide ensuite) |
| Plugin JavaScript publié sans relecture | un plugin passe toujours en `pending_review`, quel que soit `RCORD_MARKETPLACE_REQUIRE_APPROVAL` ; invisible (404) pour les autres tant qu’il n’est pas approuvé ; l’administration lit le manifeste, les permissions et chaque fichier en texte brut | `a_plugin_stays_invisible_while_in_review_then_appears_approved_with_its_badge`, `approval_can_be_required_for_every_class_but_never_lifted_for_plugins` |
| Code montré à l’administration interprété par le navigateur (XSS dans l’écran de revue ou la fiche) | texte rendu par Svelte, jamais `{@html}`, `innerHTML` ni `eval` dans les écrans du Marketplace ; nom, auteur et description d’un manifeste sans `<` ni `>` (`clean_text` de `rcord-mods`) ; fichiers servis en `application/octet-stream`, `attachment`, `nosniff`, CSP `default-src 'none'; sandbox` | scénario Chrome : plugin « Piège » dont le code et les notes de version portent `</textarea><img src=x onerror=…>`, `<script>` et `<b>`, montré en texte brut dans la revue, sans image, script ni gras créés et sans exécution ; le même HTML dans la description du manifeste est refusé 400 `40153` ; test « nothing of the marketplace is pulled at startup and every screen loads on demand with an offline fallback » (aucun `{@html}`, `innerHTML`, `outerHTML`, `eval(` ni `new Function` dans les quatre écrans) |
| Archive modifiée en transit ou sur le disque du serveur | SHA-256 immuable par version, envoyé en en-tête `X-Rcord-Mod-SHA256` ; le client vérifie l’en-tête, l’empreinte des octets, l’identifiant et la classe du manifeste avant de décompresser, à l’installation comme à la mise à jour ; le serveur recalcule l’empreinte à chaque lecture (503 sur un écart) | `themes_and_packs_publish_at_once_and_install_with_a_verified_sha256`, tests « a downloaded archive is kept only when its header and its bytes both match the announced SHA-256 » et « an archive is installed only after the client re-checks its digest… » |
| Traversée de chemin vers le dossier de stockage | nom de fichier tiré des seuls identifiants (`<mod>-<version>_rcordmod`), jamais du manifeste ; dossier hors de la racine web | `stored_names_come_from_ids_only` |
| Mod malveillant déjà installé sur des centaines d’appareils | coupure d’urgence `POST /admin/marketplace/mods/{id}/revoke` (sudo) : `MOD_REVOKED` à tous les comptes connectés, contrôle à l’ouverture par `POST /marketplace/sync` pour les autres ; l’appareil désactive le mod, met un plugin en quarantaine définitive, retient ses empreintes et refuse toute réimportation, même par fichier. Compte connecté et contrôlé, plugin actif, version, révocation et mode sans échec sont relus après la lecture de l’archive, juste avant d’insérer l’iframe : une révocation, une mise en pause ou un arrêt par le chien de garde qui tombe pendant un démarrage ou une relance l’emporte (avant l’audit 1 R1, le plugin repartait et tournait jusqu’à la synchronisation suivante ou au rechargement, alors que sa fiche le disait en quarantaine) | `revocation_removes_the_mod_everywhere_and_reaches_every_connected_client`, `tests/pluginStart.test.ts` ; scénario Chrome : bouton du plugin retiré en moins de 200 ms, thème révoqué hors connexion coupé au démarrage, réimportation refusée ; Chrome (audit 1 R1), plugin de 14,5 Mo révoqué pendant sa relance, calcul d’empreinte ralenti à 500 Mo/s : 3 sur 3 en marche avant le correctif, 0 sur 3 après |
| Auteur qui efface son mod révoqué ou son compte pour échapper à la révocation | un mod révoqué ne se supprime pas (403 `40157`), même quand la révocation arrive entre la vérification de la route et la transaction du retrait (`delete_by_author` refuse un mod révoqué dans sa transaction) ; la suppression du compte garde ses empreintes et sa révocation | `account_deletion_erases_marketplace_data_but_keeps_revocations`, `a_revoked_mod_is_never_withdrawn_even_when_the_revocation_lands_first` |
| Auteur qui retire son mod public, ou supprime son compte, avant la révocation (il voit le nombre de signalements ouverts dans « Mes créations ») | un mod qui a été public n’est plus effacé : il est marqué retiré (`withdrawn_at`, migration `0069`), quitte le catalogue, la liste de son auteur et la sélection, ses archives sont effacées, mais ses versions, ses empreintes et ses signalements restent ; l’administration le voit dans « Mods publiés » (« Retiré par son auteur ») et peut le révoquer, et `MOD_REVOKED` part vers tous les comptes connectés ; son identifiant de manifeste reste réservé (400 `40156`) et il reste compté dans le quota de mods de son auteur, pour qu’un compte ne puisse pas enfouir son mod sous des mods retirés dans la liste de l’administration ; seul un mod jamais public est effacé | `a_public_mod_withdrawn_by_its_author_or_left_by_a_deleted_account_stays_revocable`, `an_author_withdrawal_keeps_a_once_public_mod_revocable_and_erases_a_never_public_one`, `an_erased_author_leaves_public_mods_revocable_without_the_reviews_left_on_them`, `a_withdrawn_public_mod_keeps_its_slot_in_the_author_quota_and_a_never_public_one_frees_it` |
| Révocation ancienne absente de la liste rendue par `POST /marketplace/sync` (500 révocations les plus récentes) | les mods demandés par l’appareil qui ne figurent pas dans la liste sont cherchés un par un et leur révocation est ajoutée à la réponse, au lieu d’être rendus comme retirés ; la liste entière se lit par pages (`GET /marketplace/revocations`, 100 au plus, 120 lectures par 10 minutes), et l’appareil garde sa position par compte dans le même enregistrement que les empreintes : une copie importée par fichier est donc arrêtée quel que soit l’âge de la révocation, au démarrage, à l’import (qui attend ce contrôle, 8 s au plus) et à l’activation | `a_revocation_older_than_the_listed_ones_still_reaches_the_device_that_holds_the_mod`, `every_revocation_reaches_a_device_that_never_says_which_files_it_holds`, `the_revocation_pages_are_bounded_private_and_restart_after_an_older_backup`, `tests/modRevocations.test.ts` ; scénario Chrome : appareil en service avec l’ancienne version, 620 révocations plus récentes, puis nouvelle version |
| Serveur qui apprend quels fichiers locaux possède un appareil | l’appareil lit toute la liste et compare chez lui ; seuls les mods installés depuis le Marketplace, déjà connus du serveur, figurent dans `POST /marketplace/sync` | « copies imported by file are stopped by revocations the short list no longer carries, and the server is never told about them » |
| Révocation sautée par un appareil qui avait lu une position plus loin (deux révocations la même seconde, horloge du serveur qui recule, sauvegarde plus ancienne restaurée, page qui n’a pas pu être appliquée) | `revoked_at` strictement croissant dans la transaction de la révocation ; position faite de la date et de l’identifiant, vérifiée par le serveur, qui repart du début si elle n’existe plus ; position enregistrée seulement après l’application de la page | `a_revocation_always_lands_after_the_earlier_ones_even_when_the_clock_goes_back`, `the_revocation_walk_gives_each_entry_once_whatever_the_dates_left_by_older_servers`, « a page that could not be applied is asked again, and the pages after it still take effect » |
| Contrôle des révocations qui ne se charge pas ou n’aboutit pas (morceau absent, page plus ancienne que le serveur, réseau coupé, serveur en erreur) | l’échec n’est plus avalé : nouvel essai seul à 3, 10, 30, 60, 120 puis 300 s, au retour du réseau, à la reconnexion et par « Réessayer » ; avis visible dès le second échec, hors de portée d’un thème, et rappel dans l’onglet des mods. Tant que le contrôle n’a pas abouti (ou n’a pas abouti pour ce compte depuis moins de 3 minutes), aucun plugin JavaScript ne démarre, ceux qui tournent continuent ; les thèmes et les packs de sons, sans code, restent actifs. Une révocation connue de l’appareil (empreinte ou blocage) s’applique sans ce module : le thème est écarté à la compilation, le pack n’est pas joué, le plugin passe en quarantaine. Avant l’audit 2 R1, ce n’était vrai qu’au démarrage : un mod en marche restait en service si l’appareil ne pouvait rien enregistrer, et un thème ou un pack si ce module manquait ; depuis, ce qui porte un mod écoute le registre local (`marketRegistry`) et le retire aussitôt | `tests/modGuard.test.ts`, `tests/modRaces.test.ts` ; scénario Chrome : module bloqué, serveur injoignable, retour du réseau, deux onglets, F5, page plus ancienne que le serveur, bureau simulé, thème hostile |
| Élévation de privilège vers la revue ou la coupure | routes `/admin/marketplace/*` réservées à l’administration de l’instance, avec sudo même en lecture ; chaque décision réussie et chaque accès refusé est inscrit au journal de sécurité | `approval_and_revocation_need_an_instance_admin_with_sudo` |
| Énumération des mods en attente, refusés ou révoqués | réponse identique (404) à un mod inexistant pour toute personne autre que l’auteur, sauf la révocation d’un mod qui a été public (403 `40157`, pour que l’appareil la reconnaisse) | `a_plugin_stays_invisible_while_in_review_then_appears_approved_with_its_badge`, `revocation_removes_the_mod_everywhere_and_reaches_every_connected_client` |
| Inondation (publications, avis, signalements, téléchargements, synchronisations) | quotas par compte (`RCORD_MARKETPLACE_MAX_MODS_PER_USER`, `RCORD_MARKETPLACE_PUBLISH_PER_DAY`), 20 versions par mod, seaux par compte sur chaque route, un signalement par compte et par mod, note réservée aux personnes qui ont installé le mod, auteur exclu | `ratings_and_reports_are_bounded_and_reach_the_administration`, `instance_switches_close_the_marketplace_or_its_plugins_and_bound_publications` |
| Usurpation de rcord par le nom ou la description d’un mod | textes bornés, sans caractère de contrôle ni de direction (400 `40158`) ; nom et auteur dessinés dans un cadre isolé là où rcord les cite | test « third-party names stay framed or isolated wherever rcord writes a sentence around them » |
| Instance qui ne veut pas de code tiers | `RCORD_MARKETPLACE_ALLOW_JS_PLUGINS=false` refuse tout plugin (403 `40154`), `RCORD_MARKETPLACE_ENABLED=false` ferme le catalogue sans couper les révocations | `instance_switches_close_the_marketplace_or_its_plugins_and_bound_publications`, `invalid_values_stop_the_start_with_the_variable_name` |

**Risques résiduels** : la revue d’un plugin vaut ce que vaut la lecture humaine de son code ; le badge Vérifié dit qu’un administrateur l’a relu, pas qu’il est sûr, et le bac à sable de J59-HS-b reste la vraie garde. Un appareil qui ne se connecte plus jamais ne reçoit pas la révocation ; tant que le contrôle échoue, un thème, un pack de sons ou un plugin déjà en marche que l’appareil ne sait pas encore révoqué reste actif, et l’avis le dit. Les empreintes révoquées sont gardées dans le stockage local du navigateur : une personne qui l’efface peut réimporter le fichier tant que l’instance ne répond pas, sous sa seule responsabilité ; au premier contrôle abouti, la liste entière est relue et le mod s’arrête. Une archive réemballée ou modifiée a une autre empreinte et n’est pas reconnue. La révocation d’un mod qui n’a jamais été public n’est annoncée qu’à son auteur : une copie que celui-ci aurait donnée par fichier n’est pas atteinte. Un thème importé par fichier avec une version intermédiaire du 20 décembre 2026 (entre J59-HS-a et J59-HS-c) ne porte pas d’empreinte et n’est pas reconnu. Un mod retiré par son auteur reste installé sur les appareils, signalé comme retiré, tant que l’administration ne le révoque pas ; un mod retiré qui n’a jamais été public n’a pu être installé que par son auteur.
