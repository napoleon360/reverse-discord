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

Mesurer (J8) :

- Tout lancement de `rcord-server`, `rcord-voice`, `rcord-cli` ou `rcord-loadtest`, même `--help`, se fait avec `DATABASE_URL`, `RCORD_DATA_DIR` et `RCORD_ATTACHMENT_DIR` pointés vers un dossier jetable ; `rcord-loadtest seed` n’a pas de valeur par défaut pour la base (`--database-url` ou `DATABASE_URL` obligatoire).
- Ordre d’une campagne : serveur et SFU démarrés, `setup`, serveur arrêté, `seed`, serveur relancé, puis `rest`, la diffusion et `voice` ; commandes exactes dans `docs/benchmarks.md`, section 2. Mesurer sur une machine au repos (ni compilation ni scénario Chrome en parallèle) et en release ; refaire la campagne après toute modification du code Rust mesuré.
- Le générateur respecte les limites de débit du serveur (rotation des comptes, pauses) ; une réponse 429 est comptée à part et n’entre pas dans les centiles. Ne pas simuler d’adresses par `X-Forwarded-For` et ne pas toucher aux limites du serveur pour mesurer.
- Une nouvelle mesure : une fonction qui renvoie une `Measure` dans `rest.rs` (ou un champ du `summary` JSON final d’un mode), un test unitaire de ses parties pures, une ligne dans `docs/benchmarks.md` avec sa commande.
- `cargo test --workspace --all-targets` (CI) exécute aussi les bancs Criterion en mode test : un banc garde une préparation courte sans `--bench` (voir `corpus_size` de `history_search.rs`).
