# Audit QA et expérience utilisateur de rcord (J47b)

Audit en boîte noire et en boîte blanche du dépôt `rcord` au commit `db83cb1` (30 novembre 2026, après l'audit de sécurité J47a). Aucun fichier de code, de test, de configuration ni de migration n'a été modifié. Ce document et la matrice `docs/audit/matrice-ux-j47b.md` sont les seuls livrables.

## Banc et méthode

- **Serveur** : vrai `rcord-server` debug (`target/debug`, à jour de `2aa4ca6`), base SQLite, pièces jointes et secrets éphémères dans `target/ux-j47b/` (supprimés après l'audit), sans SFU (voix en pair-à-pair, le serveur avertit « SFU unreachable », attendu).
- **Interface** : build `apps/desktop/ui/dist` du jalon J46b (`index-DZLTx7-C.js`), servi sur la même origine par `RCORD_UI_DIR`, donc sous la vraie CSP `img-src 'self' data: blob:`.
- **Navigateur** : Chrome sans interface piloté par `puppeteer-core`, une seule instance par passe, contextes isolés, caméra et micro factices.
- **Comptes réels** :
  - `ux_admin` : administrateur d'instance avec 2FA TOTP ;
  - `ux_alice` : propriétaire du serveur « Atelier UX » ;
  - `ux_bob` : simple membre, sans permission de gestion ;
  - `ux_carol` : membre, propriétaire du serveur « Galerie GIF », promue administratrice sans 2FA pour le test de la garde ;
  - `ux_temp` et `ux_weak` : comptes jetables.
- **Journalisation continue, à chaque action** :
  - `console.error` et `console.warn` ;
  - `pageerror` et promesses rejetées non rattrapées ;
  - violations CSP (`securitypolicyviolation`) ;
  - toute réponse HTTP ≥ 400 ;
  - requêtes échouées ;
  - fuites de rendu (`undefined`, `NaN`, `null`, `[object Object]`, clés brutes, JSON brut, anglais résiduel, dans le texte et dans `aria-label`, `title`, `placeholder`) ;
  - débordements, menus et dialogues hors écran, doubles barres de défilement ;
  - axe-core (WCAG 2 A et AA) ;
  - aux trois tailles 1440×900, 1280×720 et 390×844.
- **Vrais fichiers générés par ffmpeg** :
  - GIF animés de 24 à 135 images (200×200, 480×270, 498×498, 600×240, 960×540, 1280×720) ;
  - bombe 2000×2000×102 ;
  - WebP fixe et animé, PNG transparent, JPEG ;
  - SVG piégé (`onload`, `<script>`), faux PNG (texte), GIF tronqué ;
  - PNG de 11,5 Mo ;
  - MP3, WebM, texte.
- **Faux positifs écartés** :
  - `page.setViewport` avec `isMobile` recharge la page dans Chrome : la fermeture des fenêtres au passage en 390 px venait du banc, pas de rcord ;
  - la modale de création de serveur a bien `role="dialog"` (`CreateGuildModal.svelte:185`), sous une couche qui porte le `data-testid` ;
  - la suppression d'un message se confirme dans le menu (« Confirmer : Supprimer ») ;
  - un mot de passe qui contient le pseudo est admis s'il a au moins 6 autres caractères (`crates/rcord-proto/src/hardening.rs:295-307`) : seul l'indice est en cause (UX-028) ;
  - la réaction d'un utilisateur bloqué est le SEC-011 déjà connu ;
  - le 401 de la première étape de connexion d'un compte à 2FA est le signal attendu.
- **Durées** : toutes mesurées sur un binaire **debug**. Seuls les refus et les plafonds sont transposables à un binaire release ; les durées, elles, sont propres au debug et n'ont pas été mesurées en release.

## 1. Résumé exécutif

L'application est solide sur l'essentiel :
- inscription, connexion, 2FA, sessions, export et suppression du compte ;
- messagerie temps réel complète (Markdown, mentions, réponses, édition, épingles, réactions, fils, recherche, pièces jointes, visionneuse) ;
- XSS neutralisé ;
- file d'envoi hors ligne livrée au retour ;
- blocage expliqué ;
- conversations secrètes chiffrées côté serveur ;
- AutoMod, journal d'audit, webhooks, rôles, invitations ;
- panneau Admin gardé par la 2FA, sauvegarde sous sudo ;
- Echo (14 commandes, minuteurs qui survivent à F5, AFK et retour) ;
- robots (installation, `/ping`, panneau à boutons, refus clair quand le robot est hors ligne) ;
- vocal (popover Connexion, export JSON anonymisé, mode cinéma, plein écran, lecteur réduit) ;
- huit modales vérifiées : `role="dialog"`, `aria-modal`, piège de focus, anneau de focus visible, Échap.

**Aucun défaut bloquant**. Les défauts majeurs touchent la perception directe de l'utilisateur :
- les GIF animés de profil et de serveur ne s'animent pas là où on les attend ;
- une bannière GIF HD est refusée après un long traitement ;
- F5 renvoie toujours sur le premier serveur ;
- le jeton d'un robot se réinitialise d'un seul clic ;
- sur téléphone, le compositeur ne laisse plus voir ce que l'on tape.

### 1.1 Synthèse par sévérité

| Sévérité | Nombre | Identifiants |
|---|---|---|
| Bloquant | 0 | — |
| Majeur | 5 | UX-001 à UX-005 |
| Mineur | 18 | UX-006 à UX-023 |
| Cosmétique | 5 | UX-024 à UX-028 |
| **Total** | **28** | |

### 1.2 Priorités de correction

1. **UX-001 et UX-002 (GIF)** : un seul chantier coordonné avec SEC-017 (section 2).
2. **UX-005 (compositeur sur téléphone)** : l'action principale de l'application.
3. **UX-003 (F5)** : écrire la route courante dans l'URL et la relire au démarrage.
4. **UX-004 (jeton de robot)** : confirmation avant réinitialisation.
5. **Permissions visibles mais refusées** : UX-015, UX-006.
6. **Bruit console et erreurs non rattrapées** : UX-007, UX-008, UX-009, UX-018.
7. **Accessibilité** : UX-012, UX-013, UX-014, UX-019, UX-020.
8. **Mise en page téléphone** : UX-016, UX-017.
9. **Messages et textes** : UX-010, UX-011, UX-022, UX-023, UX-024 à UX-028.

### 1.3 Liste des défauts

| ID | Sévérité | Zone | Titre |
|---|---|---|---|
| UX-001 | Majeur | Médias | GIF animés d'avatar, de bannière et de serveur jamais animés sur la plupart des surfaces, et seulement au survol ailleurs |
| UX-002 | Majeur | Médias | Bannière GIF HD (> 960×540, > 115 images) refusée après un long traitement, avec un message trompeur |
| UX-003 | Majeur | Navigation | F5 renvoie sur le premier serveur du rail : serveur et salon actifs perdus, URL figée à `/` |
| UX-004 | Majeur | Portail Développeur | « Réinitialiser le jeton » agit au premier clic, sans confirmation, et coupe le robot en marche |
| UX-005 | Majeur | Responsive | Compositeur inutilisable sur téléphone : zone de saisie écrasée à ~10 px, bouton éphémère coupé, bouton d'envoi hors écran |
| UX-006 | Mineur | Serveur / permissions | L'onglet Intégrations d'un membre sans droit déclenche quatre requêtes 403 |
| UX-007 | Mineur | PWA | Service worker résolu relativement à la page : erreur « unsupported MIME type » et PWA non enregistrée depuis `/invite/…` ou `/channels/…` |
| UX-008 | Mineur | E2EE | 404 `GET /users/@me/e2ee-key` à chaque chargement de l'accueil d'un compte sans clé |
| UX-009 | Mineur | Hors-ligne | Ouvrir le sélecteur d'emoji hors ligne lève deux erreurs non rattrapées et n'affiche rien |
| UX-010 | Mineur | Social | Ajout d'ami : messages génériques (« Élément introuvable », « Demande refusée : données invalides ») qui restent affichés après une réussite |
| UX-011 | Mineur | Echo | La carte de `/remind` affiche le jeton brut `<t:…:R>` |
| UX-012 | Mineur | Accessibilité | Rail des serveurs `role="list"` avec des boutons enfants directs (axe critique) |
| UX-013 | Mineur | Accessibilité | Menu contextuel `role="menu"` contenant `input` et `output` (axe critique) |
| UX-014 | Mineur | Accessibilité | Sélecteur « Jeux courants… » sans nom accessible (axe critique) |
| UX-015 | Mineur | Serveur / permissions | Un membre sans droit ouvre « Paramètres du serveur » ; nom, icône et bannière y restent actifs puis échouent en 403 |
| UX-016 | Mineur | Responsive | Visite d'accueil coupée à gauche sur 390 px |
| UX-017 | Mineur | Responsive | Paramètres utilisateur sur téléphone : navigation et contenu empilés en deux zones défilantes |
| UX-018 | Mineur | Social | Indication d'écriture vers un correspondant qui m'a bloqué : 403 en console |
| UX-019 | Mineur | Accessibilité | Contrastes insuffisants : sous-titre et rubriques de la création de serveur, pastille de qualité du popover vocal |
| UX-020 | Mineur | Accessibilité | `aria-label` interdit sur le `span` du badge officiel |
| UX-021 | Mineur | Social | Blocage et retrait d'ami sans confirmation, et pas de liste « Bloqués » |
| UX-022 | Mineur | Social / vocal | Appel vers un correspondant qui m'a bloqué : bandeau générique « Action refusée : vous n'avez pas la permission nécessaire » |
| UX-023 | Mineur | Boîte de réception | Aperçus « Non lus » en Markdown brut (`**Nouvelle connexion…`) |
| UX-024 | Cosmétique | Textes | Tutoiement et vouvoiement mêlés dans l'interface |
| UX-025 | Cosmétique | Textes | « Ouvrir le chat de le salon vocal General » |
| UX-026 | Cosmétique | Recherche | Suggestions `from:` qui répètent le pseudo (« ux_alice ux_alice ») |
| UX-027 | Cosmétique | Barre utilisateur | Pseudo de 8 caractères tronqué à 1440 px (« ux_a… ») |
| UX-028 | Cosmétique | Inscription | L'indice du mot de passe contredit la règle appliquée |

## 2. Diagnostic complet du bug des GIF animés

### 2.1 Ce qui a été mesuré

**Envois réels**, mêmes routes multipart que l'interface :

| Fichier | Route | Statut | Durée (debug) | Fichiers servis |
|---|---|---|---|---|
| `avatar_sq.gif` 200×200, 24 im. | avatar | 200 | 0,1 s | `a_…` PNG fixe + `a_…_gif` 24 images |
| `avatar_rect.gif` 480×270, 30 im. | avatar | 200 | 3,4 s | `_gif` 30 images, recadré carré |
| `avatar_498.gif` 498×498, 60 im. | avatar | 200 | 9,9 s | `_gif` 60 images |
| `anim.webp` 256×256, 20 im. | avatar | 200 | 1,9 s | `_gif` 20 images (WebP converti en GIF) |
| `banner_ok.gif` 600×240, 45 im. | bannière | 200 | 0,6 s | `_gif` 45 images |
| `banner_960.gif` 960×540, 135 im. | bannière | 200 | 1,4 s | `_gif` 135 images (chemin de copie) |
| `banner_hd.gif` 1280×720, 135 im., 2,3 Mo | bannière | **400** | **110 s** | refusé : « the image exceeds the processing limits » |
| `bomb_canvas.gif` 2000×2000, 102 im. | avatar | 400 | 1,9 s | refusé (limites) |
| `corrupt.gif` tronqué | avatar | 400 | 33 ms | « the image could not be decoded » |
| `avatar_498.gif` | icône de serveur | 200 | 10,2 s | `_gif` 60 images |
| `banner_ok.gif` | bannière de serveur | 200 | 0,6 s | `_gif` 45 images |
| `avatar_sq.gif` | icône de groupe de MP | 200 | — | `a_…` |
| `emoji_anim.gif` | emoji | 200 | — | `.gif` animé, affiché animé |

`GET <url>_gif` répond `200 image/gif` avec toutes les images. Le stockage n'est donc pas en cause.

**Même chemin par l'interface** (Paramètres → Profils, `avatar-input` et `banner-upload`) :
- `avatar_rect.gif` : « Envoi… », puis aperçu `_gif` en 4 s sans rechargement ;
- chez Bob, ouvert en parallèle : nouvel avatar reçu en direct dans la liste des membres, la ligne d'ami et l'entrée de MP, mais en image fixe ;
- `banner_ok.gif` : aperçu `_gif` ;
- « Retirer l'avatar » et « Retirer la bannière » : retour aux initiales, propagé en direct chez Bob ;
- `banner_hd.gif` : « Envoi… » pendant plus de 90 s, section désactivée, sans progression ni annulation.

**Rendu chez Alice** (1440×900, préférence par défaut « au survol »), relevé par l'attribut `src` de chaque `<img>` :

| Surface | Au repos | Au survol | Préférence « toujours » | Mouvement réduit |
|---|---|---|---|---|
| Messages (`RichMessage`) | fixe | `_gif` | `_gif` | fixe |
| Liste des membres | fixe | `_gif` | `_gif` | fixe |
| Popout et profil complet (avatar, bannière) | `_gif` | `_gif` | `_gif` | fixe |
| Paramètres → Profils, aperçu | `_gif` | `_gif` | `_gif` | fixe |
| **Barre utilisateur (`self-avatar`)** | fixe | **fixe** | **fixe** | fixe |
| **Carte de « Mon compte »** | fixe | **fixe** | **fixe** | fixe |
| **Aperçu du profil de serveur** | fixe | **fixe** | **fixe** | fixe |
| **Icône du serveur dans le rail** | fixe | **fixe** | **fixe** | fixe |
| **Icône de l'en-tête du serveur** | fixe | **fixe** | **fixe** | fixe |
| **Bannière du serveur (liste des salons)** | fixe | **fixe** | **fixe** | fixe |
| **Aperçus icône et bannière (Paramètres serveur → Vue d'ensemble)** | fixe | **fixe** | **fixe** | fixe |

### 2.2 Chaîne maillon par maillon

1. **Sélection du fichier.**
   - `accept="image/png,image/jpeg,image/gif,image/webp"` :
     - `components/settings/ProfilesSettings.svelte:14`, `:166`, `:195` ;
     - `components/GuildSettings.svelte:41` ;
     - `components/GuildProfileSettings.svelte:15` ;
     - `components/UserPopover.svelte:52`.
   - **Sain.**
2. **Prévisualisation et recadrage.**
   - Aucun outil de recadrage. Les seuls `canvas`, `toBlob` ou `drawImage` de l'interface sont dans `LightboxGallery.svelte`, `WhiteboardStage.svelte`, `lib/cameraEffects.ts`, `lib/desktopCapture.ts`, `lib/relay/video.ts` et `lib/streamPreview.ts`, hors du chemin des images de profil.
   - `pickAvatar` et `pickBanner` (`ProfilesSettings.svelte:60-96`) passent le `File` brut à `changeAvatar` et `changeBanner` (`lib/store.ts:9061-9092`).
   - Ces fonctions l'envoient sans transformation par `postForm` (`lib/api.ts:2085-2109`).
   - **Rien n'aplatit le GIF côté client.**
3. **Réception.**
   - Écriture en flux avec plafond (`crates/rcord-server/src/api/profile_media.rs:141-166`).
   - Reconnaissance par les octets (`crates/rcord-server/src/storage/media.rs:174-182`).
   - **Sain.**
4. **Traitement** : `media::render` (`media.rs:918-950`).
   1. Décode la première image et écrit l'image fixe recadrée (`:924-926`).
   2. **Décode toutes les images** pour les compter (`frame_count`, `:789-806`, appelé `:929`).
   3. Si le cadre est conservé, copie l'animation telle quelle (`copy_animation`, `:625-664`) ; sinon il la **redécode et la ré-encode image par image** (`resize_animation`, `:832-850`, puis `write_frames`, `:870-916`).
   4. `write_frames` refuse dès que la sortie cumulée dépasse `ANIMATION_OUTPUT_PIXELS = 60_000_000` (`:27`, contrôle `:887`).
   - Pour une bannière, la sortie vaut 960 × 540 = 518 400 pixels par image : le plafond tombe à **115 images**.
   - Un GIF 1280×720 de 135 images (9 s à 15 i/s) est donc décodé en entier, redimensionné image par image, puis refusé à la 116ᵉ image : 110 s en debug, pendant lesquelles l'envoi occupe un des deux créneaux d'image (`state.rs:27`) ; quand les deux sont pris, les autres attendent 20 s puis reçoivent 503 (`api/uploads.rs:44`).
   - Le même GIF à 960×540 passe en 1,4 s par le chemin de copie, qui n'a que le plafond de 400 millions de pixels (`:25`).
5. **Nommage et service.**
   - Un rendu animé est rangé sous `a_<id>_<jeton>`, image fixe PNG, plus `a_<id>_<jeton>_gif` (`profile_media.rs:87-95`).
   - L'animation est servie en `image/gif` avec `nosniff` et une CSP d'image (`profile_media.rs:97-105`, `:307-339`).
   - Les colonnes `avatar_url` et `banner_url` ne contiennent que le chemin **fixe**.
   - **Sain, mais l'animation n'est qu'implicite** : le client doit deviner `_gif` d'après le préfixe `a_`.
6. **Choix de l'animation côté client.**
   - `animatedAvatarUrl` (`lib/api.ts:2172-2178`) ajoute `_gif` quand le nom commence par `a_`.
   - Elle n'est appelée que dans huit composants :
     - `ActiveNowPanel`, `DmView` (MP 1-à-1), `FullProfileModal`, `MemberList`, `RichMessage` ;
     - `ProfilesSettings`, `UserPopover`, `VoiceParticipants`.
   - Ailleurs, `avatarSource` (`lib/format.ts:119-121`) rend toujours l'image fixe.
   - Surfaces qui n'animent jamais :
     - `UserBar.svelte:44` et `:251` ;
     - `AccountSettings.svelte:76` ;
     - `GuildProfileSettings.svelte:30` ;
     - `RailGuild.svelte:20` et `RailFolder.svelte:96` ;
     - `ChannelList.svelte:71-72` (icône et bannière du serveur) ;
     - `GuildSettings.svelte:128-129` ;
     - `DmView.svelte:429` (icône de groupe) et `GroupSettings.svelte:36` ;
     - `CallBanner.svelte:19` ;
     - `AccountSwitcherModal.svelte:77` ;
     - `InviteCard.svelte:27` et `InviteLanding.svelte:35-36` ;
     - `DiscoverView.svelte:197-245` et `DiscoverDetails.svelte:39-40` ;
     - `StageView.svelte:57` et `StageParticipants.svelte:95` ;
     - `StreamViewer.svelte:88` ;
     - `ReactionDetailsModal.svelte:136` ;
     - `CloseFriendsSettings.svelte:41` ;
     - `guild/GuildMembers.svelte:41` ;
     - `VoiceInviteToast.svelte:30`, `BotInvite.svelte:37`, `InviteModal.svelte:213` ;
     - `settings/OverlaySettings.svelte:110`.
7. **Préférence d'animation.**
   - `animates` (`lib/avatarMotion.ts:32-34`) n'anime qu'au survol par défaut : choix J12 n° 9, « avatars animés au survol et à la parole, figés en mouvement réduit ».
   - La préférence « toujours » n'est gardée que dans le `localStorage` de l'appareil (`avatarMotion.ts:7-17`). Elle n'est ni synchronisée ni connue d'un nouvel appareil.
   - Le réglage système « réduire les animations » l'emporte sur tout.
8. **Messages d'erreur.**
   - Le serveur renvoie le texte anglais de `MediaError` (`profile_media.rs:214`).
   - L'interface remplace **tout** 400 par « Image refusée : envoyez une image PNG, JPEG, GIF ou WebP valide » (`lib/store.ts:9066` et `:9083`). Un GIF valide mais trop long reçoit donc un message faux.

### 2.3 Causes racines

**Côté interface : cause principale du « ça ne marche pas ».**
- L'avatar animé n'apparaît jamais là où l'utilisateur regarde son propre profil : la barre utilisateur, la carte « Mon compte », l'aperçu du profil de serveur.
- Les icônes et bannières de serveur, de groupe et d'invitation ne sont jamais animées, nulle part.
- Les messages et la liste des membres n'animent qu'au survol par défaut. Une personne qui a envoyé un GIF le voit donc figé presque partout.

**Côté serveur.**
- Les GIF de bannière au-delà de 960×540 passent par un ré-encodage plafonné à 115 images. Ils sont décodés plusieurs fois avant d'être refusés.
- Le message renvoyé est anglais, puis masqué par un texte trompeur.

### 2.4 Piste de correction coordonnée (avec SEC-017)

**Serveur** (`media.rs`) :
- Une seule passe d'en-têtes avant tout décodage, comme le demande SEC-017 :
  - lire `next_frame_info()` image par image ;
  - cumuler toile × images et largeur × hauteur de chaque image ;
  - refuser **avant** de décoder dès que `GIF_MAX_FRAMES`, `GIF_MAX_TOTAL_PIXELS` ou le plafond de sortie est dépassé.
- Calculer le plafond de sortie depuis la cible (`Fit::target`) et le nombre d'images connu, pour refuser en quelques millisecondes.
- Pour garder plus d'images, deux voies :
  - relever `ANIMATION_OUTPUT_PIXELS` pour les bannières (960 × 540 × 300 images ≈ 155 Mpx, à mesurer sur le Pi) ;
  - ou sous-échantillonner les images (une sur deux, délais cumulés) au lieu de refuser.
- Réutiliser les images décodées par `frame_count` au lieu de redécoder dans `resize_animation`.
- Renvoyer un code d'erreur stable, par exemple 40xxx « animation trop longue : N images au maximum à cette taille », plutôt que le texte de `MediaError`.

**Interface** :
- Une fonction unique `avatarPicture(url, { hovering, always })` dans `lib/format.ts`, utilisée par **toutes** les surfaces de la liste du 2.2-6, y compris les icônes et bannières de serveur et de groupe.
- La barre utilisateur et les aperçus des paramètres animés sans condition de survol, sauf mouvement réduit.
- Synchroniser la préférence « toujours » dans les préférences serveur (`UiPreferences`).
- Mapper les nouveaux codes d'erreur (taille, durée, images) vers des messages précis dans `changeAvatar`, `changeBanner` et `changeGuildArtwork`.

**Contraintes conservées** :
- sniffing par octets ;
- plafonds de poids (8 et 10 Mio) ;
- plafonds de pixels ;
- CSP `img-src 'self' data: blob:` : toutes les images restent servies par `/api/v1/avatars/` ;
- `nosniff` et CSP propre au média.

**Risques de régression** :
- les GIF légitimes à petite toile et nombreuses images doivent rester acceptés, avec le même budget que `composited_budget` ;
- une animation sur toutes les surfaces coûte du décodage dans les longues listes. Garder le survol dans les listes de plus de N éléments et `loading="lazy"`.

## 3. Détail des défauts

### UX-001 — GIF animés d'avatar, de bannière et de serveur jamais animés sur la plupart des surfaces

- **Sévérité** : Majeur. **Zone** : médias, profils, serveurs.
- **Localisation** : section 2.2, maillons 6 et 7. Principaux points :
  - `apps/desktop/ui/src/components/UserBar.svelte:44` et `:251` ;
  - `components/RailGuild.svelte:20` ;
  - `components/ChannelList.svelte:71-72` ;
  - `components/GuildSettings.svelte:128-129` ;
  - `components/AccountSettings.svelte:76` ;
  - `lib/avatarMotion.ts:11-17` et `:32-34`.
- **Reproduction** :
  1. Paramètres → Profils → Avatar → `avatar_sq.gif`.
  2. Regarder la barre utilisateur, la carte « Mon compte », la liste des membres et les messages sans survol.
  3. Paramètres serveur → icône `avatar_498.gif`, puis regarder le rail.
- **Observé** :
  - `self-avatar`, la carte, le rail, l'en-tête et la bannière de serveur restent en `a_…` fixe, même avec la préférence « toujours » ;
  - messages et membres fixes tant qu'on ne survole pas.
- **Attendu** : animation visible au moins sur ses propres surfaces et sur les icônes de serveur (comportement Discord), dans le respect du mouvement réduit.
- **Correction** : section 2.4, interface.
- **Risque** : coût de décodage dans les longues listes.

### UX-002 — Bannière GIF HD refusée après un traitement très long, avec un message trompeur

- **Sévérité** : Majeur. **Zone** : médias.
- **Localisation** :
  - `crates/rcord-server/src/storage/media.rs:27`, `:789-806`, `:832-850`, `:887`, `:929` ;
  - `crates/rcord-server/src/api/profile_media.rs:214` ;
  - `apps/desktop/ui/src/lib/store.ts:9083`.
- **Reproduction** : envoyer en bannière un GIF de 1280×720 et 135 images (2,3 Mo).
- **Observé** :
  - 110 s de traitement (debug) ;
  - puis `400 {"code":40000,"message":"the image exceeds the processing limits"}` ;
  - l'interface affiche « Image refusée : envoyez une image PNG, JPEG, GIF ou WebP valide » ;
  - pendant ce temps, l'envoi occupe un des deux créneaux de traitement d'image du serveur ;
  - par l'interface : « Envoi… » et toute la section Avatar et Bannière désactivée pendant plus de 90 s, sans progression ni annulation (le message final est celui de `store.ts:9083`, lu dans le code, non capturé à l'écran).
- **Attendu** : refus immédiat avec la limite exprimée en images ou en durée, ou acceptation après sous-échantillonnage.
- **Pourquoi Majeur** : un format courant de bannière animée (1280×720, 9 s) est refusé quel que soit le binaire, avec un message qui dit le fichier invalide. La durée de 110 s n'est qu'aggravante et propre au debug.
- **Correction** : section 2.4, serveur.
- **Risque** : budget de pixels à garder cohérent avec SEC-017.

### UX-003 — F5 renvoie sur le premier serveur : navigation perdue, URL figée

- **Sévérité** : Majeur. **Zone** : navigation, persistance.
- **Localisation** :
  - `apps/desktop/ui/src/lib/store.ts:5876-5879` : le chemin n'est lu qu'au démarrage, pour les liens de message et de salon ;
  - `store.ts:5870` et `:6205` : `history.replaceState(null, "", "/")` ;
  - aucun `pushState` ni `replaceState` à la navigation.
- **Reproduction** : Bob ouvre « Atelier UX › #second », puis F5.
- **Observé** :
  - avant F5 : `location.pathname = "/"`, en-tête `# second` ;
  - après F5 : en-tête `# general` du **premier serveur du rail** (« Galerie GIF »).
  - Les compteurs de non-lus et de mentions d'« Atelier UX » sont bien gardés (« messages non lus, 1 mention »).
- **Attendu** : retour sur le serveur et le salon ouverts, ou au moins sur le dernier serveur visité.
- **Correction** :
  - écrire `/channels/<guild>/<channel>` (et `/channels/@me/<dm>`) par `history.replaceState` à chaque navigation ;
  - réutiliser `channelPathTarget` au démarrage ;
  - repli sur un dernier emplacement gardé dans `localStorage`.
- **Risque** : liens profonds vers des salons devenus invisibles (déjà traité par `linkNav`) ; voir aussi UX-007, car le service worker se résout relativement au chemin.

### UX-004 — « Réinitialiser le jeton » du robot sans confirmation

- **Sévérité** : Majeur. **Zone** : Portail Développeur.
- **Localisation** : `apps/desktop/ui/src/components/settings/DeveloperPortal.svelte:409` (bouton) et `:169-176` (`resetToken` appelle l'API sans confirmation).
- **Reproduction** : Paramètres → Portail Développeur → application en ligne → onglet Robot → « Réinitialiser le jeton ».
- **Observé** :
  - aucun dialogue ;
  - le nouveau jeton s'affiche ;
  - le robot en marche est aussitôt déconnecté (« the gateway refused the bot token (invalid session) »).
- **Attendu** : confirmation explicite, avec sudo ou mot de passe comme pour les autres actions destructrices, et l'avertissement que le robot sera coupé.
- **Correction** : confirmation en deux temps comme « Confirmer : Supprimer », ou `SudoPrompt`.
- **Risque** : aucun.

### UX-005 — Compositeur inutilisable sur téléphone

- **Sévérité** : Majeur. **Zone** : responsive, messagerie.
- **Localisation** : `apps/desktop/ui/src/components/Composer.svelte:1162-1163` et `:1189`, et la rangée d'actions du compositeur (pièce jointe, emoji, GIF, message vocal, dessin, sondage, silencieux, éphémère, envoi) qui ne se replie pas sous 768 px.
- **Reproduction** : page ouverte directement en 390×844 (sans redimensionnement), salon `#general`.
- **Observé** :
  - la zone de saisie est écrasée à ~10 px : le texte d'invite « Envoyer un message… » se replie lettre par lettre (« E r ») ;
  - le bouton « Message éphémère » occupe x 363→407 (coupé) ;
  - le bouton d'envoi (`Composer.svelte:1189`, `title="Envoyer"`) occupe x 411→455, entièrement hors écran ;
  - la recherche de l'en-tête est tronquée (« Recherc ») ;
  - constat appuyé par une capture prise pendant l'audit (non versionnée).
- **Attendu** : zone de saisie pleine largeur, actions secondaires repliées dans un menu « + », bouton d'envoi visible.
- **Correction** : sous 768 px, n'afficher que pièce jointe, saisie et envoi, et regrouper le reste dans un menu.
- **Risque** : les raccourcis et l'ordre de tabulation des actions déplacées.

### UX-006 — Onglet Intégrations : quatre requêtes 403 pour un membre sans droit

- **Sévérité** : Mineur. **Zone** : serveur.
- **Localisation** : `components/guild/GuildIntegrations.svelte`, `guild/FeedIntegrations.svelte`, `guild/FollowedChannels.svelte` (chargements au montage).
- **Reproduction** : Bob → Paramètres du serveur → Webhooks & Bots.
- **Observé** :
  - `GET /guilds/{id}/webhooks`, `/applications`, `/feeds`, `/follows` → 403, chacun journalisé en erreur console ;
  - le panneau des flux affiche alors le message serveur brut, en anglais : « missing permission ».
- **Attendu** : aucune requête sans `MANAGE_WEBHOOKS` ou `MANAGE_GUILD`, et un état « réservé aux gestionnaires ».
- **Correction** : contrôle de permission avant chargement.
- **Risque** : aucun.

### UX-007 — Service worker résolu relativement à la page

- **Sévérité** : Mineur. **Zone** : PWA.
- **Localisation** : `apps/desktop/ui/src/lib/pwa.ts:1` et `:18-20` (`new URL("sw.js", document.baseURI)`, portée relative).
- **Reproduction** : ouvrir `http://hôte/invite/<code>` ou un lien `/channels/<g>/<c>`.
- **Observé** :
  - « The script has an unsupported MIME type ('text/html') » ;
  - le serveur répond `index.html` pour `/invite/sw.js` ;
  - la PWA et le cache hors ligne ne sont pas enregistrés depuis ces entrées.
- **Attendu** : `/sw.js`, portée `/`.
- **Correction** : `new URL("/sw.js", location.origin)`.
- **Risque** : aucun.

### UX-008 — 404 silencieux `GET /users/@me/e2ee-key`

- **Sévérité** : Mineur. **Zone** : E2EE.
- **Localisation** : `apps/desktop/ui/src/lib/secretDm.ts:61` et `:114` (sonde de la clé publiée au chargement de l'accueil).
- **Reproduction** : nouveau compte → accueil.
- **Observé** : `404` et « Failed to load resource » en console, sur chaque compte de l'audit.
- **Attendu** : aucune erreur pour l'état normal « pas de clé ».
- **Correction** : côté serveur, `204` ou `200 null` pour « pas de clé » ; ou côté client, ne sonder qu'à l'ouverture d'une conversation secrète.
- **Risque** : adapter `serverKey`.

### UX-009 — Sélecteur d'emoji hors ligne : deux erreurs non rattrapées

- **Sévérité** : Mineur. **Zone** : hors-ligne.
- **Localisation** : `apps/desktop/ui/src/components/Composer.svelte:940` (`{#await import("./EmojiPicker.svelte") then picked}` sans `{:catch}`).
- **Reproduction** : couper le réseau → cliquer le bouton emoji du compositeur.
- **Observé** :
  - `pageerror` « Unable to preload CSS for /assets/EmojiPicker-….css » ;
  - « Failed to fetch dynamically imported module: …/emojiCatalog-….js » ;
  - aucun retour visible.
- **Attendu** : message « indisponible hors ligne » et aucune erreur non rattrapée.
- **Correction** : ajouter `{:catch}`, comme pour les hôtes d'`App.svelte` ; ou précharger le morceau dans le service worker.
- **Risque** : aucun.

### UX-010 — Ajout d'ami : messages génériques et bandeau qui persiste

- **Sévérité** : Mineur. **Zone** : social.
- **Localisation** :
  - `apps/desktop/ui/src/lib/store.ts:7396` (`run(() => api.requestFriendByName(name))`) ;
  - libellés génériques `store.ts:667` et `:1175`.
- **Reproduction** : Accueil → Ajouter un ami → `ux_personne`, puis son propre pseudo, puis `ux_bob`.
- **Observé** :
  - « Élément introuvable » et « Demande refusée : données invalides » dans le bandeau d'erreur ;
  - ce bandeau reste affiché à côté de « Demande envoyée à ux_bob. ».
- **Attendu** : « Aucun utilisateur ne porte ce nom », « Vous ne pouvez pas vous ajouter vous-même » ; bandeau effacé à la réussite suivante.
- **Correction** : `attempt` avec libellés dédiés, comme `changeAvatar` ; vider `app.error` au succès.
- **Risque** : aucun.

### UX-011 — Carte `/remind` : jeton d'horodatage brut

- **Sévérité** : Mineur. **Zone** : Echo.
- **Localisation** : `apps/desktop/ui/src/lib/echoRun.ts:1370`. Le texte contient `timestampToken(when.at, "R")`, rendu par la carte sans l'analyseur d'horodatages.
- **Reproduction** : `/remind 5m relire`.
- **Observé** : « Echo vous le rappellera lundi 30 novembre à 19:30 (<t:1796063401:R>) ».
- **Attendu** : « dans 5 minutes ».
- **Correction** : rendre le corps des cartes par le même analyseur que les messages, ou formater côté client.
- **Risque** : aucun.

### UX-012 — Rail des serveurs : `role="list"` avec boutons directs

- **Sévérité** : Mineur. **Zone** : accessibilité.
- **Localisation** : `apps/desktop/ui/src/components/ServerList.svelte:106`.
- **Observé** : axe `aria-required-children` (critique) sur `.guilds`, enfants `button[aria-haspopup]` et `button[aria-label]`, sur toutes les vues.
- **Correction** : envelopper chaque entrée dans `role="listitem"`, ou retirer `role="list"`.

### UX-013 — Menu contextuel : `input` et `output` sous `role="menu"`

- **Sévérité** : Mineur. **Zone** : accessibilité.
- **Localisation** : `apps/desktop/ui/src/components/ContextMenu.svelte:295-299` (entrée `slider`).
- **Observé** : axe `aria-required-children` (critique) sur `.menu` (clic droit sur un membre ou un participant vocal).
- **Correction** : entrée `role="menuitem"` contenant un curseur `role="slider"`, ou curseur hors du menu.

### UX-014 — Sélecteur « Jeux courants… » sans nom accessible

- **Sévérité** : Mineur. **Zone** : accessibilité.
- **Localisation** : `apps/desktop/ui/src/components/settings/ActivitySettings.svelte:227` (`RcordSelect testid="game-preset"` sans `label`).
- **Observé** : axe `button-name` (critique), onglet Jeux enregistrés.
- **Correction** : passer `label="Jeux courants"`.

### UX-015 — Paramètres du serveur ouverts à un membre sans droit, contrôles actifs puis refusés

- **Sévérité** : Mineur. **Zone** : serveur, permissions.
- **Localisation** :
  - `apps/desktop/ui/src/lib/settingsTree.ts:438-446` : Vue d'ensemble, Rôles, Emojis, Autocollants et Soundboard toujours listés ;
  - `components/GuildMenu.svelte` : « Paramètres du serveur » sans condition ;
  - `components/GuildSettings.svelte` : champs `guild-icon-input`, `guild-banner-input` et nom actifs.
- **Reproduction** : Bob (aucune permission) → menu du serveur → Paramètres du serveur → Vue d'ensemble → changer le nom ou l'icône.
- **Observé** : 11 onglets visibles ; `POST /guilds/{id}/icon` → 403 ; message « Il faut la permission « Gérer le serveur » ».
- **Attendu** : lecture seule ou onglets masqués sans `MANAGE_GUILD` (Discord ne montre pas ces paramètres).
- **Correction** : dériver de `GuildGrants` l'affichage des onglets et l'état `disabled` des champs, sauf Profil, Export et Quitter.
- **Risque** : faible.

### UX-016 — Visite d'accueil coupée à gauche sur téléphone

- **Sévérité** : Mineur. **Zone** : responsive.
- **Localisation** : `apps/desktop/ui/src/components/OnboardingTour.svelte:76` (`width: min(380px, calc(100vw - 32px))`) et `:181-185`.
- **Observé** : dialogue mesuré de x = −20 à 374 sur 390 px ; le bord gauche est coupé.
- **Correction** : `left: 16px; right: 16px; width: auto` sous 768 px, et `box-sizing: border-box`.

### UX-017 — Paramètres utilisateur sur téléphone : deux zones défilantes empilées

- **Sévérité** : Mineur. **Zone** : responsive.
- **Localisation** : `apps/desktop/ui/src/components/SettingsShell.svelte` (barre latérale et corps sous 768 px).
- **Observé** : à 390×844, la navigation occupe ~40 % de la hauteur et défile séparément ; le contenu ne garde que la moitié inférieure.
- **Attendu** : liste plein écran, puis page de réglage plein écran avec un retour.
- **Correction** : mode « pile » sous 768 px.

### UX-018 — Indication d'écriture vers un correspondant qui m'a bloqué : 403 en console

- **Sévérité** : Mineur. **Zone** : social.
- **Localisation** : `apps/desktop/ui/src/lib/api.ts:1408` (`POST /dms/{id}/typing`).
- **Observé** : `POST /dms/{id}/typing` → 403 et une erreur console. Une occurrence relevée pendant l'audit ; l'interface renvoie l'indication à chaque reprise de saisie.
- **Correction** : ne plus envoyer `typing` après un premier 403 sur cette conversation ; ou côté serveur, `204` silencieux.

### UX-019 — Contrastes insuffisants

- **Sévérité** : Mineur. **Zone** : accessibilité.
- **Localisation et mesures** :
  - `components/CreateGuildModal.svelte`, `#create-guild-subtitle` : 4,07:1 (#797e86 sur #1b1e27) ;
  - même fichier, `.section` : 3,19:1 (#686d75) ;
  - `components/VoiceConnectionTab.svelte:448`, `.tone` : 3,93:1 (#10b981 sur #204947, 11 px).
- **Note** : les lignes désactivées des paramètres (4,06:1) sont exemptées par WCAG et non retenues. Les 6 thèmes ne donnent aucune violation axe sur la vue serveur.
- **Correction** : jetons `--rcord-text-muted` plus clairs ; `.tone` en 12 px gras ou avec un fond plus sombre.

### UX-020 — `aria-label` interdit sur le badge officiel

- **Sévérité** : Mineur. **Zone** : accessibilité.
- **Localisation** : `apps/desktop/ui/src/components/OfficialBadge.svelte:14`.
- **Observé** : axe `aria-prohibited-attr` (sérieux) dans le panneau Admin.
- **Correction** : `role="img"` sur le `span`, ou texte masqué visuellement.

### UX-021 — Blocage et retrait d'ami sans confirmation, pas de liste « Bloqués »

- **Sévérité** : Mineur. **Zone** : social.
- **Localisation** : `apps/desktop/ui/src/components/DmView.svelte:295-302` (bouton « Bloquer » direct) et `:38-43` (onglets En ligne, Tous, En attente, Ajouter un ami).
- **Observé** :
  - un clic sur « Bloquer » bloque aussitôt ;
  - un clic sur « Retirer » supprime l'amitié aussitôt (Carol retirée sans dialogue) ;
  - les bloqués restent mêlés à « Tous » avec « Débloquer ».
- **Correction** : confirmation en deux temps, comme « Confirmer : Supprimer » des messages ; onglet « Bloqués ».

### UX-022 — Appel refusé par blocage : message générique

- **Sévérité** : Mineur. **Zone** : vocal, social.
- **Observé** :
  - `POST /voice/join` → 403 ;
  - bandeau « Action refusée : vous n'avez pas la permission nécessaire » ;
  - l'envoi de message, lui, est bien expliqué par la carte Echo « Message privé impossible ».
- **Correction** : même carte explicative pour l'appel.

### UX-023 — Boîte de réception : aperçus en Markdown brut

- **Sévérité** : Mineur. **Zone** : boîte de réception.
- **Localisation** : `apps/desktop/ui/src/components/InboxPopover.svelte:481` (`messageExcerpt($app, message, 140)` rendu tel quel).
- **Reproduction** : Bob ouvre la boîte de réception, onglet « Non lus », avec un message non lu du compte système `rcord`.
- **Observé** : « rcord **Nouvelle connexion à votre c… », astérisques visibles.
- **Attendu** : texte brut sans balises Markdown (gras retiré), comme dans les notifications.
- **Correction** : extrait passé par l'analyseur Markdown en mode texte, ou par une fonction qui retire les balises.

### UX-024 — Tutoiement et vouvoiement mêlés

- **Sévérité** : Cosmétique. **Zone** : textes.
- **Localisation** :
  - `components/LoginScreen.svelte:215` (« ni ton nom d'utilisateur ») ;
  - `components/AdminPanel.svelte:776` (« Active d'abord la double authentification ») ;
  - `components/DiscoverView.svelte:382` (« Vérifie l'orthographe ») et le bandeau « Trouve ta communauté… il y a une place pour toi » ;
  - `components/guild/GuildDiscovery.svelte` (« Choisis une catégorie avant de rendre le serveur public. ») ;
  - vue du modérateur (`components/VoiceToolsLayer.svelte`, « Seulement visible par toi ») ;
  - le reste de l'interface vouvoie.
- **Correction** : harmoniser sur le vouvoiement.

### UX-025 — « Ouvrir le chat de le salon vocal General »

- **Sévérité** : Cosmétique.
- **Localisation** : `apps/desktop/ui/src/components/ChannelList.svelte:374`.
- **Correction** : libellé construit avec l'article contracté (« du salon vocal »).

### UX-026 — Suggestions `from:` qui répètent le pseudo

- **Sévérité** : Cosmétique.
- **Localisation** : `apps/desktop/ui/src/components/SearchBar.svelte:222-223`.
- **Observé** : « ux_alice ux_alice » quand le nom d'affichage est vide.
- **Correction** : ne pas afficher l'indice s'il est égal au libellé.

### UX-027 — Pseudo tronqué dans la barre utilisateur

- **Sévérité** : Cosmétique.
- **Localisation** : `apps/desktop/ui/src/components/UserBar.svelte:430-436`.
- **Observé** : « ux_a… » à 1440 px.
- **Correction** : réduire les chevrons ou les grouper.

### UX-028 — Indice de mot de passe contradictoire

- **Sévérité** : Cosmétique.
- **Localisation** : `apps/desktop/ui/src/components/LoginScreen.svelte:215`, face à `crates/rcord-proto/src/hardening.rs:295-307`.
- **Observé** : l'indice promet « ni ton nom d'utilisateur » ; `ux_weak_password` est accepté pour `ux_weak`.
- **Correction** : « ne pas se limiter à votre nom d'utilisateur ».

## 4. Zones vérifiées et jugées saines

- **Authentification** :
  - champs vides ;
  - pseudo pris ;
  - mot de passe faible ;
  - identifiants invalides (même message pour un compte inconnu) ;
  - 2FA (QR, mauvais code, 8 codes, désactivation) ;
  - sessions et révocation ;
  - export ;
  - suppression avec mot de passe ;
  - connexion admin avec TOTP.
- **Paramètres utilisateur** :
  - 21 onglets web sans fuite de rendu ;
  - axe : seulement UX-014 et des lignes désactivées exemptées ;
  - recherche avec résultat, état vide et Échap ;
  - 6 thèmes appliqués (capture du thème Clair) ;
  - réglages modifiés puis retrouvés après F5 (contraste élevé, aperçus de liens, notifications avec `PATCH` 200, clips, partage d'activité, mode streamer) ;
  - accent et taille de police appliqués ;
  - confidentialité des MP « amis seulement » appliquée (MP refusé en 403) ;
  - surnom de serveur vu par Bob ;
  - documentation développeur (4 sujets, bascule Python) ;
  - avis de confidentialité ;
  - Mode Streamer ;
  - studio CSS (`url()` réseau bloquée avec message) et mode sans échec ;
  - multi-comptes (ajout de Carol, bascule, retour).
- **Profil** :
  - statut Ne pas déranger et statut personnalisé avec durée, vus par Bob en direct ;
  - bio (HTML affiché en texte) et pronoms ;
  - avatar et bannière par l'interface, aperçu animé ;
  - suppression propagée en direct.
- **Messagerie** :
  - temps réel ;
  - Markdown complet et blocs de code ;
  - mentions ;
  - XSS rendu en texte ;
  - réponse, édition, suppression confirmée ;
  - réactions Unicode et détail ;
  - épingles ;
  - lien copié ;
  - 5 fichiers ;
  - visionneuse ;
  - glisser-déposer, collage ;
  - fichier de 11,5 Mo refusé clairement ;
  - SVG et faux PNG servis en téléchargement ;
  - fils ;
  - recherche ;
  - message vocal ;
  - silencieux et éphémère (5 min) ;
  - signets ;
  - rappel par la modale ;
  - onglets de la boîte de réception ;
  - signalement (vu dans l'onglet Signalements du serveur) ;
  - sondage avec vote reçu en direct ;
  - transfert reçu dans le MP ;
  - autocollant envoyé par le sélecteur et reçu ;
  - aperçu YouTube ;
  - sélecteur GIF (état vide) ;
  - Unicode composé ;
  - compteur de 4 000 caractères.
- **Hors-ligne** :
  - bannière ;
  - message mis en attente, puis livré au retour ;
  - file vidée.
- **Social** :
  - demandes d'ami (refus, annulation, acceptation) ;
  - ami proche ;
  - retrait ;
  - MP en temps réel ;
  - blocage effectif et expliqué ;
  - groupe (création, renommage, icône, retrait, ajout, départ) ;
  - conversation secrète chiffrée de bout en bout (copie serveur chiffrée).
- **Serveur** :
  - 16 onglets (plus « Supprimer le serveur ») sans violation axe en 1440×900 ;
  - rôles ;
  - webhook ;
  - AutoMod ;
  - journal d'audit ;
  - salon au nom très long ;
  - mode lent ;
  - modale et pages d'invitation (anonyme, invalide) ;
  - révocation d'invitation par l'interface ;
  - exclusion temporaire (bannière claire chez la personne visée, compositeur désactivé) et levée ;
  - expulsion et bannissement à confirmation dans le menu ;
  - débannissement par l'onglet ;
  - événement créé ;
  - emoji et son ajoutés par les onglets ;
  - recherche de membres ;
  - export d'archive ;
  - création depuis un modèle et suppression par l'interface ;
  - départ confirmé ;
  - purge de 2 messages confirmée ;
  - aperçu par rôle ;
  - automatisation par mot-clé ;
  - flux RSS ;
  - salon d'annonces suivi dans un autre serveur ;
  - salon vocal temporaire créé puis supprimé ;
  - forum avec post ;
  - dossier de serveurs (glisser-déposer, réglages) ;
  - modale du sujet ;
  - autocollant envoyé par l'onglet ;
  - double-clic sur « Créer » sans doublon.
- **Panneau Admin** :
  - refus pour un non-admin (bouton absent, 403) ;
  - garde 2FA ;
  - statistiques ;
  - réglages avec validation ;
  - code d'invitation d'inscription ;
  - recherche de comptes ;
  - liste des serveurs et des signalements ;
  - sauvegarde sous sudo ;
  - journal de sécurité ;
  - fermeture des sessions sous sudo ;
  - désactivation d'un compte (connexion ensuite refusée) ;
  - 390 px sans débordement.
- **Découvrir** : sections, catégories, recherche, état vide et « Effacer la recherche ».
- **Portail Développeur et robots** :
  - création ;
  - jeton affiché une fois ;
  - 5 onglets ;
  - page d'installation (« Robot Six a rejoint Atelier UX. ») ;
  - `/ping` ;
  - panneau `/ticket` affiché avec ses boutons ;
  - commande d'un robot hors ligne : « L'application n'est pas connectée pour le moment. ».
- **Echo** :
  - 14 commandes ;
  - minuteur et Pomodoro conservés après F5 ;
  - AFK, avertissement à l'auteur de la mention, carte de retour.
- **Vocal** :
  - jonction de deux comptes (aussi en 390 px) ;
  - micro coupé vu par l'autre ;
  - sourdine ;
  - popover Connexion (graphe, deux onglets, export JSON anonymisé sans jeton ni IP, Échap) ;
  - menu participant complet ;
  - vue du modérateur ;
  - chat vocal ;
  - chuchotement ;
  - caméra ;
  - mode cinéma (barres masquées après ~3 s) ;
  - plein écran ;
  - lecteur réduit dans le salon texte, sur l'Accueil (1440 et 390 px) et sur Découvrir ;
  - badge du Soundboard chez l'auditeur ;
  - tableau blanc partagé ;
  - Replay ;
  - Watch Together ;
  - scène (main levée, acceptation) ;
  - panneau Activités.
- **Modales** :
  - vérifiées en 1440×900 : Paramètres, Paramètres serveur, Invitation, Profil complet, Sondage, Palette, Raccourcis, Comptes ;
  - chacune a `role="dialog"`, `aria-modal`, un libellé, le focus à l'intérieur, Tab piégé, un anneau visible et la fermeture par Échap ;
  - en 390×844, Échap ferme aussi Invitation, Sondage, Visionneuse, Paramètres serveur, Paramètres et le panneau Admin.

## 5. Ce qui n'a pas pu être mené à terme

Après trois passes supplémentaires et une relecture stricte des notes, 24 lignes de la matrice restent **PARTIEL**. Chaque note indique la partie non conclue. Les principales :
- **Réglages** :
  - Voix & Vidéo : seul l'interrupteur de test « M'entendre », non persistant par nature, a été basculé ;
  - raccourcis personnalisés : bouton d'ajout non trouvé ;
  - overlay non modifié.
- **Menus** : clic droit sur une carte d'invitation, les notes et son propre avatar, aucun menu ouvert.
- **Expiration naturelle de session** : non provoquée. La révocation à distance et la désactivation sont vérifiées.
- **Liaison OAuth réelle** : aucune clé de fournisseur sur le banc.
- **Réaction avec un emoji personnalisé** : sélecteur non ouvert par le banc.
- **Conversation secrète relue après F5** : chaque contexte de navigateur est un nouvel appareil sans la clé.
  - Après la régénération de la clé de Bob, deux envois d'Alice (lots E et F) n'apparaissent ni chez Bob ni en base (une seule ligne chiffrée dans `dm_messages`), sans erreur HTTP relevée.
  - L'écran d'Alice après l'envoi n'a pas été capturé : piste à instruire (envoi retenu sans message ?).
- **Écran de règlement côté arrivant** : modale non observée après une nouvelle adhésion.
- **Effet d'une surcharge de permission sur Bob** : non constaté.
- **Parties non exercées d'écrans vérifiés** :
  - réorganisation et suppression de salons, catégories ;
  - hiérarchie, permissions et icône des rôles ;
  - déclenchement d'AutoMod ;
  - filtres du journal d'audit ;
  - densité ;
  - sortie du plein écran par Échap ;
  - sons d'interface ;
  - « Fermer les sessions », quota et mot de passe dans l'Admin ;
  - déconnexion d'un seul compte ;
  - adhésion par Découvrir.
- **Boutons, menus de sélection et modale d'un robot en ligne** :
  - panneau à boutons obtenu une seule fois ; le clic sur « Ouvrir un ticket » n'a ouvert aucune modale en 8 s (sans relevé réseau) ;
  - aux essais suivants, le panneau n'a plus été obtenu ;
  - la modale est couverte par le scénario J45 du dépôt.
- **Appel privé accepté** : bannière d'appel entrant vue ; conversation simple non retrouvée par le banc.
- **Carte d'aperçu de stream au survol** : non apparue.

**IMPOSSIBLE EN HEADLESS** (vrai `rcord.exe` ou vrai matériel) :
- onglets Bureau Windows et Serveur ;
- fenêtre d'overlay native ;
- raccourcis globaux ;
- capture d'écran réelle : dans Chrome sans interface, « Partager l'écran » est resté sans effet ;
- notifications système.
