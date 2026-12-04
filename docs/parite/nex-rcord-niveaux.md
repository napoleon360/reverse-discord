# Fiche de parité : Nex, niveaux et XP (J51b-1)

Fiche du jalon J51b-1 (4 décembre 2026), écrite avant le code puis marquée ligne par ligne à la fin du jalon. Nex (`bots/nex-rcord/`) est le robot communautaire francophone de rcord.

Discord n’a pas de système de niveaux natif : ses guides de modération décrivent des systèmes d’XP tenus par des robots (MEE6, Arcane, AmariBot, Tatsu…). La référence fonctionnelle est donc ce guide officiel et l’usage des robots du marché, MEE6 en tête. Les fonctions voisines de Discord (rôle « Server Booster », couleur affichée d’un membre, salon AFK, messages éphémères, pièces jointes, messages privés de robots) sont reprises de sa documentation officielle.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (4 décembre 2026)

- Discord Moderator Academy, « Using XP Systems ». Points retenus :
  - XP par message avec un délai, XP vocale au temps passé ;
  - récompenses de rôles à des niveaux atteignables, annonces désactivables, classement des 10 premiers ;
  - XP coupée par salon, rôle « No XP », ajout et retrait manuels, remise à zéro des membres partis ;
  - risques : spam, rôles en surnombre, échanges forcés pour gagner de l’XP.

  https://discord.com/moderation/360058645954-323-using-xp-systems
- MEE6, « How To Set Up Levels Plugin ». Points retenus :
  - 15 à 25 XP par message, une fois par minute ;
  - annonces « Disabled », « Current Channel », « Private Message » ou « Custom Channel », avec `{player}` et `{level}` ;
  - récompenses « Stack Previous Rewards » ou « Remove Previous Rewards », retrait possible à la rétrogradation ;
  - carte `/rank` à fond personnalisable, salons et rôles sans XP, `/give-xp`.

  https://help.mee6.xyz/en/articles/616234-how-to-set-up-levels-plugin
- Server Boosting FAQ : le rôle « Server Booster » est posé automatiquement aux membres qui boostent ; il ne peut être ni supprimé ni attribué à la main. https://support.discord.com/hc/en-us/articles/360028038352-Server-Boosting-FAQ
- Discord Roles and Permissions : la couleur affichée d’un membre est celle de son rôle le plus haut ; un rôle sans couleur est ignoré. https://support.discord.com/hc/en-us/articles/214836687-Discord-Roles-and-Permissions
- Guild Resource : `afk_channel_id`, et `afk_timeout` de 60 à 3 600 s. https://docs.discord.com/developers/resources/guild
- Comparatif tiers des robots de niveaux (MEE6 : 15 à 25 XP par message, une minute de délai), consulté pour les valeurs par défaut : https://peakbot.pro/blog/how-to-level-up-on-discord
- Protocole rcord consulté pour les équivalents natifs :
  - `VOICE_STATE_UPDATE` (`self_mute`, `self_deaf`, `server_mute`, `server_deaf`, `suppress`, `stage_role`, `bot`) et `READY.voice_states`, sous l’intent `GUILD_VOICE_STATES` (`docs/protocol/gateway.md`) ;
  - dans `docs/protocol/rest-api.md` : réponse éphémère avec fichier refusée en `40111`, MP de robot en texte seul, menus contextuels de message avec message résolu, pièces jointes en liens signés ;
  - attribution de rôle soumise à `MANAGE_GUILD` et aux permissions du rôle (`crates/rcord-server/src/api/roles.rs`).
- Fiches du dépôt : `docs/parite/nex-rcord-socle-moderation.md` (J51a-1), `docs/parite/nex-rcord-presentation.md` (J51a-ui) et `docs/parite/nex-rcord-securite-accueil.md` (J51a-2).

## 1. Points d’entrée

- [x] Commandes `/xp rang` (votre carte ou celle d’un autre membre), `/xp classement` et `/xp fond`, ouvertes à tous. **identique** (`/rank` et `/leaderboard` de MEE6).
- [x] Commandes d’administration `/xp add`, `/xp set`, `/xp reset`, `/xp transfer`, `/xp config …` et `/xp recompenses …`, réservées à « Gérer le serveur ». **identique**.
- [x] Rubriques de `/config voir`, modifiables sur place. **adapté à rcord** : quatre rubriques (« Niveaux », « Multiplicateurs XP », « Récompenses de niveau », « Annonces et classement »), car le classement automatique se règle avec les annonces ; MEE6 règle tout dans son tableau de bord web, Nex dans rcord même.
- [x] Catégorie « Niveaux » du centre d’aide `/help`, avec la fiche de chaque commande. **identique** (même mécanisme que les autres catégories).
- [x] Menu contextuel de message « Fond de carte XP ». **adapté à rcord** : les commandes slash de rcord n’ont pas d’option « pièce jointe ». Une image envoyée sur rcord passe donc par un clic droit sur votre propre message (**Applications › Fond de carte XP**), dont le message résolu porte la pièce jointe.
- [x] Aucune commande à préfixe (`NoPrefixSyntax`). **identique** (Discord n’en a pas non plus).
- [x] Textes en français (vouvoiement) et en anglais, mêmes clés. **identique** : 1 386 clés de chaque côté, parité vérifiée par `tests/test_i18n.py`.

## 2. Gain d’XP par les messages

- [x] XP gagnée par message, tirée entre un minimum et un maximum (15 à 25 par défaut, de 1 à 1 000). **identique**.
- [x] Délai par membre entre deux gains : 60 s par défaut, réglable de 5 s à 1 h. Les messages du délai ne rapportent rien. **identique**.
- [x] Messages de robots, de webhooks et d’automatisations ignorés, comme les messages privés. **identique**.
- [x] Message bloqué par l’AutoMod de Nex : aucune XP. **identique** : l’étape XP de la chaîne `on_message` passe après les filtres (vérifié contre un vrai serveur).
- [x] Salons, catégories et rôles exclus de l’XP (le rôle « No XP » du guide Discord). **identique**.
- [x] Système désactivé par défaut, activé par un administrateur. **identique**.
- [x] Nombre de messages compté pour les statistiques et le classement « messages ». **identique**.

## 3. XP vocale

- [x] XP gagnée par minute passée dans un salon vocal (10 par minute par défaut). **identique**.
- [x] Anti-AFK. **identique**. L’XP n’est donnée que si au moins deux humains actifs sont dans le salon, et seulement aux membres actifs ; un membre actif n’est ni muet, ni sourd, ni coupé par un modérateur, ni réduit au silence, ni auditeur de scène.
- [x] Minutes vocales comptées pour les statistiques, même sans XP. **identique**.
- [x] Robots jamais comptés. **identique** (`bot: true` dans les états vocaux de rcord).
- [x] Salon AFK du serveur sans XP. **adapté à rcord** : rcord n’a pas de salon AFK, mais un salon exclu de l’XP en tient lieu, et l’anti-AFK ignore déjà les membres muets ou seuls.
- [x] Comptage par minute. **adapté à rcord** : Nex relève les salons vocaux toutes les 60 s, à partir du cache du gateway. La première minute d’un membre n’est créditée qu’au relevé suivant, et un écart est plafonné à 2 min après une coupure.

## 4. Formules de niveau

- [x] Formule linéaire : passer au niveau suivant coûte `(niveau + 1) × base` XP (base 300 par défaut, au moins 10). **identique** (courbe de type MEE6, en plus simple).
- [x] Formule exponentielle douce : `base × facteur^niveau`, avec un facteur de 1,00 à 2,00. **identique**.
- [x] Aperçu avant changement, puis confirmation et recalcul des niveaux et des récompenses à partir de l’XP totale. **identique** : le tableau des paliers avant et après, et le nombre de membres dont le niveau change, sont affichés avant la confirmation.
- [x] Niveau maximal et XP maximale bornés (niveau 1 000, 10^12 XP). **identique**.

## 5. Multiplicateurs et exclusions

- [x] Multiplicateurs de rôles : le meilleur des rôles du membre s’applique. **identique**.
- [x] Multiplicateurs de salons, ou à défaut de leur catégorie, multipliés par celui du rôle. **identique**.
- [x] Mot-clé `booster`. **adapté à rcord** : rcord n’a pas de boost de serveur. `booster` désigne donc le rôle choisi par l’administrateur (`booster:` ou le menu de la rubrique) ; sans rôle choisi, la saisie est refusée.
- [x] Saisie tolérante (`<@&123>:1.5`, `<#456>:0,5`, virgule ou point décimal), valeurs aberrantes refusées. **identique** : de 0,1 à 5, 25 entrées au plus, cible inconnue nommée.
- [x] Listes de salons, catégories et rôles exclus. **identique** : 25 de chaque au plus.

## 6. Récompenses de niveau

- [x] Rôle attribué à un niveau donné. **identique** (vérifié contre un vrai serveur).
- [x] Mode « cumuler » (tous les paliers atteints) ou « remplacer » (seul le plus haut est gardé). **identique**.
- [x] Resynchronisation quand le niveau baisse. **identique** : rétrogradation, `/xp set`, `/xp reset`, `/xp transfer` et changement de formule ; le retrait par `/xp set` est vérifié contre un vrai serveur. Les grands lots passent en arrière-plan, 10 changements toutes les 15 s.
- [x] Rôle refusé dès la configuration s’il porte une permission sensible, s’il est placé au-dessus de Nex ou si Nex n’en a pas toutes les permissions. **adapté à rcord** : c’est la règle de J51a-2, car rcord n’autorise un robot à attribuer un rôle que s’il détient « Gérer le serveur » et toutes les permissions de ce rôle.

## 7. Annonces de passage de niveau

- [x] Annonces désactivées, dans le salon du message, dans un salon dédié ou en message privé. **identique** (les quatre modes de MEE6).
- [x] Texte personnalisable avec des variables (`{user}`, `{username}`, `{level}`, `{old_level}`, `{server}`, `{xp}`, `{next}`). **identique**.
- [x] Style embed avec une barre de progression. **identique**.
- [x] MP en texte seul. **adapté à rcord** : rcord n’accepte que du texte dans le MP d’un robot. Le style embed y est donc ignoré, et le nom remplace la mention.
- [x] Changements faits par un administrateur non annoncés. **adapté à rcord** : `/xp add`, `/xp set`, `/xp reset` et `/xp transfer` ne sont pas annoncés et ne comptent pas dans les classements de la semaine et du mois, pour qu’une correction ne passe pas pour une activité.

## 8. Carte de rang

- [x] Image PNG de 900 × 280 px : avatar, nom, niveau, rang, XP courante et requise, barre de progression. **identique** (vérifiée contre un vrai serveur).
- [x] Couleur du rôle le plus haut qui en a une. **identique**.
- [x] Publiée dans le salon, jamais en éphémère. **adapté à rcord** : rcord refuse un fichier dans une réponse éphémère (`40111`), là où Discord l’accepte. La carte est donc publique ; si Nex a déjà dû répondre en privé, la carte part en message public et la réponse privée est supprimée.
- [x] Statistiques d’activité sur la carte (XP totale, messages, temps vocal, XP de la semaine). **identique**.
- [x] Texte alternatif de l’image (nom, niveau, rang, progression). **identique**.

## 9. Fond de carte

- [x] Couleur `#RRGGBB`. **identique**.
- [x] Image distante par adresse HTTPS, protégée contre la SSRF (5 Mo au plus). **adapté à rcord** : seule une liste de domaines est acceptée (`NEX_XP_IMAGE_HOSTS`), en https et sur le port 443. Le nom est résolu vers une adresse publique, à laquelle Nex se connecte directement ; les redirections sont refusées. Le lien est revérifié avant chaque nouveau téléchargement. Nex étant auto-hébergé, il ne doit jamais devenir un relais vers le réseau de son hôte. Le refus du http et des domaines non autorisés est vérifié contre un vrai serveur.
- [x] Pièce jointe. **adapté à rcord** : elle passe par le menu contextuel « Fond de carte XP » sur votre propre message (vérifié contre un vrai serveur). L’image est stockée réduite à 450 × 140, puis agrandie au rendu.
- [x] Réinitialisation, y compris par un administrateur pour un fond inapproprié. **identique**.
- [x] Aperçu dans le salon avec « Appliquer » et « Fermer », effacé au bout de 10 min. **adapté à rcord** : l’aperçu est public pour la même raison que la carte (`40111`).
- [x] Cache d’images borné en mémoire (64 images), avec une expiration de 10 min. **identique**.

## 10. Classements

- [x] Classement par XP, minutes vocales ou messages. **identique**.
- [x] Période : semaine, mois ou depuis toujours. **identique** (semaine ISO et mois en UTC).
- [x] Pagination et filtres sur place, 10 membres par page. **identique** (vérifiés contre un vrai serveur).
- [x] Classement automatique tenu à jour dans un salon, au plus toutes les 5 min et seulement s’il a changé. **identique**.
- [x] Membres partis exclus du classement. **identique** : leurs données sont gardées et ils réapparaissent s’ils reviennent.

## 11. Administration

- [x] Ajout ou retrait d’XP à un membre, avec confirmation. **identique** (vérifié contre un vrai serveur).
- [x] XP ou niveau fixé, jamais négatif, avec confirmation. **identique** (vérifié contre un vrai serveur).
- [x] Remise à zéro d’un membre ou de tout le serveur, avec confirmation. **identique**.
- [x] Transfert de l’XP d’un membre à un autre, avec confirmation. **identique**.

## 12. États, limites, accessibilité

- [x] Messages explicites pour un système désactivé, un membre sans XP et un classement vide. **identique**.
- [x] Permissions manquantes, du membre ou de Nex, nommées. **identique**.
- [x] Intent `GUILD_VOICE_STATES` absent signalé par `/config diagnostic`. **identique**.
- [x] Textes de remplacement des cartes ; menus et boutons lisibles au clavier et au lecteur d’écran. **identique** : rendu par le client rcord, comme les panneaux de J51a.
- [x] Téléphone : panneaux et cartes lisibles en 390 × 844. **identique** : rendu par le client rcord, comme les panneaux de J51a. Non vérifié dans Chrome pendant ce jalon.

## 13. Interactions avec les autres fonctions

- [x] Ordre de la chaîne `on_message` : AutoMod et observateurs, puis XP. **identique** ; les commandes personnalisées viendront avec J51c.
- [x] Mentions des annonces limitées au membre annoncé. **identique** (vérifié contre un vrai serveur).
- [x] `/config effacer-donnees` efface aussi l’XP ; après le départ du serveur, les données sont gardées 30 jours comme le reste. **identique**.
- [x] Service `grant_xp` réutilisable par le consommable `conso xp` de J51b-2. **identique** : `host.levels.grant_xp(…)`.
