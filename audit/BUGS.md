# rcord — Rapport QA & Stabilité (audit partiel)

> Audit mené par l'agent QA (Opus 5.5) le 28/11/2026 contre une instance locale isolée.
> **Audit interrompu** (crédit API épuisé) pendant l'analyse du domaine « structures mémoire / suppression de compte ».
> Dépôt réellement à **J40** (et non J38). Baseline : **957 tests passés, 0 échec** (`cargo test --workspace`).
> Bundle Vite de démarrage : **493,85 kB** (< 500 kB, conforme).

## Bugs trouvés

### [BUG-001] Un membre en attente de règlement devenu propriétaire reste bloqué (40079)
- **Gravité : Majeur**
- **Domaine & Jalon : Permissions / Règlement serveur (J38)**
- **Localisation : transfert de propriété `PUT /guilds/{id}/owner` (`guilds::transfer`) vs `guild_screening_pending` / `screening::is_pending`**
- **Reproduction (confirmée dynamiquement, scénario s1) :**
  1. Alice crée un serveur, invite Bob et Carol.
  2. Carol rejoint ; Alice active le règlement (`PUT /guilds/{id}/screening {enabled:true}`).
  3. Bob rejoint → il est « en attente » (pending).
  4. Alice transfère la propriété à Bob (`PUT /guilds/{id}/owner`) → 200.
  5. Bob, **désormais propriétaire**, poste un message → **403 `40079` « accept the server rules before taking part »**.
  6. `GET /screening` renvoie `pending: true` pour Bob.
- **Observé vs attendu :** le propriétaire du serveur ne devrait jamais être soumis au règlement (le trigger SQL l'exclut à l'adhésion), mais un membre déjà `pending` qui **devient** propriétaire n'est pas libéré de `guild_screening_pending`. Résultat : le propriétaire est verrouillé hors de son propre serveur.
- **Cause racine :** le transfert de propriété ne purge pas l'entrée `guild_screening_pending` du nouveau propriétaire (et `require_screened` ne fait pas d'exception pour le propriétaire courant).
- **Piste de correction :** dans `guilds::transfer`, supprimer le nouveau propriétaire de `guild_screening_pending` dans la même transaction ; **ou** faire court-circuiter `require_screened`/`require_participation` quand `user_id == guild.owner_id`. Ajouter un test e2e couvrant « transfert vers un membre pending ».

### [BUG-002] `delete_account` ne purge pas l'entrée mémoire `AfkBook` (suspecté)
- **Gravité : Mineur**
- **Domaine & Jalon : Suppression de compte / structures en mémoire (J34/J40)**
- **Localisation : `crates/rcord-server/src/api/account.rs:122` (`delete_account`) et `crates/rcord-db/src/repos/instance.rs:666` ; `AfkBook` = `Mutex<HashMap<UserId, AfkStatus>>` (`echo.rs:26`)**
- **Statut : confirmé statiquement, PAS confirmé dynamiquement** (audit interrompu avant le test).
- **Observé vs attendu :** `delete_account` appelle bien `voice_state::leave`, `announce_revocation`, `applications::remove_owned`, et supprime `user_afk` en base — mais **n'appelle jamais `state.afk.remove(user.id)`**. L'entrée AFK en mémoire peut donc survivre à la suppression du compte (fuite mémoire mineure + statut AFK fantôme jusqu'au prochain `replace_all`/redémarrage).
- **Piste de correction :** ajouter `state.afk.remove(user.id);` dans `delete_account` (à côté de `voice_state::leave`). À confirmer par un test : set AFK → delete account → vérifier `state.afk.contains(id) == false`.
- **À vérifier aussi (non testé, même famille) :** autres registres en mémoire potentiellement non purgés à la suppression de compte (registre d'interactions, invitations vocales, aperçus de flux). L'audit n'a pas pu aller jusque-là.

## Zones VÉRIFIÉES conformes (aucun bug trouvé)

Base de données / cascades :
- Suppression douce message (`soft_delete`) : appelle bien `polls::discard`, `chat::discard`, `bookmarks::discard`, `reminders::discard`, `forget_mentions`, détache les pièces jointes — conforme.
- Purge des éphémères (`ephemeral.rs`) : vide le contenu, conforme.
- Triggers FTS `dm_messages_fts` : conditionnés sur `ciphertext IS NULL` → une conversation chiffrée n'est jamais indexée en clair. Conforme.
- Suppression de salon : supprime les messages avant le salon (déclencheurs FTS). Conforme.
- Modèles JSON : salons temporaires exclus du snapshot (`is_temporary()`), plafonds 500 salons / 249 rôles appliqués.

Permissions & participation :
- `require_participation` (timeout 40035 + règlement 40079) couvre messages, édition, réactions, sondages, uploads, voix, forums, annonces, interactions, statut vocal, saisie (`typing`).
- Exclusion temporaire (timeout) : déconnecte de la voix (`leave_guild_member`), bloque message/forum/fil. Confirmé dynamiquement.
- Overwrite de permission sur un membre en salon temporaire : éjecte bien de la voix (VIEW/CONNECT deny). Confirmé.

Temps réel / voix (avec vrai SFU) :
- Chuchotement : `VOICE_WHISPER_UPDATE` et `VOICE_SPEAKING` strictement limités aux cibles ; départ d'une cible ne bascule pas en parole vers tous ; panne SFU → 503. Confirmé.
- Salon Conférence (Stage) : auditeur muet (40070 sur stream/caméra/whisper/priorité), soundboard refusé, pas de parole via op13, promotion après lever de main. Confirmé.
- Voix prioritaire / replay : retombent à la perte de rôle, à l'édition de rôle, au mute serveur, au déplacement. Confirmé.
- Salons « Rejoindre pour créer » : unicité par membre, droits propriétaire limités (nom + limite), suppression dès que vide (CHANNEL_DELETE), balayage ≈30 s après redémarrage. Confirmé.
- Gateway : reprise `Resume` filtrée (pas de rejeu de messages d'un salon perdu l'accès), fuzz de 20 trames malformées (op 3/4/6/12/13/14, JSON invalide) → **0 panic, /health 200**.

Auth / sessions :
- Rotation refresh : rejeu d'un token consommé → révoque toute la famille (WS fermés, 401) ; course de 2 refresh parallèles → 1 seul gagne ; `user_id` incohérent → 40067 et efface uniquement le cookie de ce compte ; 429 ne touche pas le cookie. Conforme.

Bots / forums / automatisations :
- Bot : plafond 2 sessions WS (4014 à la 3e), contenu masqué hors mention (MESSAGE_CONTENT), reset token coupe le gateway (op 9), rate-limit REST 20/10 s. Conforme.
- Forums : tags modérateurs refusés aux membres (403), envoi direct refusé (400), AutoMod filtre titre à la création ET à l'édition (via route forum ET route threads), verrouillage 40036, réouverture, archivage. Conforme.
- Automatisations : anti-boucle structurel (ignore `author_bot`, `app`, messages de fil). Conforme.

Rust / fiabilité :
- Audit `unwrap()/expect()/panic!` hors tests : seulement 2 `expect()` justifiés (`totp.rs` HMAC, `vault.rs` HKDF) — pas de panic applicatif atteignable.
- Contention SQLite WAL (slowmode, invitation à usage unique concurrente, édition+suppression simultanées) : aucun `database is locked`, aucun message ressuscité, FTS cohérent.
- Cas limites UTF-8 (4000/4001 caractères, emoji famille, octet nul, RTL, combinants) : bornes respectées, 0 panic.

## Récapitulatif
| | |
|---|---|
| Bugs confirmés | 1 majeur (BUG-001) |
| Bugs suspectés (non confirmés) | 1 mineur (BUG-002) |
| Domaines vérifiés conformes | DB/cascades, permissions, voix/SFU, gateway, auth, bots, forums, automatisations, fiabilité Rust |
| Tests Rust | 957 passés / 0 échec |
| **Non audité (audit interrompu, crédit épuisé)** | registres mémoire restants (interactions, invitations vocales, aperçus), Watch Together / Tableau blanc, flux GitHub/RSS + Web Push, profils & multi-comptes (J36) en profondeur, replay vocal 30 s, relais WebSocket & sonde UDP, Chat v2 transfert complet, rappels/messages silencieux |

> ⚠️ Cet audit est **partiel**. ~60 % du périmètre QA a été couvert avant l'arrêt. Les domaines listés en dernière ligne restent à auditer.
