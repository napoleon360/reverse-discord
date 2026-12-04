# Fiche de parité : Nex, sécurité, accueil, rôles et purge au bannissement (J51a-2)

Fiche du jalon J51a-2 (3 décembre 2026), écrite avant le code puis marquée ligne par ligne à la fin du jalon. Nex (`bots/nex-rcord/`) est le robot communautaire francophone de rcord. Pour AutoMod, la protection contre les raids, le bannissement, le règlement et les messages de bienvenue, la référence est Discord lui-même ; pour le captcha, l’anti-nuke, les cartes d’accueil, les autoroles et les panneaux de rôles, que Discord n’offre pas nativement (ou seulement par l’accueil des serveurs communautaires), la référence est celle des robots du marché (DraftBot, Carl-bot, Wick, MEE6), adossée à ce que l’API permet.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (3 décembre 2026)

- AutoMod FAQ (exemptions de rôles et de salons, fils compris ; administrateurs et « Gérer le serveur » toujours exemptés ; mentions de masse jusqu’à 50 ; joker `*` en début ou fin de mot ; blocage avec avis éphémère à l’auteur ; alerte et exclusion temporaire) : https://support.discord.com/hc/en-us/articles/4421269296535-AutoMod-FAQ
- Auto Moderation (API : 20 rôles et 50 salons exemptés par règle, actions `BLOCK_MESSAGE`, `SEND_ALERT_MESSAGE`, `TIMEOUT`) : https://discord.com/developers/docs/resources/auto-moderation
- Auto Moderation in Discord : https://discord.com/safety/auto-moderation-in-discord
- How to Protect Your Server from Raids 101 (alertes de raid, captcha imposé aux arrivants pendant une heure, pause des invitations, niveaux de vérification) : https://support.discord.com/hc/en-us/articles/10989121220631-How-to-Protect-Your-Server-from-Raids-101
- Verification Levels (compte de plus de 5 minutes, membre depuis plus de 10 minutes) : https://support.discord.com/hc/en-us/articles/216679607-Verification-Levels
- Guild Resource (Create Guild Ban : `delete_message_seconds` de 0 à 604800, `delete_message_days` déprécié) : https://docs.discord.com/developers/resources/guild
- Audit Logs Resource (types d’entrées, création et suppression de salons, rôles et webhooks) : https://docs.discord.com/developers/resources/audit-log
- Permissions on Discord (bannissement : choix de l’historique de messages à supprimer, conseil de n’en supprimer aucun hors spam) : https://discord.com/community/permissions-on-discord-discord
- Rules Screening FAQ (acceptation du règlement avant de parler) : https://support.discord.com/hc/en-us/articles/1500000466882-Rules-Screening-FAQ
- Community Onboarding FAQ (questions qui attribuent des rôles, onglet « Salons et rôles ») : https://support.discord.com/hc/en-us/articles/11074987197975-Community-Onboarding-FAQ
- New Member Messages (message de bienvenue aléatoire du salon des messages système, « Gérer le serveur ») : https://support.discord.com/hc/en-us/articles/115001156852-New-Member-Messages
- Community Server Welcome Screen : https://support.discord.com/hc/en-us/articles/360043913591-Community-Server-Welcome-Screen
- Protocole rcord consulté pour les équivalents natifs : écran de règlement (`/guilds/{id}/screening`), règle AutoMod `raid` (`pause_invites`, `hold_newcomers`), `AUDIT_LOG_ENTRY_CREATE` refusé aux robots (`EventGate::Never`), attribution de rôle soumise à `MANAGE_GUILD` (`crates/rcord-server/src/api/roles.rs`).
- Fiches du dépôt : `docs/parite/nex-rcord-socle-moderation.md` (J51a-1), `docs/parite/nex-rcord-presentation.md` (J51a-ui), `docs/parite/api-bots-v3.md` (J50a) et `docs/parite/sdk-0.3.md` (J50b) ; protocole `docs/protocol/rest-api.md` et `docs/protocol/gateway.md`.

## 1. Points d’entrée

- [x] Réglages réservés à « Gérer le serveur », par commandes slash et panneaux modifiables sur place. **identique**.
- [x] Chaque fonction est une rubrique de `/config voir` et une entrée du centre d’aide `/help`. **adapté à rcord** : Discord règle AutoMod et l’accueil dans les paramètres du serveur ; Nex les règle par `/config automod`, `antiraid`, `antinuke`, `captcha`, `accueil`, `autoroles`, `reglement`, `panneaux-roles` et `role-masse`, chacune ouverte aussi depuis `/config voir`.
- [x] Aucune commande à préfixe (`NoPrefixSyntax`). **identique** (Discord n’en a pas non plus).
- [x] Textes en français (vouvoiement) et en anglais, mêmes clés. **identique** : 1 079 clés de chaque côté, parité vérifiée par `tests/test_i18n.py`.

## 2. AutoMod

- [x] Anti-spam : X messages en Y secondes par membre. **adapté à rcord** : Discord ne bloque que le contenu « suspect de spam » sans seuil réglable ; Nex suit les robots du marché, avec un seuil et une fenêtre réglables.
- [x] Anti-doublons : même texte normalisé répété. **adapté à rcord** : règle de robot du marché, absente de Discord ; la normalisation ignore la casse et les espaces, pas la ponctuation.
- [x] Mentions de masse : mentions uniques de membres et de rôles, `@everyone` et `@here` compris. **identique** (seuil jusqu’à 50).
- [x] Majuscules excessives : pourcentage de lettres capitales au-delà d’une longueur minimale. **adapté à rcord** : règle de robot du marché, absente de Discord.
- [x] Spam d’emojis : emojis Unicode (séquences comptées une fois) et personnalisés. **adapté à rcord** : règle de robot du marché, absente de Discord.
- [x] Anti-zalgo : accumulation de signes diacritiques combinants. **adapté à rcord** : règle de robot du marché, absente de Discord.
- [x] Anti-invitations : liste blanche de serveurs, serveur local autorisé, invitations Discord refusées. **adapté à rcord** : une invitation rcord est résolue par l’API pour reconnaître le serveur local ; toute invitation `discord.gg` est refusée, faute de pouvoir la vérifier.
- [x] Anti-liens : liste blanche de domaines, sous-domaines compris. **identique** (Discord le permet par mots-clés et liste d’autorisations).
- [x] Mots interdits avec joker `*` et contournements : accents, l33t, espaces et ponctuation, lettres répétées. **adapté à rcord** : Discord n’applique que le joker ; Nex ajoute les contournements demandés par le jalon (`c0nn4rd`, `c.o.n`, `cooonnard`).
- [x] Règles de contenu vérifiées aussi sur un message modifié. **identique** ; anti-spam et anti-doublons ne s’appliquent qu’aux nouveaux messages.
- [x] Actions : supprimer, supprimer et avertir, supprimer et exclure X minutes, supprimer et expulser, par le moteur de sanctions (cas numéroté, paliers, MP). **adapté à rcord** : Discord propose bloquer, alerter et exclure temporairement ; Nex ajoute l’avertissement et l’expulsion du moteur de sanctions de J51a-1, et l’alerte devient le journal.
- [x] Exemptions par règle : salons (les fils héritent du salon parent) et rôles ; modérateurs exemptés par défaut ; administrateurs et propriétaire toujours exemptés. **identique** ; une catégorie exemptée couvre aussi ses salons.
- [x] Journal par règle. **identique** (salon d’alerte de Discord, ici le journal `/config logs`, désactivable par règle).
- [x] Avis à l’auteur du message retiré. **adapté à rcord** : un robot ne peut pas envoyer de message éphémère hors d’une interaction ; Nex publie un avis qui mentionne l’auteur et s’efface après 10 s, sans avis dans un fil.
- [x] Anti-rafale : au plus une sanction par membre et par règle toutes les 30 s. **adapté à rcord** : protection propre à Nex, absente de Discord ; les messages suivants sont supprimés sans nouveau cas.
- [x] Robots, webhooks et automatisations ignorés. **identique**.
- [x] Limites : 50 salons et 20 rôles exemptés par règle ; 100 entrées par liste. **adapté à rcord** : 25 salons au lieu de 50, car le menu de sélection de salons du protocole en retient 25 par défaut ; 20 rôles et 100 entrées identiques à l’API de Discord.
- [x] Aperçu des filtres sur un texte de test (initiative). **adapté à rcord** : absent de Discord ; `/config automod tester texte:…` et le bouton « Tester un texte » du panneau AutoMod indiquent, en éphémère, la règle qui bloquerait le texte, sans rien publier ni sanctionner.

## 3. Anti-raid

- [x] Déclenchement sur X arrivées en Y secondes (défaut 10 en 5 s). **adapté à rcord** : Discord détecte les raids sans seuil réglable ; Nex suit les robots du marché.
- [x] Verrouillage des salons publics par surcharge de `@everyone`, salons privés intacts, verrou contre les déclenchements simultanés. **adapté à rcord** : Discord met en pause les invitations et les MP ; Nex retire « Envoyer des messages » à `@everyone` dans les salons textuels et forums visibles de tous. Le salon du journal et le salon de vérification restent ouverts pour que l’alerte et le captcha passent.
- [x] Déverrouillage automatique après X minutes (défaut 10), déverrouillage manuel, un `/mod lock` manuel conservé. **adapté à rcord** : protection de robot du marché ; les surcharges d’origine sont restaurées à l’identique et un salon déjà verrouillé par `/mod lock` n’est ni touché ni rouvert.
- [x] Âge minimum de compte : expulsion avec cas, ou rôle de quarantaine. **adapté à rcord** : le niveau de vérification de Discord bloque la parole des comptes de moins de 5 minutes ; Nex expulse (cas numéroté) ou met en quarantaine les comptes plus jeunes que le seuil, sans message de départ.
- [x] Alerte au journal. **identique** (salon d’alertes de Discord, ici le journal de Nex).
- [ ] Captcha imposé à tous les arrivants pendant un raid. **non fait** : hors du périmètre du jalon. Le captcha de Nex vaut pour toutes les arrivées dès qu’il est activé, et la règle AutoMod native `raid` de rcord peut retenir les arrivants (`hold_newcomers`). Repris en section 11.
- [x] Pause des invitations. **adapté à rcord** : rcord la fait déjà nativement, avec la règle AutoMod `raid` et son action `pause_invites`, réglée dans les paramètres du serveur. Nex ne la duplique pas.

## 4. Anti-nuke

- [x] Désactivé par défaut, activable par serveur. **adapté à rcord** : absent de Discord, protection de robot du marché (Wick).
- [x] Surveillance du journal d’audit : événement de gateway, sinon interrogation toutes les 10 s au plus avec reprise après le dernier identifiant vu. **adapté à rcord** : rcord n’émet pas d’événement d’audit vers les robots ; Nex interroge donc le journal toutes les 10 s, avec reprise après le dernier identifiant vu.
- [x] Suppressions ou créations massives de salons, de rôles ou de webhooks par un même membre. **adapté à rcord** : protection propre aux robots.
- [x] Retrait des rôles dangereux du membre si la hiérarchie le permet. **adapté à rcord** : protection propre aux robots. Sur rcord, un robot ne retire un rôle qu’avec « Gérer le serveur », placé au-dessus du rôle, et s’il en détient toutes les permissions. Un rôle que Nex ne peut pas retirer est listé « conservé » au journal et dans le MP, et un rôle administrateur ne se retire que si Nex est administrateur.
- [x] Journal et MP d’alerte au propriétaire en texte seul. **adapté à rcord** : MP en texte seul (contrat J50a), une seule alerte par rafale.
- [x] Membres de confiance ; Nex et le propriétaire jamais visés. **adapté à rcord** : protection propre aux robots.

## 5. Captcha à l’arrivée

- [x] Activation refusée sans salon de vérification ; message clair dans `/config`. **adapté à rcord** : Discord n’a qu’un captcha de raid géré par la plateforme ; Nex exige un salon de vérification et le prépare avec « Préparer le salon » (Nex, puis le rôle non vérifié, puis `@everyone` masqué).
- [x] Défi image PNG (caractères décalés et tournés, courbes, bruit) en pièce jointe dans le salon de vérification. **adapté à rcord** : image générée localement par le moteur PNG de J51a-1, sans service externe (auto-hébergement).
- [x] Réponse par bouton et fenêtre, ou saisie dans le salon. **adapté à rcord** : la réponse saisie est supprimée aussitôt ; seul le membre visé peut ouvrir la fenêtre.
- [x] Alternative accessible : défi textuel différent, tiré au hasard, en français ou en anglais, jamais le code de l’image ; désactivable par serveur. **adapté à rcord** : question en toutes lettres (calcul, mot d’une phrase, etc.) avec le même délai et les mêmes tentatives. Cette alternative est **plus facile à contourner par un robot que l’image** ; `/config captcha` l’écrit en clair et propose de la désactiver.
- [x] Défi valable 2 min, tentatives suivies par membre, expulsion après la dernière tentative ou l’expiration. **adapté à rcord** : l’expulsion n’annonce aucun départ.
- [x] Rôle vérifié attribué, rôle non vérifié retiré. **adapté à rcord** : le message d’accueil, le MP et les autoroles « après le captcha » attendent la vérification. Sur rcord, attribuer un rôle exige « Gérer le serveur », et `/config captcha` le signale s’il manque.
- [x] Statistiques : réussites, échecs, expulsions. **adapté à rcord** : affichées dans `/config captcha`, avec le nombre de défis en cours.
- [x] Pas de repli en MP. **adapté à rcord** : un membre ne peut pas répondre à un robot en MP (`40048`).

## 6. Accueil et départ

- [x] Message d’arrivée et de départ dans un salon, texte personnalisable : `{member}`, `{username}`, `{server}`, `{count}`, `{number}` (ordinaux FR et EN). **adapté à rcord** : Discord tire un message parmi des modèles fixes ; Nex suit les robots du marché. `{member}` est une mention à l’arrivée et le pseudo au départ.
- [x] Troncature propre à 2 000 caractères. **identique** (limite d’un message).
- [x] Modes texte, embed et carte PNG ; fond d’image distant protégé contre la SSRF, fond invalide toléré. **adapté à rcord** : le fond n’est récupéré qu’en HTTP(S) vers une adresse publique ; une image refusée ou illisible laisse le fond uni.
- [x] Aperçu (éphémère en texte et embed ; en carte, aperçu temporaire dans le salon avec « Fermer ») et test (sans rôles ni captcha). **adapté à rcord** : une réponse éphémère ne porte pas de fichier (`40111`) ; l’aperçu de carte est publié, s’efface au bout de 10 min ou par « Fermer ».
- [x] MP de bienvenue facultatif, en texte seul. **adapté à rcord** : texte seul (contrat J50a) ; une boîte de MP fermée est journalisée sans erreur.
- [x] Pas de message d’arrivée ni de départ pour un compte expulsé par l’anti-raid, un captcha échoué ou une arrivée de raid. **adapté à rcord** : choix délibéré, pour ne pas inonder le salon pendant un raid.

## 7. Autoroles

- [x] Immédiat. **adapté à rcord** : rôles d’arrivée de l’accueil de Discord, ici par Nex.
- [x] Différé de 1 min à 7 jours, persistant, annulé au départ, remplacé au retour. **adapté à rcord** : table `pending_autoroles`, reprise après un redémarrage.
- [x] Après le captcha (immédiat si le captcha est désactivé). **adapté à rcord**.
- [x] Après acceptation du règlement. **adapté à rcord** : bouton du règlement de Nex (voir section 8).
- [x] Jamais de rôle sensible, ni au réglage ni à l’attribution. **adapté à rcord** : règle des rôles sensibles de J51a-1, vérifiée aussi au moment d’attribuer.

## 8. Règlement

- [x] Texte du règlement publié dans un salon avec un bouton persistant « J’ai lu et j’accepte ». **adapté à rcord** : Discord présente le règlement dans le filtrage des membres ; Nex publie un message durable, réédité sur place à chaque republication.
- [x] Rôles attribués à l’acceptation, délai entre deux clics par membre. **adapté à rcord** : 10 s par serveur et par membre.
- [x] Acceptation avant de pouvoir parler (filtrage natif). **adapté à rcord** : rcord a son propre écran de règlement natif (`/guilds/{id}/screening`), réglé dans les paramètres du serveur. Le règlement de Nex le complète en attribuant des rôles à l’acceptation, sans bloquer la parole lui-même.

## 9. Panneaux de rôles

- [x] Constructeur avec aperçu en direct. **adapté à rcord** : l’onglet « Salons et rôles » de Discord est remplacé par des panneaux de robot du marché.
- [x] Boutons persistants à identifiant unique par message, ou menu déroulant persistant qui ne touche qu’aux rôles du panneau. **adapté à rcord** : dans le menu, choisir un rôle détenu le retire et choisir un rôle absent l’ajoute ; un panneau à choix multiple n’est pas réinitialisé par le menu.
- [x] Choix unique avec remplacement automatique, nombre maximum de rôles, rôle requis pour ajouter (retrait toujours permis). **adapté à rcord**.
- [x] Rôles sensibles refusés. **adapté à rcord** : règle de J51a-1.

## 10. Rôle de masse

- [x] Attribution ou retrait en tâche de fond, une seule tâche par serveur. **adapté à rcord** : absent de Discord, fonction de robot du marché.
- [x] Limites de débit respectées (`429`, `retry_after`), arrêt immédiat sur `403`. **adapté à rcord**.
- [x] Compte rendu final publié dans le salon. **adapté à rcord**.

## 11. Purge des messages au bannissement

- [x] Choix de la période : aucune, 1 h, 6 h, 12 h, 24 h, 3 jours, 7 jours. **identique** (Discord propose aucune, 1 h, 6 h, 12 h, 24 h, 3 jours et 7 jours).
- [x] Défaut : aucune pour un bannissement, 24 h pour un softban. **adapté à rcord** : Discord n’a pas de softban ; 24 h suit l’usage des robots du marché.
- [x] Messages plus anciens que la période conservés. **identique** : vérifié par `author_purge_keeps_messages_older_than_the_window` (`rcord-db`) et en direct.
- [x] Journal d’audit : période et nombre de messages supprimés. **identique** : `member_ban_add` porte `delete_message_seconds` et `deleted_messages` (API existante depuis J5, aucune modification serveur dans ce jalon).

## Choix délibérés

- Sur rcord, attribuer ou retirer un rôle à un membre exige « Gérer le serveur », alors que Discord demande « Gérer les rôles ». « Gérer les permissions » (`MANAGE_ROLES`) ne sert ici qu’aux surcharges de salon. Nex demande donc « Gérer le serveur » pour les autoroles, le captcha, le règlement, les panneaux, le rôle de masse, la quarantaine et l’anti-nuke, et `/config diagnostic` le vérifie. Un robot doit en outre détenir toutes les permissions d’un rôle pour l’attribuer ou le retirer : Nex refuse un tel rôle dès le réglage, avec la raison.
- Le menu d’un panneau de rôles fonctionne par bascule : on ne peut pas présélectionner les rôles d’un membre dans un message partagé.
- L’accueil d’un membre soumis au captcha est publié après sa vérification.
- 25 salons exemptés par règle au lieu de 50, à cause du menu de sélection.

## Essais réels

Aucun humain n’a encore essayé ce jalon sur un serveur : **non essayé**. Le test en direct `tests/test_live_security.py` (serveur éphémère, vrais comptes, vraie gateway) couvre AutoMod, le captcha image, le défi accessible, la carte de bienvenue, le règlement, un panneau de rôles, l’anti-raid déclenché puis levé, et le bannissement avec purge.
