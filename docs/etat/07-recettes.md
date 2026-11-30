# État du projet, section 7 : recettes pour modifier le code

Section 7 de `ETAT_PROJET.md`, déplacée mot pour mot le 17 novembre 2026 et tenue à jour ici selon la section 14 de la fiche. Les renvois « section N » désignent la section N de la fiche, dont les sections 3 à 7 sont dans `docs/etat/`.

## 7. Recettes pour modifier le code

Ajouter une route :

1. Types de requête et de réponse dans `rcord-proto/src/rest.rs` ou `social.rs`, réexportés dans `lib.rs` au besoin. Un identifiant se type `Snowflake` (ou un de ses alias) et rien d’autre : la forme JSON en découle. Un champ qui distingue « absent » de « mis à `null` » se déclare `Option<Option<T>>` avec `deserialize_with = "nullable"`.
2. Requêtes SQL dans un fichier de `crates/rcord-db/src/repos/`, déclaré dans `repos/mod.rs`. Une écriture sur plusieurs lignes ouvre sa transaction avec `begin_immediate(pool)` ; une liste d’identifiants se passe avec `id_list` et `json_each`. Réutiliser `users::map_user` et `messages::map_message`. Une suppression qui emporte des messages les supprime explicitement avant leur salon, pour que les déclencheurs FTS5 s’exécutent. Un `INSERT … SELECT … ON CONFLICT` a besoin d’un `WHERE` (au besoin `WHERE true`).
3. Handler dans `crates/rcord-server/src/api/`, déclaré dans `api/mod.rs` et monté dans `api::router` ou par une fonction `routes()` ajoutée à `app::api_routes`.
4. Contrôle d’accès : `require_member` (404), `require_permission` pour un droit de guilde (403), `owned_guild` pour une action réservée au propriétaire, `channel_access(state, channel_id, user_id)` puis `access.require(permission)` pour un droit de salon, `managed_channel` pour une action soumise à `MANAGE_CHANNELS`, `dms::recipient_channel` pour un message privé.
5. Limite de débit : `state.throttle(&clé, limite, fenêtre)?`, après la validation des entrées. Identifiant neuf : `state.next_id().await`.
6. Erreurs : `AppError::{BadRequest, Unauthorized, Forbidden, NotFound, PayloadTooLarge, TooManyRequests, Unavailable}`.
7. Test d’intégration dans `crates/rcord-server/tests/`, sur le modèle de `e2e_messaging.rs` : SQLite en mémoire, serveur sur un port éphémère, dossier de fichiers temporaire, identifiants lus avec `JsonId::snowflake`. Test de requête dans `repos/database_tests.rs` si la route ajoute du SQL.
8. Mettre à jour `docs/protocol/rest-api.md`.

Renvoyer des messages : toute route qui renvoie des messages de salon passe par `messages::hydrate` (réactions, mentions, pièces jointes avec URL signées) ; pour des messages privés, par `hydrate` de `api/dms.rs`. Une URL signée ne se fabrique qu’avec `uploads::present`, après un contrôle d’accès.

Ajouter un événement gateway : nom et charge utile dans `rcord-proto/src/gateway.rs` (ou `social.rs` pour les messages privés), puis `state.events.send(...)` avec :

- `GatewayEvent::guild` : les membres d’une guilde ;
- `GatewayEvent::channel` : les membres d’une guilde qui ont `VIEW_CHANNEL` dans le salon ; tout événement qui concerne le contenu d’un salon doit passer par là ;
- `GatewayEvent::user`, `GatewayEvent::users` : un ou plusieurs utilisateurs (messages privés, acquittements) ;
- `GatewayEvent::joined` : un utilisateur qui entre dans une guilde, admise aussitôt pour ses connexions ;
- `GatewayEvent::left` : un utilisateur qui sort d’une guilde, retirée aussitôt de ses connexions ;
- `GatewayEvent::closed` : tous les membres d’une guilde qui vient d’être supprimée, sans relecture de la base.

`GatewayEvent::payload(&valeur)` sérialise la charge. Un nouvel opcode se traite dans `gateway/connection.rs::on_frame`. Côté interface, l’événement se lit dans `store.ts::applyDispatch` ; côté client Rust, dans `rcord-client-core/src/state.rs::apply_dispatch`. Mettre à jour `docs/protocol/gateway.md`.

Modifier l’interface :

- Tout l’état vit dans le store `app` de `lib/store.ts` ; les composants lisent `$app` et appellent les fonctions exportées, qui passent par `run()` pour afficher les erreurs et gérer une session expirée.
- Les identifiants sont des chaînes de bout en bout : `api.ts` envoie et lit du JSON ordinaire (`JSON.stringify`, `JSON.parse`), sans conversion. `idSegment` les valide avant de les placer dans une URL. Une URL signée reçue du serveur est relative : `absoluteUrl` la préfixe par l’adresse du serveur.
- Une action applique son résultat au store dès la réponse REST, et l’événement gateway correspondant réapplique le même état : chaque fonction d’application doit donc être sans effet la seconde fois (`upsertChannel`, `dropChannel`, `forgetGuild`, `replaceGuild`, `forgetRole`).
- Le contenu des messages passe par `markdown.ts` puis `RichMessage.svelte`, sans `{@html}`. Les jetons de mention ne deviennent des pastilles que s’ils figurent dans les listes résolues du message ; le composeur convertit le texte lisible en jetons à l’envoi et l’inverse à l’édition.
- Les états de lecture vivent dans `readStates` (par salon et par message privé) ; en cas de doute l’interface relit `GET /read-states` plutôt que de deviner. Elle acquitte toujours jusqu’à un message précis.
- Depuis J9, l’interface se vérifie dans `apps/desktop/ui` même, sans copie hors dépôt ni dans `%TEMP%` : `npm install --no-save svelte-check puppeteer-core axe-core` une fois (paquets non enregistrés dans `package.json`, `node_modules` ignoré par Git ; un `npm install --no-save` ultérieur d’un autre paquet les retire), puis `npx tsc --noEmit`, `npx svelte-check --tsconfig ./tsconfig.json --fail-on-warnings` et `npx vite build`. Un scénario Chrome écrit hors dépôt charge `puppeteer-core` par `createRequire("C:/Dev/reverse-discord/apps/desktop/ui/package.json")`, ouvre une seule instance de Chrome (contextes isolés par `browser.createBrowserContext()`) et la ferme dans un `finally`.

Toucher à la modération et à l’administration (J5) :

- Une action de modération ou de gestion se termine par `Audit::new(guild_id, acteur, AuditActionType::…).target(…).changes(json!(…)).reason(…).record(&state).await` (`api/audit.rs`) : l’entrée est écrite puis envoyée aux seuls détenteurs de `VIEW_AUDIT_LOG`. Un type nouveau : variante d’`AuditActionType` dans `rcord-proto/src/moderation.rs` (avec `ALL`, `as_str`), libellé dans l’interface, ligne du tableau « Journal d’audit » de `rest-api.md`. Ne jamais mettre dans `changes` du contenu que les lecteurs du journal ne pourraient pas voir (le texte d’un message, par exemple).
- Un membre retiré d’une guilde (départ, expulsion, bannissement, suppression de compte) passe par `guilds::announce_departure` : `GUILD_DELETE` ciblé d’abord (sinon son `Audience` garde la guilde en cache), voix, puis `GUILD_MEMBER_REMOVE`.
- Une action réservée aux modérateurs vérifie la permission de guilde (`moderated_guild`), refuse de se viser soi-même (400) puis passe par `require_outranking`, qui reprend la hiérarchie de la modération vocale (`Standing::outranks`).
- Une route qui laisse un membre écrire, réagir, envoyer un fichier dans une guilde ou rejoindre la voix appelle `moderation::require_not_timed_out` après le contrôle d’accès.
- Un événement de modération destiné aux détenteurs d’une permission se calcule à l’envoi par `guilds::members_with(pool, guild_id, Permissions::…)` puis `GatewayEvent::users`.
- Toute révocation de sessions hors de `POST /auth/logout` est suivie de `account::announce_revocation(&state, user_id)`, qui fait fermer aussitôt les connexions gateway devenues invalides.
- Les réglages de l’instance se lisent par `instance::settings` (valeurs par défaut quand une clé manque) et s’écrivent entiers par `instance::save_settings` ; une valeur `None` efface la clé.
- La sauvegarde et la purge vivent dans `maintenance.rs`, appelées par les routes `/admin/…`, par la tâche périodique et par `rcord-cli admin` ; les fichiers rangés hors de la base (avatars dans `<RCORD_DATA_DIR>/avatars`) doivent être ajoutés à l’archive et à la purge des fichiers non référencés.

Toucher à la sécurité (J6) :

- Un jeton de session ne se manipule qu’en clair côté serveur et ne se donne qu’à `repos::sessions`, qui le hache lui-même : ne jamais écrire, journaliser ni comparer un jeton ailleurs. Une révocation hors de `POST /auth/logout` se termine par `account::announce_revocation`.
- Une route qui exige un second facteur passe par `security::require_second_factor` (connexion) ou `accept_second_factor` (désactivation) ; un code TOTP n’est accepté qu’à travers `repos::security::claim_step`, qui refuse le rejeu.
- Une route sensible au volume par adresse s’ajoute à `rate_limit::tier_of` ; l’adresse du client se lit dans l’extension `ClientIp` (posée par `limit_requests`) ou par `SessionContext`, jamais dans `X-Forwarded-For` directement.
- Une route qui sert un contenu à risque pose sa propre `Content-Security-Policy` : `security_headers::apply` ne remplace pas un en-tête déjà posé.
- Un secret TOTP ne s’écrit et ne se lit en base qu’à travers `state.totp_vault` (`seal`, `open`) ; un code saisi passe par `totp::normalize_totp_code` ou `normalize_backup_code`, et côté interface par `compactCode`.
- Un champ de journal ne contient ni corps de requête, ni jeton, ni mot de passe, ni contenu de message, ni adresse IP ; un chemin journalisé passe par `request_log::redacted_path`.
- Une donnée personnelle nouvelle s’ajoute à `repos::export::collect` et à `DataExport`, et s’efface dans `instance::delete_account`.

Toucher aux préférences et à l’interface de J7 :

- Un réglage nouveau : champ dans `UiPreferences` et `UiPreferencesPatch` (`apply_to`, `is_empty`) de `rcord-proto/src/preferences.rs`, valeur par défaut qui garde le comportement existant, colonne par une nouvelle migration (jamais en modifiant `0013`), lecture et écriture dans `repos/preferences.rs`, borne dans `api/preferences.rs::validated_ui`, ligne de `rest-api.md` (« Préférences »). Une donnée de préférences reste personnelle : export et suppression du compte la suivent déjà par `preferences::settings` et `erase`.
- Toute modification passe par `PATCH /users/@me/settings` puis `USER_SETTINGS_UPDATE` ; côté interface, `lib/preferences.ts` fusionne et sérialise les `PATCH`, et l’état reçu du serveur l’emporte sur le cache local après `READY`.
- Couleurs : uniquement des jetons de `src/theme.css` (`var(--…)`), définis dans les deux thèmes, contraste ≥ 4,5:1 mesuré ; tailles de police en `rem` ; sous 768 px, cibles d’au moins 44 × 44 px. Jamais d’attribut `style="…"` écrit dans le balisage ni de `<style>` injecté (CSP `style-src 'self'`) : classes, attributs `data-` ou directives `style:` (CSSOM).
- Toute fenêtre superposée : `role="dialog"`, `aria-modal`, `aria-labelledby`, action `use:focusTrap` de `lib/a11y.ts`, fermeture par `Échap`, `data-testid`. `Échap` est d’abord relevé en phase de capture par `Shortcuts.svelte` (une fenêtre ouverte le consomme), et ne marque le salon comme lu que si rien n’était ouvert.
- Son et notification système : décider par la règle de `lib/preferences.ts` (statut, sourdine, niveau du salon, du serveur, global), jamais directement dans un composant.
- Envoi d’un message : par la file de `lib/outbox.ts`, qui met en attente faute de gateway ou de réponse HTTP et vérifie l’historique avant de renvoyer un envoi incertain ; une erreur du serveur s’affiche et le texte reste dans le composeur.
- Micro : depuis J11, la piste d’origine du micro garde `track.enabled` = « émettre » (micro coupé et `lib/pushToTalk.ts`, posé par `setMicrophoneEnabled`) pour l’indicateur de parole, et la piste réellement envoyée est celle de `OutgoingAudio` (`lib/outgoing.ts`), dont `apply()` calcule seul l’état (`transmits` : micro, porte de détection de la voix, son en cours). Toute émission (SFU, pair-à-pair, sonde, relais) prend `voice.outgoing.track` ou `voice.outgoing.stream` ; un changement de piste passe par `onTrack` → `swapOutgoing`.
- Images de profil et de serveur (J12) : une image nouvelle passe par `api/profile_media.rs::receive` avec une variante de `ProfileImage` (taille maximale, cadre `Fit`, JPEG pour une image opaque) ; le chemin renvoyé (`/api/v1/avatars/<nom>`) s’enregistre dans une colonne que `instance::avatar_paths` doit lister, sinon la purge efface le fichier une heure plus tard ; l’ancienne image se supprime par `profile_media::discard`, qui emporte aussi l’animation (`a_…` et `…_gif`). Côté interface, une image locale s’affiche par `avatarSource` (jamais `safeHttpUrl` seul, qui refuse les chemins relatifs) et s’anime par `api.animatedAvatarUrl` ; un formulaire de profil ne renvoie jamais un chemin local par `PATCH`, qui n’accepte que des URL `http(s)`.
- Emojis (J12) : un contenu de message nouveau passe par `emojis::canonical_content` avant `validated_content` ; une route qui accepte un emoji de réaction passe par `stored_reaction` (forme) puis `usable_reaction` (appartenance à la guilde de l’emoji). Côté interface, `markdown.ts::tokenizeEmojis` convertit `:nom:` en jeton en sautant le code et les jetons déjà présents ; le catalogue standard (`emojiCatalog.ts`) et le sélecteur se chargent à la demande pour garder le JavaScript de démarrage sous 500 kB (496,64 kB en J12, avec l’enregistreur vocal `VoiceRecorder.svelte` et l’onglet `GuildEmojis.svelte` eux aussi chargés à la demande).
- Thèmes (J12) : un thème nouveau s’ajoute à `Theme` (Rust, contrainte SQL par une migration qui reconstruit `user_ui_preferences`), à `THEMES` et `THEME_LABELS` (`appearance.ts`), en bloc `:root[data-theme=…]` de `theme.css` (seuls les jetons qui diffèrent du thème sombre) et en pastille de « Mon compte » ; vérifier 4,5:1 sur les paires texte et fond. L’accent personnalisé ne se pose qu’en propriétés CSS sur la racine (`style.setProperty`, admis par la CSP), jamais en attribut `style`.
- Sondages (J13) : un nouveau chemin qui renvoie des messages passe par `hydrate` (salon) ou `dms::hydrate` (privé), qui appellent `polls::attach` et `polls::attach_dm` en une requête par page (deux de plus seulement si la page contient un sondage) ; une suppression douce nouvelle appelle `polls::discard` et `bookmarks::discard` dans sa transaction (les clés étrangères en cascade ne jouent qu’à la suppression réelle). Côté interface, `readMessage` et `readDmMessage` lisent `poll`, `POLL_VOTE_UPDATE` passe par `updatePoll`, et un sondage s’envoie hors de la file hors ligne (`postPoll`).
- Signets (J13, « Messages enregistrés » jusqu’à J28) : une liste de signets se filtre à la lecture (`bookmarks::list` garde les messages non supprimés de guildes et conversations dont l’utilisateur est membre, puis `api/bookmarks.rs` retire les salons sans `VIEW_CHANNEL`, une requête par guilde) ; l’état des boutons vient de `bookmarkKeys` (`READY`, `BOOKMARK_*`, suppressions de messages). Un composant qui réagit aux signets dépend d’une chaîne dérivée (`signature`), jamais de `$app` entier, pour ne pas relancer d’appel à chaque événement.
- Recherche privée (J13) : `search::dm_messages` reçoit les conversations de l’appelant (`dms::conversation_ids`, sans limite) et garde toujours la jointure `dm_recipients` ; au-delà de `DM_SCOPE_TERMS` (64) conversations, la liste n’est plus poussée dans `MATCH`. Les mots tapés passent par `match_expression` puis sont confinés à `{content}`.
- Glisser-déposer (J13) : la logique est dans `lib/channelLayout.ts` (pure, testée par `node --test`) ; `planMove` renvoie les seules lignes changées, les deux groupes renumérotés et `parent_id` du salon déplacé, envoyés en un `PATCH` par `arrangeChannels`. La ligne `.row` porte `draggable`, le `<li>` les gestionnaires (rôle implicite exigé par Svelte) ; la poignée gère le clavier (clic pour saisir et déposer, flèches, Échap qui ne remonte pas jusqu’à `Shortcuts`). Le paquet de démarrage est à 479,47 kB depuis que six fenêtres sont chargées à la demande : un composant ouvert seulement sur action doit l’être aussi.
- Soundboard : jouer un son passe par `store.playSound` (contrôle `canPlaySounds`, `POST /voice/soundboard` pour le badge, puis `playOutgoingSound`), le mélangeur n’existant qu’à partir du premier son ; un son nouveau côté serveur se mesure dans `storage/media.rs::sound_clip` (format, durée), se range par `sound_dir` (sauvegarde, purge et suppression avec la guilde déjà branchées).

Toucher à la voix :

- Toute sortie d’un salon vocal passe par `voice_state::leave`, `close_channel` ou `close_guild`, qui ferment aussi la session SFU (`drop_sfu_session`). Ne jamais retirer un état de `state.voice` directement.
- Tout changement d’état vocal d’un membre connecté (mute, sourdine, modération) se termine par `voice_state::sync_sfu`, qui ne fait rien en mode `p2p`.
- Une route qui change des permissions appelle `voice_state::reconcile(&state, guild_id).await` après avoir diffusé son événement : c’est elle qui retire du salon vocal un membre qui a perdu `VIEW_CHANNEL` ou `CONNECT`.
- Une commande nouvelle du SFU : variante de `SfuCommand` et `SfuReply` dans `rcord-proto/src/voice.rs`, traitement dans `Engine::execute`, test dans `engine.rs` avec le `Harness` de `client.rs`, documentation dans `voice.md` (section « Canal de contrôle »).
- Dans le moteur, chaque mutation d’un `Rtc` est suivie de `settle` (vidage complet de `poll_output`, puis des échéances déjà dues) ; les trames reçues sont mises en file (`pending`) puis relayées par `flush`, jamais pendant le vidage de leur propre émetteur.
- Côté interface, `webrtc.ts` ne fait qu’une négociation SFU à la fois (`scheduleSync`) ; un participant qui arrive prend un transceiver libre avant qu’on en ajoute un.
- L’essai Chrome du SFU exige un candidat joignable par Chrome : `RCORD_VOICE_PUBLIC_ADDR` sur l’IP du réseau local, jamais `127.0.0.1`.
- Vidéo : un drapeau d’état qui change ce qu’un participant peut publier passe par `voice_state::apply_flags` (diffusion et `STATE` vers le SFU). Toute activation de `self_stream` ou `self_video` passe par `voice_state::may_stream`. Côté SFU, une mutation des abonnements ou des drapeaux se termine par `recompute` ; une écriture vidéo vers un spectateur ne se fait que sur la couche choisie par `choose_layer`, et une nouvelle couche n’est prise que sur une image clé. Côté interface, `publishVideo`, `watchVideo` et `unwatchVideo` de `webrtc.ts` ne renégocient que si un transceiver a été ajouté ou, depuis J11, si le profil d’émission change (le SFU en tire ses seuils) ; un transceiver vidéo n’est jamais retiré. Un écran regardé par le SFU prend aussi une « oreille » (`hearScreen`) pour son son. Un lien adopté par la sonde est resynchronisé (`resyncLink` : participants, publications, son de l’écran).
- Le scénario Chrome vidéo tourne sur les exécutables `release`, par précaution : le chiffrement SRTP de `str0m` est bien plus lent en `debug`, mais le scénario n’a jamais été essayé avec les exécutables `debug`.
- Appels privés (J10) : un état vocal porte `guild_id: Option<GuildId>`, `None` désignant un appel privé dont `channel_id` vaut le `dm_id`. Tout événement vocal part par `voice_state::publish` (guilde ou destinataires gardés par le registre), tout changement de salle par `voice_state::moved` (départ annoncé avant l’arrivée), toute fin d’appel par `gateway/calls.rs` (`settle`, `finish`) ; une route qui touche un appel privé appelle `voice::require_call_access` (destinataire, blocage). Côté interface, la cible vocale `{ guildId: null, channelId: dmId }` passe par les mêmes `enterVoice` et `webrtc.ts` que les salons.

Interface de J16 :

- Une préférence propre au poste (périphérique, volume, profil d’entrée, sons d’interface) va dans `lib/audioPrefs.ts` (type `AudioPrefs`, valeur par défaut, `normalizeAudioPrefs`) et se change par `setAudioPrefs` du store, qui l’écrit dans `localStorage` et l’applique à l’appel en cours ; une préférence qui suit le compte reste dans `UiPreferences` (serveur). Le mode d’entrée effectif (traitement, porte, appuyer-pour-parler) se lit toujours par `voiceInput(state)`, jamais dans `settings.ui.ptt_enabled` seul.
- Une nouvelle section de paramètres : une entrée dans `ENTRIES` de `AccountSettings.svelte` (libellé, icône, options de recherche avec leur ancre `settings-anchor-…`), un bloc dans la colonne de droite, chargé par `import()` si le composant est nouveau ; la vue plein écran est `SettingsShell.svelte`.
- Un son d’interface : depuis J22, tout passe par `lib/soundfx.ts` (`uiSounds.ts` et `playUi` n’existent plus) ; voir « Effets sonores et amis proches de J22 » et « J43 » ; dans un scénario Chrome, les sons se constatent en enveloppant `AudioContext.prototype.createOscillator` avant le chargement de la page.
- Scénario Chrome : `overridePermissions` de Puppeteer rejette toute permission non listée ; pour le presse-papiers, lister `clipboard-read`, `clipboard-write` et `clipboard-sanitized-write`. Une jauge qui ne s’allume que le temps d’un bip du micro factice s’observe par `MutationObserver`, pas par un sondage toutes les 100 ms.

Invitations de J17 :

- Tout ce qui lit ou écrit un lien d’invitation passe par `lib/invites.ts` (`inviteLink`, `inviteCodeOf` pour un lien vers le serveur courant ou `rcord://`, `inviteCodeFrom` pour une saisie libre, `inviteCodesIn` pour un message) : pur, sans import de valeur, testé par `tests/invites.test.ts`. Les trois composants et `inviteActions.ts` restent chargés à la demande : le paquet de démarrage est à 493,62 kB, à 6,4 kB du seuil.
- Une route publique sans authentification : handler sans `AuthUser`, réponse 404 unique pour tous les refus, seau par adresse dans `middleware/rate_limit.rs` (`tier_of`), segment secret ajouté à `SECRET_AFTER` de `request_log.rs`, test e2e du seau avec une seconde adresse par `X-Forwarded-For`, `X-Forwarded-Proto: https` et le secret du proxy.
- Une page servie hors `/api/v1` ne doit jamais répondre en JSON : `invite_page` est montée après la couche `limit_requests` et compte elle-même son jeton (`invite_page_admitted`) ; seau vide, elle sert la page sans requête en base.
- Scénario Chrome : les trois contextes partagent l’adresse `127.0.0.1`, donc le seau général (120 puis 20 par seconde) ; quatre rechargements de page rapprochés le vident (une trentaine de requêtes d’API par chargement) et l’interface affiche « Trop de requêtes » : espacer les rechargements de 3 secondes. Attendre qu’un panneau soit refermé avant de le rouvrir (`openGuild` change l’en-tête avant la fin de l’acceptation).
- Le crochet NSIS se vérifie sans construire l’application : un script `.nsi` jetable dans `target\` qui inclut `installer-hooks.nsh` et insère les deux macros, compilé par `%LOCALAPPDATA%\tauri\NSIS\makensis.exe`, puis supprimé ; ne pas lancer l’exécutable produit (il écrirait dans `HKCU`).

Aperçus de liens de J18 :

- Toute requête du serveur vers l’extérieur passe par `storage/unfurl.rs` (`Unfurler`) : ne jamais créer un autre client HTTP. La garde tient en trois endroits qui vont ensemble : `Network::route` (schéma, port, identifiants, adresse IP littérale), le résolveur `Guard` branché sur `reqwest` (la connexion ne se fait que vers les adresses qu’il rend) et la boucle de redirections de `fetch` (chaque `Location` repasse par `route`). Une nouvelle plage refusée s’ajoute à `is_public_v4` ou `is_public_v6` avec son adresse dans le test `loopback_private_link_local_and_shared_addresses_are_refused`.
- Un faux site dans un test : `Network::pinned([("hôte", adresse)])` envoie cet hôte, en HTTP clair, vers un serveur `axum` local ; c’est le seul chemin qui admette `http://`, et il n’existe aucune variable d’environnement pour l’activer. Dans un test d’intégration, `state.embeds = Arc::new(EmbedService::new(Network::pinned(…)))` avant `router(state)`.
- Un nouveau fournisseur à lecteur intégré : reconnaissance de l’adresse et clé de cache canonique (`youtube_video_id`, `links_in`), valeur de `EmbedProvider` (contrainte `CHECK` de `link_previews.provider`, donc une migration), origine du lecteur dans `frame-src` aux trois endroits (`UI_CONTENT_POLICY`, `Caddyfile`, `tauri.conf.json`, tenus par deux tests) et `playerUrl` de `lib/embedView.ts`. Ne jamais mettre une adresse fournie par la page dans un `src` : l’interface reconstruit l’adresse du lecteur à partir d’un identifiant validé.
- Les aperçus ne sont pas stockés par message : `api/embeds.rs::attach` les recalcule à chaque lecture à partir du contenu et de `link_previews` (une requête par lot de messages, seulement s’il y a des liens). Une lecture ne déclenche jamais de résolution ; seules la création et l’édition appellent `schedule`.
- Interface : une image ne vient que du serveur rcord (`readEmbeds` n’accepte qu’un chemin `/api/v1/embeds/thumb/…?sig=…`) ; `EmbedList`, `EmbedCard` et `ImageLightbox` sont chargés à la demande, et seuls `lib/lightbox.ts`, `lib/embedPrefs.ts` et quelques lignes du store sont dans le paquet de démarrage (496,47 kB : il reste 3,5 kB sous le seuil).
- Scénario Chrome : le vrai serveur n’a pas de site factice ; on sème `link_previews` et `embed_thumbs` par `node:sqlite` pendant qu’il tourne (cache frais, donc aucune sortie), on intercepte les requêtes de la page (`setRequestInterception`, `setBypassServiceWorker(true)`) pour compter le trafic tiers et répondre soi-même à `youtube-nocookie.com`, et on attend `img.complete` avant de mesurer une miniature (`loading="lazy"`). Une violation de CSP se constate par l’événement `securitypolicyviolation`, posé par `evaluateOnNewDocument` (il repart à zéro à chaque rechargement).
- Une nouvelle migration fait bouger des attentes de tests de `rcord-db` qu’il faut mettre à jour avant la passe finale : `latest_migration()`, `MAX(version)` de `_sqlx_migrations` et le nom `pre-migration-<ancienne>-to-<nouvelle>-` dans les tests de rejeu (`cosmetics`, `j13`, `moderation`, `preferences`, `release`, `security`, `soundboard`) ; les chercher par `grep` sur l’ancien numéro. Une colonne ajoutée à `MESSAGE_COLUMNS` casse tout test qui lit par les requêtes du dépôt un schéma arrêté plus tôt (`migration_0009_…` de `database_tests.rs` lit désormais par du SQL direct).

Salons avancés, menus et liens de J19 :

- Permissions d’un salon : toujours passer par `roles::channel_permissions`, `channel_viewers` ou `visible_channel_ids`, qui lisent les réglages du salon **et** de sa catégorie (`scoped_overwrites`, `layered_overwrites`). `roles::overwrites` ne rend que les réglages propres d’un salon : il sert à l’éditeur, jamais à décider d’un accès.
- Tout ce qui change les permissions d’un salon en bloc émet `CHANNEL_PERMISSIONS_SYNC` (`api/channels.rs::announce_permissions_sync`) puis appelle `voice_state::reconcile` : l’événement est dans `PERMISSION_EVENTS` de `gateway/dispatcher.rs`, ce qui vide le cache de visibilité des connexions et périme les liens signés de la guilde. Ne pas y ajouter `CHANNEL_UPDATE` : chaque renommage périmerait les liens.
- Un champ de salon réservé à ceux qui le voient suit le sujet : le vider dans `api/channels.rs::without_topic`, que `visible_to` applique à la liste, à `READY` et à `GUILD_CREATE`, et que `announce_update` applique au `CHANNEL_UPDATE` de guilde avant d’envoyer le salon complet aux seuls membres qui ont `VIEW_CHANNEL`.
- Un nouveau champ de `Channel` : colonne et contrainte `CHECK` dans une migration, `CHANNEL_COLUMNS` et `map_channel` de `repos/channels.rs`, `Channel::new`, `UpdateChannelRequest` et sa validation dans `merged_channel`, `readChannel` et le type `Channel` de l’interface. Un test qui prépare un schéma antérieur à `0021` insère ses salons en SQL direct (`legacy_channel` de `database_tests.rs`), pas par `channels::insert`.
- Mode lent : la marque se réserve par `channels::claim_slowmode` juste avant `messages::create` et se rend par `restore_slowmode` si la création échoue ; ne jamais lire puis écrire en deux temps.
- Limite vocale : la capacité passe à `VoiceRegistry::join`, qui contrôle et inscrit sous le même verrou ; `None` signifie « sans limite » (dispensé ou salon illimité).
- Ajouter une entrée à un menu contextuel : dans `lib/menus.ts`, une `MenuAction`, `MenuCheck`, `MenuSlider` ou un sous-menu, avec un `id` unique dans son menu (il sert de clé et de `data-testid="menu-<id>"`). Les entrées sont recalculées à chaque changement de l’état : lire l’état par `get(app)` dans le constructeur, ne rien mémoriser. Une action qui ouvre une fenêtre de `App.svelte` passe par `uiIntent`. Brancher un nouvel élément : `oncontextmenu={(event) => openContextMenu(event, cible)}` sur un `li`, un `article`, un `button` ou un élément à rôle, jamais sur un `div` sans rôle (avertissement d’accessibilité de `svelte-check`).
- Rien de tout cela ne doit grossir le paquet de démarrage : `lib/contextMenu.ts`, `lib/messageLinks.ts`, `lib/channelAccess.ts` et `lib/slowmode.ts` y sont seuls ; les appels d’API nouveaux passent par `api.request` depuis les modules chargés à la demande. L’écran de connexion et la fenêtre des notifications sont eux aussi chargés à la demande depuis J19.
- Scénario Chrome : `element.click({ button: "right" })` déclenche `contextmenu` ; le menu arrive après un `import()`, attendre `[data-testid="context-menu"]`. Viser l’heure d’un message (`#message-<id> time`) plutôt que son centre, où un lien garderait le menu du navigateur. Le presse-papiers se constate en enveloppant `navigator.clipboard.writeText` par `evaluateOnNewDocument`. Un curseur se règle en posant `value` puis en émettant `input`. Remplir un salon de plus de 50 messages par l’API demande trois comptes (20 envois par 10 secondes chacun) et une reprise sur 429.
Mesurer (J8) :

- Tout lancement de `rcord-server`, `rcord-voice`, `rcord-cli` ou `rcord-loadtest`, même `--help`, se fait avec `DATABASE_URL`, `RCORD_DATA_DIR` et `RCORD_ATTACHMENT_DIR` pointés vers un dossier jetable ; `rcord-loadtest seed` n’a pas de valeur par défaut pour la base (`--database-url` ou `DATABASE_URL` obligatoire).
- Ordre d’une campagne : serveur et SFU démarrés, `setup`, serveur arrêté, `seed`, serveur relancé, puis `rest`, la diffusion et `voice` ; commandes exactes dans `docs/benchmarks.md`, section 2. Mesurer sur une machine au repos (ni compilation ni scénario Chrome en parallèle) et en release ; refaire la campagne après toute modification du code Rust mesuré.
- Le générateur respecte les limites de débit du serveur (rotation des comptes, pauses) ; une réponse 429 est comptée à part et n’entre pas dans les centiles. Ne pas simuler d’adresses par `X-Forwarded-For` et ne pas toucher aux limites du serveur pour mesurer.
- Une nouvelle mesure : une fonction qui renvoie une `Measure` dans `rest.rs` (ou un champ du `summary` JSON final d’un mode), un test unitaire de ses parties pures, une ligne dans `docs/benchmarks.md` avec sa commande.
- `cargo test --workspace --all-targets` (CI) exécute aussi les bancs Criterion en mode test : un banc garde une préparation courte sans `--bench` (voir `corpus_size` de `history_search.rs`).

Groupes, recherche, fils et événements de J20 :

- Un écran nouveau qui dépend du gateway se charge à la demande : son état d’ouverture vit dans un magasin de `lib/panels.ts` (au démarrage), son module s’abonne aux événements par `onDispatch`, et `store.ts` ne traite lui-même que ce qui touche l’état déjà affiché (`DM_UPDATE`, `DM_DELETE`, le champ `thread` d’un message). Les appels d’API nouveaux passent par `request` et `idSegment` dans le module chargé à la demande, pas par `api.ts`.
- Un message de fil garde le `channel_id` de son salon : toute requête qui lit les messages d’un salon (historique, dernier message, compteurs, épingles) doit écarter `thread_id IS NOT NULL` ; `messages::thread_history` lit un fil par l’index partiel `(thread_id, id)`. `MESSAGE_CREATE` avec `thread_id` ne doit pas entrer dans l’historique ni les non-lus d’un salon côté client.
- Un filtre de recherche s’ajoute dans `SearchFilters` (`rcord-proto`), `Narrowing` (`repos/search.rs` : clause et valeur liée dans le même ordre) et `searchTokens.ts` (jeton, suggestions, `filtersOf`), avec son cas dans `j20_tests.rs` et `tests/j20.test.ts`.
- Le statut d’un événement de serveur se calcule (`GuildEventStatus::at`, `eventStatus` côté interface) : ne jamais se fier au statut stocké seul.
- Un test qui rejoue une ancienne migration et lit ensuite par les requêtes du dépôt doit ajouter les colonnes apparues depuis (`LATER_COLUMNS` dans `database_tests.rs`) ; chaque nouvelle migration décale les attentes de version et les noms `pre-migration-…-to-00NN-` des tests de migration.

Capture native de J21 :

- Tout le code de capture vit sous `cfg(all(windows, feature = "desktop-gui"))` dans `desktop/capture` ; une fonctionnalité de `windows` nouvelle se cherche dans les sources de la crate (`~/.cargo/registry/src/*/windows-0.62.2`), jamais au jugé ; toute dépendance ajoutée doit déjà figurer dans `Cargo.lock`.
- Les commandes Tauri de capture sont `async` et passent par `spawn_blocking` : aucun appel GDI, WASAPI ni `join` sur le fil principal.
- Chaque attente bloquante (accept, lecture du guetteur, WASAPI, sommeil de la boucle vidéo) a un délai ou passe par `Link::sleep`, qui se réveille à l’arrêt : `Session::stop` doit rendre la main en moins de 3 s, les tests le vérifient.
- Un `PROPVARIANT` qui pointe vers une mémoire qui n’est pas à lui s’enveloppe dans `ManuallyDrop` (sa destruction appelle `PropVariantClear`).
- Tests de capture : `cargo test -p rcord-desktop --features desktop-gui -- --test-threads=1` (écran principal et son réels).
- Scénario du mode simulé : `__TAURI_INTERNALS__` factice (`invoke`, `transformCallback`, `unregisterCallback`) et `__TAURI_EVENT_PLUGIN_INTERNALS__` injectés par `evaluateOnNewDocument`, faux serveur WebSocket dans Node, `setBypassCSP` sur cette seule page. Vrai `rcord.exe` : `WEBVIEW2_USER_DATA_FOLDER` vers un dossier du `target\` (vérifier le profil vierge avant toute écriture), `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9333 …"`, `taskkill /T /F /PID` dans le `finally`.

Statuts et activités de J26 :

- Toute émission de présence passe par `gateway/presence.rs` : `view` (vue d’un propriétaire, d’un ami ou d’un membre), `snapshot` et `friend_snapshot` pour `READY` et `GUILD_CREATE`, `broadcast` après un changement (trames de guilde, puis d’amis, puis du propriétaire), `broadcast_arrival` à une première connexion. Ne jamais construire un `PresenceUpdateEvent` à la main.
- REST et gateway partagent `api/status.rs::apply` (validation par `rcord_proto::presence`, persistance, registre, annonces) ; un nouveau champ de présence s’ajoute à `StatusUpdateRequest` et à `PresenceView`.
- Côté interface, `store.ts` ne garde que `rich` et l’envoi regroupé (`shareActivities`) ; la logique de la Session de jeu vit dans `gameSessionPlan.ts` (pure, testée) et `gameActivity.ts` (chargé par `desktopIntegration.ts`).
- Scénario : bureau simulé dont `invoke` répond à `set_activity_watcher_config`, `activity_report`, `overlay_settings`, `set_overlay_enabled`, `list_running_apps` ; les événements `rcord:activity` et `rcord:game-session` s’émettent en appelant les rappels enregistrés par `plugin:event|listen` avec `{ event, id, payload }`.

Design system, paramètres et studio CSS de J25 :

- Une couleur, un rayon ou une ombre nouveaux se déclarent comme jeton `--rcord-*` dans le bloc `:where(…)` de chaque thème ; l’ancien nom ne s’ajoute qu’en alias dans le bloc `:root` unique. Un composant nouveau lit les jetons `--rcord-*`.
- Une liste se fait avec `RcordSelect` (jamais `<select>`), un réglage booléen avec `RcordSwitch`, un curseur de réglage avec `RcordSlider` ; un `title` sur un élément nommé devient seul une info-bulle rcord.
- Une section de paramètres nouvelle s’ajoute dans `settingsTree.ts` (groupe, icône, libellés FR et EN, options pour la recherche) et dans `AccountSettings.svelte` par un `import()` à la demande ; tout ce qui ne sert qu’à elle reste dans son module, sinon Rollup le garde au démarrage (488,94 kB, limite 500).
- Une préférence locale d’affichage passe par `displayPrefs.ts` (normalisation pure, attribut sur la racine, CSS global dans `theme.css`) ; `customTheme.ts`, `displayPrefs.ts`, `streamerMode.ts`, `keybinds.ts`, `selectModel.ts`, `settingsTree.ts` et `activityPrefs.ts` n’importent aucune valeur d’un autre module : ils restent chargeables par `node --test`.
- Le CSS d’un utilisateur n’entre dans la page que par `applyCompiledCss` (`adoptedStyleSheets`, seconde barrière `verifySheet`) après `sanitizeUserCss` ; ne jamais créer de `<style>` ni d’attribut `style` (la CSP `style-src 'self'` les refuse, et le contrôle serait contourné). Toute nouvelle règle @ admise passe par `ALLOWED_AT_RULES` et un test de contournement.
- Un élément à masquer en mode streamer porte `data-rcord-sensitive="invite"` ou `"personal"`.
- Scénario : bureau simulé avec `rcord.baseUrl` posé dans `localStorage` (sinon l’application demande l’adresse du serveur) ; bouton de secours cliqué par `page.mouse.click` aux coordonnées de l’hôte `rcord-safe-guard` (Shadow DOM fermé) ; requêtes du thème piégé comptées par `setRequestInterception`.

Chuchotement et overlay de J24 :

- Tout chemin qui retire ou déplace un état vocal passe par `Table::lapse` (registre) : la liste de chuchotement s’efface et `settle_whispers` l’annonce au prochain `announce_state`, `announce_departure` ou `depart`.
- Toute commande `STATE` ou `OFFER` vers le SFU se construit avec la liste courante (`sfu_state`, `whisper_of`) : une commande sans elle rendrait la voix à tout le salon. Un resserrement que le SFU ne confirme pas est défait (`restore_whisper`) et refusé en 503 : ne jamais annoncer un chuchotement que le SFU n’applique pas.
- Le client remet son état de chuchotement à zéro à chaque jonction (`enterVoice`) et à `READY`, comme le serveur à chaque `join` ; il adopte la liste demandée quand le `PATCH` réussit.
- Une liste vide veut dire « parole vers tous » : ne jamais vider la liste d’un émetteur parce que ses cibles sont parties.
- `RelayHub::route` prend un `Sender` (utilisateur, connexion, drapeaux, cibles) relu à chaque trame par `with_whisper`.
- La page `overlay.html` n’importe aucun module de l’application : un module partagé avec le démarrage sortirait de `index-*.js` dans un morceau commun.
- Fenêtre d’overlay : styles et affichage en Win32 direct (`restyle`), jamais par un setter de tao après la création (tao récrit `GWL_EXSTYLE` et masque la fenêtre qu’il croit invisible à chaque changement de ses drapeaux) ; la vue WebView2 garde 800 × 600, la page impose donc sa largeur (232 px) ; seuls les pixels opaques ressortent, d’où des pastilles opaques.
- Vrai `rcord.exe` : `FindWindowW` depuis PowerShell exige `[NullString]::Value` pour la classe (`$null` devient une chaîne vide) ; sauvegarder et restaurer `%APPDATA%\app.rcord.desktop\voice-overlay.json` autour d’un essai.
- Scénario : `rcord-voice status` (même environnement, `RUST_LOG=off`) donne `frames_out` par participant ; Bob et Carol micro coupé, fenêtre de 3,5 s avant, pendant et après le chuchotement ; son reconnu par `AudioParam.prototype.setValueAtTime` (1 244,51 Hz en « Cristal ») ; un contexte en bureau simulé relit les appels `update_overlay_state`.

Messages silencieux, éphémères, rappels et boîte de réception de J23 :

- Toute nouvelle façon de supprimer un message doit appeler `reminders::discard` à côté de `bookmarks::discard` (la base ne relie pas `message_id` par une clé étrangère).
- Une boucle de fond du serveur vit dans `timers.rs` et expose une fonction qui prend `now` ou un `run_every` à délai réglable : les tests d’intégration ne lancent que `router`, ils démarrent la boucle eux-mêmes avec un délai court et avancent l’échéance en base.
- Le silence se décide dans `notificationDecision` (`context.silent`), avant l’exception des amis proches ; ne jamais le tester ailleurs. Le préfixe `@silent` est retiré par le client avant `tokenizeMentions` (la file hors ligne compare le contenu envoyé) et par le serveur avant les mentions.
- Le paquet de démarrage est à 496 kB : ce qui ne sert qu’à une vue chargée à la demande va dans un module importé seulement par elle (`reminderTimes.ts`, `reminders.ts`, `TtlMenu.svelte`), sinon Rollup le garde au démarrage.
- Scénario : échéances avancées par `node:sqlite` sur la base WAL du serveur en marche (`UPDATE … SET expires_at = unixepoch() - 1`), son du rappel reconnu par sa première fréquence (493,88 Hz en « Cristal »), erreurs de page relevées par `pageerror` et `console`.

Effets sonores et amis proches de J22 :

- Un son nouveau s’ajoute dans `SoundEvent`, `SOUND_EVENTS`, `SOUND_LABELS` et `MOTIFS` de `lib/soundfx.ts` ; sa première fréquence doit rester unique (test `j22.test.ts`), c’est ce qui permet au scénario de le reconnaître.
- Un son ponctuel ne part que de `playFx` (`store.ts`), sur une transition d’un événement en direct ; une boucle se dérive de l’état dans `syncSoundLoops` (comme `call_incoming` et `call_outgoing`), jamais d’un événement.
- Toute décision de notification passe par `notificationDecision` (`lib/notifyRule.ts`) avec l’auteur ou l’appelant : ne jamais tester `selfStatus === "dnd"` ailleurs.
- `lib/soundfx.ts` et `lib/notifyRule.ts` n’importent aucune valeur d’un autre module (seulement des types) : ils restent chargeables par `node --test`.
- Un chemin qui rompt une amitié doit appeler `close_friends::sever` dans sa transaction et annoncer les propriétaires rendus par `api::close_friends::announce_all`.
- Scénario : sons reconnus en enveloppant `AudioContext.prototype.createOscillator` (première fréquence de chaque groupe d’oscillateurs créés dans la même tâche), notifications en enveloppant `Notification`, page en arrière-plan par `document.hasFocus = () => false`, lancement de Chrome avec `--autoplay-policy=no-user-gesture-required` ; la bannière d’appel flottante porte `data-testid="incoming-call"`.

Dossiers, forums, AutoMod et voix d’administration de J27 :

- Rail de serveurs : `lib/guildFolders.ts::railEntries` (au démarrage) range les serveurs selon `settings.ui.guild_folders` ; tout calcul de glisser-déposer passe par `lib/guildFolderOps.ts::dropped` (à la demande), puis `updateSettings({ ui: { guild_folders } })`. Un dossier se dessine dans `RailFolder.svelte` (à la demande), un serveur dans `RailGuild.svelte` ; les styles du rail sont dans `ServerList.svelte` sous `.servers :global(…)`.
- Nouveau type de salon : l’ajouter à `ChannelType` (Rust) et `ChannelKind` (interface), puis passer en revue `holds_messages`, `channels.rs::stored_kind` et les `kind === "text"` de `ChannelList.svelte`. Le forum s’affiche à la place de `MessageList` dans `App.svelte`.
- Nouvelle règle AutoMod : une variante de `AutomodTrigger` (proto, `CHECK` de `automod_rules` par une nouvelle migration), sa validation dans `validated_metadata`, sa détection dans `api/automod.rs::hit`, son libellé dans `lib/automodRules.ts::TRIGGER_LABELS`.
- Nouveau type d’audit : `AuditActionType` (variante, `ALL`, `as_str`), l’union `AuditActionType` de `api.ts` et `ACTION_LABELS` de `AuditLog.svelte` (la liste des filtres en découle).
- Toute action interdite pendant une exclusion appelle `moderation::require_not_timed_out` (403 `40035`).
- Paquet de démarrage : à 498,45 kB après J27. Tout ajout à `store.ts`, `api.ts`, `webrtc.ts`, `ServerList`, `ChannelList`, `VoiceParticipants`, `UserBar`, `MessageInput`, `GuildMessage` ou `App.svelte` doit être compensé ou chargé à la demande ; mesurer par `vite build` aussitôt. Un `app.subscribe(f)` de `store.ts` appelle `f` tout de suite : le placer après les `let` qu’il lit (sinon page blanche, `Cannot access … before initialization`, que ni `tsc` ni `svelte-check` ne voient).

Spoilers, bloc-notes, fils et événements v2, archives de J28 :

- Toute nouvelle vue d’une pièce jointe passe par `MessageAttachments.svelte` (voile spoiler, visionneuse qui ignore une image voilée) ; ne pas réafficher `thumb_url` ailleurs sans `attachment.spoiler`.
- Le drapeau spoiler se pose sur le téléversement en attente (`PATCH /uploads/{id}` ou champ `spoiler`), jamais à l’envoi : ainsi salons, fils, posts et messages privés sont couverts sans toucher leurs routes d’envoi.
- Le salon « Messages enregistrés » se reconnaît par `DmChannel.saved_notes` ; tout titre de conversation passe par `store.ts::dmTitle` (qui le nomme) ; une route d’appel ou de groupe doit le refuser comme `call_channel` et `group_channel`.
- Un rappel d’événement n’est pas une ligne de `message_reminders` : il se déduit de `guild_event_rsvps.reminded_for` comparé à `starts_at` ; toute nouvelle façon de changer l’heure ou le statut d’un événement n’a rien à synchroniser.
- Un générateur testé par `node --test` (`highlight.ts`, `archiveExport.ts`, `notesForward.ts`, `socialView.ts`) n’importe que des types ; le colorateur rend des jetons affichés par `{#each}`, jamais par `{@html}`.
- Paquet de démarrage : 495,92 kB après J28 (498,45 en J27), grâce à la sortie du rendu des pièces jointes et du bloc de code vers des morceaux chargés à la demande ; garder les nouvelles fonctions derrière `import()`.

Capture 60 i/s, flux multiples, incrustation, audio intelligent, Replay vocal de J29 :

- Capture native : mesurer avant de changer (`native_capture_stats`, panneau « Détails ») ; tout fil qui touche WGC passe par `wgc::Apartment::enter` (qui garde l’appartement multithread vivant) ; une image ne passe dans le WebSocket que si aucun emplacement partagé ne la contient ; un nouvel accusé de la page doit nommer son emplacement.
- Toute fenêtre ouverte par la page principale de `rcord.exe` passe par une adresse exacte reconnue dans `on_new_window` ; le reste part vers le navigateur par défaut.
- Toute piste enregistrée par le Replay doit être attribuée (`remoteVoices`) et revérifiée à chaque bloc ; une voix sans accord n’entre jamais dans `ReplayBuffer` ; tout départ ou retrait purge.
- Le câblage audio optionnel (normaliseur, Replay) se charge à la connexion vocale par `voiceAddons.ts` ; `store.ts` et `webrtc.ts` ne portent que des crochets minces.
- Paquet de démarrage : 498,23 kB après J29.

Watch Together, tableau blanc et conversations secrètes de J30 :

- Tout envoi ou toute modification d’un message privé vérifie `secretDm(state, dmId)` : une conversation secrète n’accepte que `sendSecretMessage` de `secretDm.ts` (ciphertext seul) ; un nouveau chemin d’envoi vers une conversation (partage, invitation, export) doit l’écarter, et le serveur répond `40037` de toute façon.
- `lib/e2ee.ts`, `watchSync.ts` et `whiteboardModel.ts` restent purs (imports de types seulement) pour `node --test` ; IndexedDB, store et requêtes vivent dans `e2eeVault.ts`, `secretDm.ts`, `watchTogether.ts` et les composants.
- Un état temps réel lié à un salon vocal se range dans la table du registre vocal, à côté de `modes` : `forget_if_empty` l’efface, `lapse` gère le départ, les annonces différées passent par `settle` après `settle_whispers`.
- Une opération relayée par le gateway est typée et validée dans `rcord-proto`, limitée en débit par utilisateur, et ses refus remontent à l’émetteur (au plus une notice par 2 s, le bus d’événements est partagé).
- Le client ne compare jamais son horloge à un `updated_at_ms` du serveur : il passe par `ServerClock` (aller-retour REST le plus court).
- Un panneau `position: fixed` rendu sous un conteneur à `backdrop-filter` (`.ui-glass`) est rogné : le déplacer dans `document.body` par l’action `portal`.
- Paquet de démarrage : 499,48 kB après J30 ; ne pas charger à la demande ce qui doit s’afficher hors ligne (`PendingMessages`, `ConnectionBanner`) ni une région `aria-live` (`TypingBar`).

Webhooks, robots, commandes et interactions de J31 :

- Une route ouverte aux robots prend `Caller` (personne ou `Bot`) au lieu d’`AuthUser`, sans toucher à son corps : les contrôles de membre, de rôles et d’héritage restent ceux d’une personne ; toute autre route garde `AuthUser` et répond 401 à un robot.
- Tout nouvel événement gateway est classé dans `rcord_proto::application::event_gate` (toujours, par intent, jamais) ; un événement non classé n’est jamais envoyé à un robot, et le test `every_known_event_is_classified_and_unknown_ones_are_refused` liste les noms connus.
- Un message d’application passe par `post()` (robot, `embeds`/`components` réservés aux robots, `interaction` posé par le serveur seulement) ou `post_as_webhook()` ; sa mise à jour par `revise_from_app()` (`SEND_MESSAGES`, exclusion, AutoMod) ; AutoMod lit le texte des embeds par `screened_text`.
- Une image venue d’un tiers (avatar, miniature) passe par `app_media::resolve` : chemin local de ce serveur ou `https://` public téléchargé par le client borné de J18, jamais une adresse servie telle quelle à l’interface (CSP `img-src 'self' data: blob:`).
- Le robot visé par une interaction se déduit de la base (commande ou auteur du message et `custom_id` enregistré), jamais du corps ; le registre reste borné, sans tâche par interaction.
- Côté interface, tout J31 se charge à la demande ; `botKit.ts` reste pur (types seulement) pour `node --test` ; une commande slash ne doit jamais partir en texte faute de module ou de liste chargés.
- Paquet de démarrage : 492,74 kB après J31 (`VoiceParticipants` chargé quand un salon vocal a un occupant).

Socle technique de J41 (pile WebRTC à la demande, CI) :

- Aucun module du démarrage n’importe une valeur de `webrtc.ts` (les `import type` restent permis) : `store.ts` le charge par `loadRtc()` (promesse gardée, remise à nul sur échec pour qu’un nouvel essai refasse l’`import()`), attendue au début d’`enterVoice` avant `api.joinVoice`, dans le même `try`, puis l’époque est revérifiée. Hors ligne au premier vocal, l’échec remonte par `run()` (« Serveur injoignable… ») et rien ne reste en connexion.
- Dans le store, un appel vers WebRTC sur une connexion ouverte passe par la variable `rtc` (toujours posée quand `voiceConnection` l’est) avec une garde `rtc !== null`, ou par `media`, le module rendu par `loadRtc()` ; un appel possible sans connexion (`refreshAudioDevices`, `testMicrophone`) attend `loadRtc()`. `saveVideoData` est appliqué au chargement du module puis par l’abonnement `rtc?.saveVideoData(…)`.
- Ce qui sert au démarrage sans connexion vit hors de `webrtc.ts` : `SHARE_PROFILES` dans `shareProfile.ts`, l’orateur prioritaire (`canPrioritySpeak`, `togglePrioritySpeaking`) dans `prioritySpeaker.ts`, importé par `keybindRuntime.ts` que `voiceLive.ts` charge après `READY`. `voicePriority.ts` ne garde que l’atténuation (`refreshPeer`) et n’est chargé que pendant un vocal. Un composant chargé à la demande peut importer `webrtc.ts` directement (`AudioDevices` pour `canChooseOutput`).
- Vérifier après tout changement de la voix : `vite build --sourcemap --outDir target/...`, aucune source `webrtc.ts`, `outgoing.ts`, `sdp.ts`, `videoSaver.ts` ni `voiceQuality.ts` dans la carte de `index-*.js`, et aucun morceau chargé avant le vocal qui importe `webrtc-*.js` (`grep -l webrtc- dist/assets/*.js`). Dans Chrome, aucune requête `webrtc-*.js` avant le premier vocal.
- Un `{#await}` d’`App.svelte` qui peut s’ouvrir hors ligne prend un `{:catch}` (celui du dock vocal en avait besoin : préchargement du CSS de `VoiceDock` refusé hors ligne).
- CI : le job `rust` commence par libérer le disque du runner (`/usr/share/dotnet`, `/usr/local/lib/android`, `/opt/ghc`, `/usr/local/.ghcup`, `/opt/hostedtoolcache/CodeQL`, `/usr/share/swift`, `/usr/local/share/boost`, images Docker), entre deux `df -h /` ; ne jamais y retirer Rust, Cargo, Node, Chrome, les outils C ni tout `/opt/hostedtoolcache`.
- Paquet de démarrage : 454,68 kB après J41 (493,85 avant), 45 kB de marge sous 500 kB. Prochain levier repéré si besoin : environ 23 kB de fonctions de `store.ts` exportées mais appelées seulement par des vues chargées à la demande (conversations privées, réglages du serveur, sécurité, Panneau Admin).

Connexions vérifiées (J46b) :

- Un fournisseur nouveau : variante de `ConnectionProvider` (proto : `ALL`, `as_str`, `label`, `method`, `pkce`, `activity`, `profile_url` construit à partir d’un identifiant validé), valeur du `CHECK` de `user_connections.provider` (et de `connection_flows.provider` s’il passe par un flux) par une nouvelle migration qui reconstruit la table, branche dans `connections/providers.rs` (`authorize_url`, `exchange`, `refresh`, `identity`) ou un module à part comme `steam.rs`, entrée de `PROVIDERS` dans `lib/connections.ts` (couleur, tracés, hôtes admis pour le lien), cas dans `e2e_j46b_oauth_connections.rs` avec le faux fournisseur et `tests/j46b.test.ts`. Vérifier le format chez le fournisseur (WebSearch), jamais de mémoire.
- Toute requête vers un fournisseur passe par `state.outbound.call` (réponse bornée, garde des adresses publiques) ; un test remplace `state.outbound` par `Outbound::new(Network::pinned([...]))` vers un faux fournisseur `axum`. La vérification de domaine n’utilise pas `Outbound` : elle résout elle-même par `ConnectionService::dns` et ne se connecte qu’aux adresses publiques obtenues (`resolve_to_addrs`, résolveur `NoLookup`) ; un test change `dns` (faux serveur DNS UDP construit avec `dns::encode_answer`) et `web` (`Network::pinned` pour un faux site, `Network::Public` pour prouver l’anti-SSRF).
- Un jeton ne s’écrit en base que scellé (`ConnectionService::seal`, données associées `token_aad(user, provider, external_id)`) ; la table refuse une valeur sans `enc1:`. Il ne sort jamais du serveur : `UserConnection` n’a pas de champ de jeton, `PublicConnection` pas d’`external_id`. Un jeton d’accès s’obtient par `activity::access_token` (renouvellement et rotation compris).
- `redirect_uri` ne vient que de `RCORD_PUBLIC_URL` (`ConnectionService::redirect_uri`) ; le `state` se fabrique par `signed_state` après `start_flow` et se vérifie dans `complete` dans cet ordre : `take_flow` (usage unique), signature contre la ligne, fournisseur, échéance, cookie de liaison, compte encore actif. Ne jamais lire l’utilisateur dans la requête de retour.
- Tout changement des connexions d’un compte se termine par `api::connections::announce` (`USER_CONNECTIONS_UPDATE`, liste complète) ; côté interface, l’événement se lit dans `ConnectionsSettings.svelte` par `onDispatch`, rien n’est ajouté à `store.ts`.
- `ConnectionService::configure` ne lit jamais le système (résolveur vide) : seul `from_env` lit `RCORD_DNS_RESOLVER` ou `/etc/resolv.conf`, sinon un test qui suppose « domaine indisponible » échoue sur la CI Linux.
- Une activité posée par le serveur passe par `presence::set_linked` (une par compte, vue par tous les observateurs, effacée à la déconnexion du gateway) puis `presence::broadcast` ; `activity::steady` évite de republier un même titre qui dérive de quelques secondes.
- Interface : tout reste derrière `import()` (`ConnectionsSettings`, `DomainVerifyDialog`, `ProfileConnections`, `ConnectionMark`, `lib/connections.ts`) ; `lib/connections.ts` n’importe que des types pour `node --test`, et `profileView.ts` laisse `details.connections` brut (`unknown[]`) que `readPublicConnections` lit. Un lien de profil n’est affiché que par `safeProfileUrl` (https, hôte du fournisseur).
- Scénario Chrome : le vrai binaire ne peut pas joindre un faux fournisseur ; lancer l’étape ignorée `chrome_stage_serves_the_interface_with_fake_providers` de l’e2e (`RCORD_J46B_UI_DIR`, `RCORD_J46B_PORT`, `RCORD_J46B_SECONDS`), qui sert l’interface et publie seule les jetons de domaine dans son faux DNS ; remplacer `window.open` par `evaluateOnNewDocument` pour lire l’adresse de départ, puis faire la danse OAuth dans un onglet du même contexte avec `setRequestInterception` (répondre 302 vers `redirect_uri` avec `code=ok.<code_challenge>`). Vider un champ par `value = ""` et un événement `input`, pas par un triple clic.
- Paquet de démarrage : 464,09 kB après J46b.

API des robots v2 et voix des robots (J45) :

- Une réponse d’interaction nouvelle : variante d’`InteractionResponse` (proto), refus des combinaisons interdites dans `callback` avant `claim` (une autocomplétion ne répond que par des choix, une soumission de modale n’ouvre pas de modale), puis `set_original` si elle produit un message ; une route à jeton d’interaction passe par `resumed` (réponse déjà donnée, 15 minutes, plafond du robot, robot toujours membre).
- Le registre d’interactions n’a pas de tâche par entrée : expiration par entrée (`Pending::alive`), plafonds par personne et par application dans `open`, purge par `forget_user`, `forget_application` et `forget_bot_in_guild` ; une attente (autocomplétion) se libère par le garde `Finish`, jamais à la main.
- Une modale ne se prend (`take_modal`) qu’après `open` réussi et avant l’envoi d’`INTERACTION_CREATE` ; ses champs viennent de la modale gardée, jamais du corps.
- Une route ouverte à un robot : `Caller` au lieu d’`AuthUser`, puis vérifier si une garde propre aux robots s’impose (`roles::require_sight` pour un salon, délégation complète pour un rôle) et si elle renvoie des messages (`messages::redact_for_bot`).
- Tout événement émis se classe dans `event_gate` ; le script de contrôle de J45 (noms passés à `GatewayEvent::*` comparés à la liste) n’a trouvé que `FRIEND_NICKNAME_UPDATE`, classé `Never`.
- Voix des robots : tout paquet passe par `gateway/bot_voice.rs` (`Pacer`, `admissible_bot_packet`, état vocal relu à chaque paquet, `muted()`), puis par `SfuFeed` en mode `sfu` ou par `RelayHub::join_speaker` ; un robot ne reçoit jamais de voix (`listens: false`, injecteur jamais destinataire). Côté SFU, un injecteur se change par `open_feed`, `inject`, `close_feed` et se recalcule dans `recompute` ; `STATE` et `DISCONNECT` le visent par l’utilisateur.
- Côté interface, tout ce qui touche aux robots reste derrière `import()` (`slashCommands.ts`, `BotModalDialog`, `AppMessageParts`, `SlashMenu`) ; `botKit.ts` reste pur pour `node --test` ; une modale ou une réponse arrivée avant la réponse 202 est gardée 5 secondes (`earlyModals`, `earlyAnswers`).
- Scénario Chrome : taper `/ticket ` avec une espace finale ; viser `[data-testid="bot-modal"] .count` (d’autres `.count` existent) ; compter l’audio d’un robot par CDP `Network.webSocketFrameReceived` (opcode 2) sur le WebSocket du relais, expéditeur aux octets 2 à 10 ; un robot Node se pilote avec `WebSocket` et `fetch` globaux.
- Paquet de démarrage : 464,00 kB après J45.

Echo v3 (J44) :

- Une commande d’Echo s’ajoute à `NATIVE_COMMANDS` de `companion.ts` (nom en `[a-z]`, usage, description, groupe, alias, exemples, `secret: false` si elle envoie en clair du texte tapé), à `runEcho` de `echoRun.ts` et à `tests/j44_echo.test.ts` ; l’espace `/echo` et l’aide en découlent. Une commande homonyme d’un robot du serveur l’emporte ; aucune liste chargée bloque tout.
- Tout ce qu’Echo dépose après un `await` passe par `pushIn` ou `replaceIn` avec la portée (`Scope`) prise au début : un résultat tardif d’une session close est jeté.
- Un bouton de carte est une `EchoButton` traitée par `pressButton` ; un résultat à publier passe par `composerInsert` avec `submit` (compositeur principal seulement, vide, jamais désactivé), jamais par une route d’envoi propre à Echo.
- Toute transition d’absence prend `state.afk.turn()` ; un chemin d’envoi nouveau appelle `echo::after_message(…).await` avec ses destinataires atteints et `returns` (faux pour Messages enregistrés) ; une mention n’est gardée que par identifiants et relue par `afk_recap`.
- Une statistique nouvelle n’agrège que la liste rendue par `roles::visible_channel_ids` (hors fils et messages supprimés) et n’a pas de cache partagé entre lecteurs.
- Un minuteur se change par le modèle pur `echoTimerModel.ts` puis `echoTimers` ; l’enregistrement par compte suit le magasin (`persistTimers`), l’onglet qui reçoit `storage` adopte l’état stocké.
- Une devise n’entre dans `FIXED_PER_EUR` qu’avec une source primaire datée (section 8) ; une parité d’ancrage va aussi dans `PEGGED_TO_EURO`.
- Scénario Chrome : axe s’injecte par `page.evaluate` du source (la CSP refuse `addScriptTag`) ; « @nom » ouvre les suggestions et Entrée les prend, terminer par une espace ; les statuts personnalisés se lisent dans les trames `PRESENCE_UPDATE` d’un autre compte (CDP `Network.webSocketFrameReceived`) ; un robot installé compte parmi les membres ; une conversation secrète s’ouvre par l’API après `PUT /users/@me/e2ee-key` des deux comptes.
- Paquet de démarrage : 463,93 kB après J44.

Popover Connexion, menu vocal, sons, overlay et agent du bureau (J43) :

- Une donnée de diagnostic vocal se lit dans `voiceStats.ts` (pur, `node --test`) à partir des rapports `getStats` ; l’échantillonnage par participant passe par `voiceDiagnostics.ts::sampleLinks` (`store.voiceStatsPeers`). Toute étiquette de chiffrement passe par `encryptionStatus`, qui se fonde sur `transport.dtlsState` et `srtpCipher`, jamais sur `voice.mode` seul ; ne jamais écrire « de bout en bout » pour la voix.
- Un champ nouveau de l’export de diagnostic s’ajoute à la liste blanche `EXPORTED_FIELDS` (jamais d’adresse, d’identifiant, de fragment ICE, de certificat ni d’empreinte) avec son cas dans `tests/j43.test.ts`.
- Une fenêtre vocale nouvelle (au-dessus d’un popover qui se ferme au clic dehors) se monte par `VoiceToolsLayer` : variante de `VoiceToolsView` dans `panels.ts`, puis `voiceTools.set(…)`.
- Une entrée du menu vocal va dans `voiceMemberItems` de `menus.ts`, dans son groupe ; un état local à afficher dans une case doit vivre dans `app` (`localSets`, `userVolumes`) ou faire avancer `menuRefresh`, sinon la case ne suit pas (le menu ne se recalcule que sur `$app` et `$menuRefresh`).
- Couper un participant localement sans toucher son volume enregistré : `rtc.setPeerHushed` (ensemble `hushed`, distinct de `silenced` du mute serveur).
- Un son nouveau : entrée dans `SoundEvent`, `SOUND_EVENTS`, `SOUND_LABELS` et `MOTIFS`, première fréquence unique ajoutée à `CRYSTAL_SIGNATURES` de `tests/j22.test.ts` ; un son de la salle (qui doit se taire en sourdine) va aussi dans `ROOM_EVENTS`. Le premier oscillateur créé porte la signature ; le corps (sous-octave) et le passe-bas sont ajoutés par `scheduleRecipe`, jamais dans `Recipe.voices`.
- Une préférence de l’overlay s’ajoute à `OverlayPrefs` (Rust, `#[serde(default)]` pour relire les anciens fichiers), à `OverlayPrefsPatch`, à `readSnapshot`/`read*` de `overlay/view.ts` et à `OverlaySettings` ; la page `overlay.html` n’importe toujours que `view.ts` et `@tauri-apps/api`. Tout texte envoyé à l’overlay est borné en Rust (`sanitize_state`, `sanitize_notice`) ; une notification passe par `notice_allowed`, et côté interface par `overlayFeed.ts::notify` (mode streamer).
- Scénario Chrome : le contenu des popovers et des menus arrive par `import()`, attendre son sélecteur avant de le lire ; déclencher une série de clics dans une liste qui défile par `element.click()` ; `STREAM` n’est pas dans les permissions de départ, donner un rôle qui l’accorde pour tester une demande de stream ; le bureau simulé enregistre chaque `invoke` et émet les événements par les rappels de `plugin:event|listen`.
- Paquet de démarrage : 462,88 kB après J43.

Découvrir et vue cinéma (J42) :

- Une catégorie de Découvrir nouvelle : variante de `DiscoverCategory` ou `AppDiscoverCategory` (proto, `ALL`, `as_str`, `label`), valeur du `CHECK` par une nouvelle migration (colonne `discover_topic` ou table `application_discovery`), entrée de `DISCOVER_TABS` ou `APP_DISCOVER_TABS` (`discover.ts`, icône connue de `icons.ts`) ; `tests/j42.test.ts` compare les identifiants au proto et à la migration.
- Un badge « vérifié » ne se pose que par les routes `/admin/discovery/…` (`InstanceAdmin`) ; `save` et `save_application` ne l’écrivent jamais, et `UpdateGuildDiscoveryRequest`/`UpdateApplicationDiscoveryRequest` le refusent (`deny_unknown_fields`).
- Vue complète ou lecteur réduit : toujours par `stageView(state, $stageFocus)` de `voiceDock.ts` (dérivé de l’endroit, jamais d’un effet) ; on ancre la vue complète par `showStream` ou `expandStage`, on réduit par `minimizeStage`. Le lecteur réduit et la vue complète réutilisent le `MediaStream` de `app.watching` : ne jamais appeler `watchVideo` ni `unwatchVideo` pour changer de vue.
- Une commande nouvelle de la vue cinéma va dans la pilule de `CinemaStage` (élément marqué par l’action `bar`, qui tient les barres visibles au survol) ; un menu déroulant ouvert dans une barre (`aria-expanded="true"` sous `[data-cinema-bar]`) empêche le masquage, rien d’autre dans le conteneur ne doit le faire.
- Scénario : la vidéo en pair-à-pair passe par le relais du serveur, donc compter les images par `requestVideoFrameCallback` sur l’élément `<video>` et les abonnements par les messages `{"op":"watch"}` du WebSocket du relais, pas par `getStats` ; l’écran se simule en remplaçant `getDisplayMedia` par `getUserMedia` dans `evaluateOnNewDocument`.
- Sur téléphone, le dock vit dans le tiroir du compte : tout ce qui doit rester visible pendant la navigation (le lecteur réduit) se rend hors des tiroirs (`mini-float` d’`App.svelte`), jamais seulement dans `dock()`.
- Paquet de démarrage : 457,53 kB après J42 ; `cinema.ts`, les composants du cinéma et de Découvrir restent derrière `import()`.

Menus, sourdines et boîte de réception (J40) :

- Un menu contextuel se construit dans `menus.ts` (chargé à la demande) ; toute sourdine passe par `muteBranch(scope, id, libellé, sujet)`, qui ajoute l’heure de fin et « Réactiver le son » ; une confirmation est un toast de 2,5 s, montré seulement quand l’action a réellement abouti.
- Une couche qui doit se fermer à Échap avant tout le reste prend `use:escapeLayer={fermer}` (`escapeStack.ts`) ; `Shortcuts` ignore Échap tant qu’un `[data-escape-layer]`, un `[role="menu"]` ou une modale est ouvert.
- Une nouvelle portée de réglage de notification se déclare dans `NotificationScope` (Rust et TypeScript), `scope_key` et `map_notification`, le filtre d’existence de `preferences::notifications`, `validated_target`, `SCOPES` et `SCOPE_ORDER` ; le `CHECK` de `scope_type` impose de reconstruire la table.
- Paquet de démarrage : 493,85 kB après J40 ; `safeMode.ts` n’est chargé que si un CSS personnalisé est enregistré.
- Correctif de J40 (BUG-001) : tout changement de propriétaire passe par `guilds::transfer_ownership`, qui retire le successeur de `guild_screening_pending` dans sa transaction (`screening::release`) et le dit par `Transferred.released` ; l’appelant émet alors `MEMBER_SCREENING_UPDATE` (`screening::tell_member`). Une lecture de l’attente passe par `screening::is_pending` ou `pending_guilds`, qui n’y comptent jamais le propriétaire.
- Correctif de J40 (BUG-002) : un registre en mémoire indexé par utilisateur que ni `voice_state::leave` ni la fermeture du gateway ne vident s’oublie dans `account::delete_account`, après la suppression en base et avant `announce_revocation` (aujourd’hui `afk`, `stats`, `interactions`, `activity_log::forget_user`) ; `activity_log` doit y être vidé sans `persist`, sinon la fermeture du gateway réécrit l’historique d’activités effacé.

Voix pro, aperçus et raccourcis (J39) :

- Tout micro passe par `openMicrophone` de `webrtc.ts` : le filtre local (`noiseSuppression.ts`, `noise-worklet.js`) s’y branche à la demande et rend un flux qui remplace le micro partout ; un nouveau champ de `Processing` doit entrer dans `sameProcessing`, sinon le micro n’est pas rouvert au changement.
- Un flux transformé (micro filtré, caméra à effet) enregistre sa libération par `holdRelease` ; `stopStream` l’appelle ; la fin de la piste d’origine est propagée par un événement `ended` sur la piste produite.
- Une donnée vocale éphémère du serveur vit dans un magasin de `AppState` (`previews`), revalidée à la lecture contre `state.voice` et balayée par la boucle de 15 s de `timers.rs` ; rien en base ni sur disque.
- Un module testé par `node --test` (`customKeybinds.ts`, `voiceStats.ts`, `voicePro.ts`, `cameraMask.ts`, `noiseSuppression.ts`, `noise-worklet.js`) n’importe que des types ; un `AudioWorklet` testable exporte sa classe et n’appelle `registerProcessor` que s’il existe.
- Paquet de démarrage : 499,13 kB après J39 ; les gestionnaires d’événements nouveaux vont dans `voiceLive.ts` (chargé par `channelLive.ts`), les toasts sont montés par `mount` depuis le module qui les reçoit.

Salons, voix enrichie, règlement et annonces (J38) :

- Toute action refusée pendant une exclusion temporaire appelle `require_participation` (ex-`require_not_timed_out`), qui refuse aussi un membre en attente du règlement (403 `40079`) : une nouvelle action de participation n’a qu’un appel à ajouter.
- Un champ de salon ajouté va dans `Channel` avec `skip_serializing_if`, dans `CHANNEL_COLUMNS` et `ChannelRow`, dans `insert_with` et `update` s’il est réglé par `PATCH`, dans `merged_channel` et `UpdateChannelRequest::is_empty` ; un champ réservé aux membres qui voient le salon est retiré par `public_view` (comme `topic` et `voice_status`).
- Tout traitement « le salon vient de se vider » passe par la file `vacated` du registre vocal (`forget_if_empty` avec la guilde), vidée par `settle_vacated` dans `announce_state`, `announce_departure` et `depart`, puis `voice_channels::vacated` (tâche détachée) ; ne pas appeler chaque chemin de départ à la main.
- Une redirection de jonction vocale se fait dans `voice::join` avant le jeton (`target` remplacé) ; côté client, `enterVoice` suit `server.channel_id` et `spawnedFor` évite une seconde jonction à l’arrivée de son propre état.
- Un aperçu par rôle passe par `previewing(state)` : `guildPermissions`, `previewed` (les trois affectations de `channelPermissions`) et `isGuildOwner` ; un composant qui lit `owner_id` directement n’en tient pas compte.
- Paquet de démarrage : 496,78 kB après J38 (503,49 kB au premier essai). `channelLayout.ts` n’est importé que par `channelDrag.ts`, chargé quand l’utilisateur peut gérer les salons ; les gestionnaires d’événements nouveaux vivent dans `channelLive.ts` (chargé après `READY`, par `onDispatch`) ; toute nouvelle modale de salon passe par l’hôte unique `ChannelToolsLayer`.

Chat v2, autocollants et GIF (J37) :

- Une donnée par message nouvelle va dans une table annexe avec une étape `attach` dans les deux `hydrate_links` (salon et message privé), et est posée sur la structure dans `post()`/`dms::send` avant l’annonce ; son nettoyage passe par `chat::discard` (suppressions douces) et un déclencheur (suppression définitive). La liste des colonnes des messages privés n’a plus de place pour un tuple sqlx.
- Un transfert ou un envoi interne passe par `post()` ou `dms::send` avec un champ `serde(skip)` (`forwarded`) pour garder AutoMod, mode lent, exclusion, blocage et permissions.
- Toute sortie HTTP du serveur passe par `state.outbound` (`fetch` borné, garde SSRF) ; un test la remplace par `Network::pinned`. Aucune donnée ne s’ajoute à `Config` (les e2e la construisent en entier) : un réglage d’hôte nouveau va dans un champ d’`AppState` lu par `app::serve`.
- Un fichier d’expression de serveur (autocollant) vit dans `emojis/` pour être sauvegardé, compté et purgé ; ajouter ses noms à la liste gardée de la purge et à `guilds::dissolve`.
- Paquet de démarrage : 499,68 kB après J37 (505,92 kB au premier essai). Sortis du démarrage : la barre d’actions des messages (montée au survol ou au focus), l’éditeur de message, la liste des pièces jointes et la liste de suggestions du compositeur, le bandeau de réponse ; un module pur partagé avec le démarrage est réduit au strict nécessaire (`editable.ts`), le reste (`chatV2.ts`) n’est importé que par des morceaux à la demande. Il ne reste qu’environ 0,3 kB : tout ajout au démarrage doit être compensé. La barre d’actions dépend du pointeur (`hovering`) ou du focus (`focused`), jamais d’un seul état partagé.

Profils complets, médias animés et comptes multiples (J36) :

- Un champ de profil enrichi va dans `ProfileDetails` (`details` de `GET /users/{id}`), jamais dans `User` ; il se lit par `full_profile::details` avec un `DetailsView` (comptes masqués pour soi seulement, audience des activités).
- Toute fin d’activité passe par `gateway/activity_log` (`observe` après `set_activities`, `close_seat` au départ d’une session, `close_user` au passage Invisible) puis `persist`.
- Toute animation d’image (GIF ou WebP) passe par `write_frames` de `storage/media.rs` ; le nom stocké garde le schéma `a_…` et `_gif`.
- Un rafraîchissement de session envoie toujours `user_id` (`api.configure({ account })`) ; un nouveau cookie de rafraîchissement passe par `refresh_cookie(token, max_age, owner)`.
- Une nouvelle migration impose de relever, dans les tests de `rcord-db`, `latest_migration()`, `MAX(version)` et les noms de sauvegarde `pre-migration-…-to-00NN`.
- Paquet de démarrage : 497,88 kB après J36 ; une fonction du store qui ne sert qu’à des vues chargées à la demande va dans un module à part (`lib/moderation.ts`), et plusieurs modales se montent par un seul hôte à la demande (`ProfileLayer.svelte`).

Salons Conférence, modèles, flux et PWA (J35) :

- Un nouveau type de salon : ligne `channels` d’un type existant plus une table annexe, `CASE` de `CHANNEL_COLUMNS` et `stored_kind` ; `channels::insert_kind_rows` écrit les deux dans la même transaction (aussi pour un modèle).
- Toute requête HTTP sortante (flux, push) passe par `state.outbound` (`storage::unfurl::Outbound`) : `admits_resolved` avant d’accepter une adresse, `get_feed` ou `post` ensuite ; un test e2e remplace `state.outbound` par `Outbound::new(Network::pinned([...]))`.
- Une décision de notification côté serveur réutilise `rcord_proto::push::notification_decision`, copie de `notifyRule.ts` : changer l’une impose de changer l’autre et leurs deux tables de cas.
- Une vue liée à un événement gateway peu fréquent s’abonne par `panels.ts::onDispatch` depuis un composant chargé à la demande, sans rien ajouter à `store.ts`.
- Paquet de démarrage : 498,66 kB après J35 ; un module partagé entre le démarrage et une partie chargée à la demande part entier au démarrage (`videoSaver.ts` séparé de `dataSaver.ts` pour cette raison).

Echo v2 et compte officiel v2 (J34 Echo v2) :

- Une carte du fil officiel se pose avec son avis par `system_repo::deliver_with_card` (même transaction, ligne dans `system_notice_cards`) et arrive au client par `attach_cards` (hydratation des messages privés) ou `broadcast_one` ; un nouveau type de carte ajoute une variante à `SystemCard` et une valeur au `CHECK` de `system_notice_cards`, jamais à `system_notice_kind`.
- Un changement d’état d’une carte se fait par compare-et-échange sur `state` (`set_login_state`) puis `SYSTEM_CARD_UPDATE` vers le titulaire ; la vérification d’appartenance (403) précède toute action.
- Une commande Echo d’IA va dans le groupe `ai` de `NATIVE_COMMANDS` : cachée de l’autocomplétion et répondue « IA locale non activée » sans rien publier tant que `ask_enabled` est faux ; côté serveur, 404 avant toute autre vérification.
- Un module qui formate des dates (`timestamps.ts`, `echoMath.ts`) prend la langue, le fuseau et l’instant en paramètres pour que `node --test` soit le même sous Windows et en CI ; comparer aux sorties d’`Intl` plutôt qu’à des chaînes figées quand ICU insère des espaces fines.
- Une horloge d’interface partagée passe par un magasin `readable` qui démarre au premier abonné et s’arrête au dernier (`clock.ts`) ; jamais un `setInterval` par message.
- Un appel du chemin d’envoi des messages ne lit pas la base pour l’absence : `AfkBook` en mémoire, rechargé par `load_afk` au démarrage.
- Paquet de démarrage : 497,10 kB après J34 Echo v2 (`RcordSelect` sorti du démarrage ; visite, minuteurs, cartes et réglage du rapport chargés à la demande).

Sécurité durcie de J34 :

- Une route d’administration prend `InstanceAdmin` (drapeau, liste blanche, 2FA) et appelle `admin.require_sudo()` si elle détruit ou change l’instance ; une action critique du compte passe par `auth::confirm_fresh(state, user, password)`.
- Un test e2e qui administre arme le compte par `tests/support::arm_admin` (setup et activation TOTP, puis sudo par mot de passe) après la promotion ; jamais de dérogation dans le code.
- Toute image stockée passe par `profile_media::receive(…, payeur)` ; toute image distante d’application par `app_media::resolve` (quota de l’instance) ; une nouvelle référence d’image d’application doit rester visible de `message_apps::media_texts`, sinon la purge la supprime.
- Un nouveau secret critique s’ajoute à `hardening::check_startup` ; une nouvelle variable de l’hôte à `SecurityPolicy::from_env` (jamais `set_var` dans un test : `state.security` se remplace).
- Côté interface : toute requête passe par `api.request` (rafraîchissement sur 401 `40001`, invite sudo sur 403 `40058`) ; un code d’erreur nouveau se traduit dans `CODE_FAILURES` ; tout champ texte hérite de la règle commune de `theme.css`, un champ intégré à un conteneur déjà stylé pose `box-shadow: none` ; le paquet de démarrage est à 497,39 kB après J34.

Compte système, annonces et Echo de J33 :

- Une alerte passe par `system::notify` (tâche détachée : une erreur ne remonte jamais) ; une annonce par `system::publish` (lots de 100, partagé avec le CLI) puis la diffusion cadencée de `system::announce`.
- Toute route qui écrit dans une conversation privée passe par `dms::writable_channel` (refus `40055` du fil officiel) ; tout nouveau champ de nom par `system::refuse_reserved`.
- Une commande native d’Echo s’ajoute à `NATIVE_COMMANDS` (`companion.ts`), à `runEcho` (`echoRun.ts`) et à `tests/j33.test.ts` ; une commande du serveur homonyme l’emporte.
- Paquet de démarrage : 496,88 kB après J33 (`echoRun`, `EchoFeed`, `SlashMenu` et les panneaux d’administration chargés à la demande ; seuls `echoFeed.ts` et `OfficialBadge.svelte` restent au démarrage).

SDK complets de J46 :

- Toute route ouverte aux robots : helper dans `sdk/ts/src/routes.ts` et `sdk/python/rcord_bot/routes.py`, entrée de `BOT_ROUTES` dans les deux, corps vérifié contre `rcord-proto` (pas de mémoire : `messages` et non `message_ids`), appel dans les balayages réels (`sweep` de `live.test.ts`, `test_every_route_with_the_cache_and_the_rest_gate` de `test_live.py`), qui échouent si un helper de `BOT_ROUTES` n’est pas appelé ; ligne dans `REST_ROUTES` de `devDocs.ts`.
- Tout événement utile aux robots : type dans `GatewayEvents` (TypeScript) et modèle `TypedDict` (`models.py`) ; s’il touche un objet en cache, règle dans `cache.ts` et `cache.py`.
- Toute règle de validation nouvelle côté serveur (commandes, composants, modales, embeds) se reprend dans les builders des deux SDK, avec un test unitaire de chaque côté.
- Python : `npx --yes pyright@1.1.408` dans `sdk/python` reste à 0 erreur en strict, sans `# type: ignore` ni commentaire ; un test n’utilise aucun membre privé (points d’injection publics : `transport`, `connect`, `voice_connect`, `VoiceDriver`).
- TypeScript : `npm run check` et `npx tsc -p tsconfig.build.json --noEmit` (le cœur n’importe aucun `node:`) ; l’effacement des types de Node interdit les propriétés de paramètre, les `enum` et les décorateurs ; une classe de base ne déclare pas de champ optionnel sans valeur (il masquerait les méthodes des sous-classes).
- Une réponse d’interaction passe par `priority: true` (places réservées) ; un gestionnaire qui lit le REST avant de répondre commence par `defer()`.
- Tests réels : une application par robot (3 `Identify` par 30 secondes), des comptes par scène (32 interactions vivantes par personne pendant 15 minutes, 10 par 10 secondes), `seek` plutôt que `next` pour un événement émis avant la réponse attendue, `RCORD_LIVE_ONLY` pour ne rejouer qu’un sous-test ; l’injecteur du SFU ne s’ouvre qu’au premier paquet : émettre pendant un relevé `rcord-voice status`.
- CI `sdk` : Node 22 n’a pas de `CloseEvent` global (un faux socket envoie `Object.assign(new Event("close"), { code, reason })`) ; Python 3.11 ; essayer localement par `npx -y node@22` et `uv run --python 3.11 --no-project`.
- Les extraits de `devDocs.ts` sont des programmes complets : le test réel TypeScript les exécute dans les deux langages, la suite Python les extrait par `node --input-type=module`.
- Paquet de démarrage : 464,00 kB après J46 (documentation chargée à la demande).

Automatisations, SDK et documentation de J32 :

- Toute exécution d’automatisation passe par `automation_engine::execute` : rôles par `may_delegate_role` (revérifié contre l’auteur) puis `set_member_role`, messages par `post_as_webhook` avec `app.automation_id`, jamais par `post()` ; un nouveau point d’entrée (déclencheur) se branche après l’annonce de l’événement d’origine et se détache (`spawn_logged`), sans jamais faire échouer la requête d’origine.
- `message_posted` n’est appelé que depuis `messages::post` pour un message d’une personne hors fil : l’anti-boucle tient à ce seul point d’appel, à garder.
- Un `PATCH` qui ne touche ni déclencheur ni actions ne revérifie pas les rôles et ne change pas l’auteur.
- Les SDK (`sdk/ts`, `sdk/python`) n’ont aucune dépendance d’exécution ; toute nouvelle route ou tout nouvel opcode ouvert aux robots s’ajoute aux deux, à `lib/devDocs.ts` et au test réel `sdk/ts/tests/live.test.ts` (qui exécute aussi les extraits de la documentation).
- Paquet de démarrage : 492,89 kB après J32 (`GuildAutomations` et `DeveloperDocs` chargés à la demande).
