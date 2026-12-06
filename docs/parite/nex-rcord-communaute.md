# Fiche de parité : Nex, modules communautaires (J51c-2)

Fiche du jalon J51c-2 (5 décembre 2026), écrite avant le code puis marquée ligne par ligne à la fin du jalon. Nex (`bots/nex-rcord/`) est le robot communautaire francophone de rcord ; cette passe lui ajoute cinq modules : giveaways, événements datés, suggestions, anniversaires et vocaux temporaires.

Discord n’a nativement que les événements programmés ; les quatre autres modules viennent de robots. La référence fonctionnelle est donc la documentation officielle de Discord pour les événements et la permission des salons, et celle de robots répandus pour le reste (GiveawayBot, Suggester, Birthday Bot, TempVoice de FlaviBot). Les contrats de rcord (J50a, J50b, J51a-2) s’appliquent par-dessus.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (5 décembre 2026)

- Discord, support, « Scheduled Events » : un membre marque « Intéressé » (un second clic retire la marque), l’hôte voit qui vient, les intéressés sont prévenus quand l’événement commence, au plus 100 événements programmés par serveur. https://support.discord.com/hc/en-us/articles/4409494125719-Scheduled-Events
- Discord, développeurs, « Guild Scheduled Event » : statuts `SCHEDULED`, `ACTIVE`, `COMPLETED`, `CANCELED`, transitions permises (programmé → actif → terminé, programmé → annulé), annulation automatique d’un événement jamais démarré, 100 événements programmés ou actifs. https://docs.discord.com/developers/resources/guild-scheduled-event
- Discord, développeurs, permissions : ordre d’évaluation des surcharges, `VIEW_CHANNEL` refusé qui retire les autres droits du salon, un robot n’accorde que ce qu’il détient. https://docs.discord.com/developers/topics/permissions
- GiveawayBot (jagrosh) : `/gcreate` (assistant), `/gstart`, `/gend` (tirage immédiat), `/glist` (giveaways en cours du serveur), `/greroll` (nouveau gagnant, aussi par le menu « Apps › Reroll Giveaway ») ; bouton de participation ; 1 à 20 gagnants. https://github.com/jagrosh/giveawaybot · https://discord.bots.gg/bots/294882584201003009
- Giveaway Blob (sycer-dev) : `greroll [gagnants]` retire un nombre donné de gagnants du dernier giveaway terminé. https://github.com/sycer-dev/giveaways
- Suggester, documentation : refus avec raison facultative et MP à l’auteur, variante silencieuse qui écrit quand même à l’auteur ; commandes du staff ouvertes à « Gérer le serveur », au rôle d’administration ou au rôle du staff ; statuts approuvée, refusée, à l’étude, implémentée. https://suggester.gitbook.io/docs/v3/staff/deny · https://suggester.gitbook.io/docs/v/v3/staff/silentdeny · https://github.com/Suggester/Suggester
- SCNX, module Suggestions : salon dédié, votes par boutons, réponses du staff. https://docs.scnx.xyz/docs/custom-bot/modules/administration/suggestions/
- Birthday Bot (Scott Bucher) : salon d’annonce, message et heure d’annonce réglables, rôle d’anniversaire attribué pour la journée, fuseau horaire. https://gitbook.com/open/library/scottbucher/birthdaybot
- Birthday Bot (fiches publiques) : fuseau horaire du serveur (UTC par défaut), salon d’annonce qui doit accepter les messages du robot, `/set-channel`, `/set-birthdayrole`. https://discordbotlist.com/bots/birthday-bot-5876 · https://discord.me/birthdaybot
- PeakBot, guide des robots d’anniversaire : un membre né un 29 février se fête le 28 février ou le 1er mars les années non bissextiles, au choix du robot. https://peakbot.pro/blog/how-to-set-up-discord-birthday-bot
- FlaviBot, module TempVoice, panneau de contrôle : renommer (100 caractères, Discord limite à 2 renommages par 10 min), limite de 0 à 99 (0 = sans limite), verrouiller et masquer indépendants, transfert et réclamation du salon. https://flavibot.xyz/docs/modules/tempvoice/03-the-control-panel
- MEE6, salons temporaires : `/voice-transfer`, le propriétaire renomme et limite son salon. https://wiki.mee6.xyz/en/plugins/temporary-channels
- SimpleTempVoice : `/voice rename`, `/voice limit`, `/voice transfer`. https://discordbotlist.com/bots/simpletempvoice/commands
- Protocole rcord :
  - `docs/protocol/gateway.md` : `PRESENCE_UPDATE` n’est jamais transmis à un robot (`event_gate` de `rcord-proto`, test `admits("PRESENCE_UPDATE", Intents::all())` faux) ; `VOICE_STATE_UPDATE` relève de l’intent `GUILD_VOICE_STATES` ;
  - `docs/protocol/rest-api.md` : nom de salon de 1 à 64 caractères, `user_limit` de 0 à 99, chat texte des salons vocaux, déplacement d’un membre par `PATCH /guilds/{id}/voice-states/{user_id}` (`MOVE_MEMBERS` dans les deux salons, rôle plus haut que la cible), membre retiré du vocal dès qu’il perd `VIEW_CHANNEL` ou `CONNECT`, `server_mute` enregistré à l’échelle du serveur, générateur natif `is_temp_voice_generator` (« Vocal de <nom> ») ;
  - surcharges : `MANAGE_ROLES` dans le salon, bits détenus `40112`, `MANAGE_ROLES` réservé aux administrateurs `40113`, rôle au-dessus `40114` ; ordre Nex, rôle, `@everyone` de J51a-2 ;
  - attribution d’un rôle par un robot : `MANAGE_GUILD`, rôle sous son plus haut rôle, toutes les permissions du rôle détenues (J51a-2) ;
  - MP de robot en texte seul (J50a, J50b) ; plafonds : 50 commandes, 25 sous-commandes, 10 options, fenêtre REST de 20 requêtes par 10 s.
- Fiches du dépôt : `nex-rcord-presentation.md`, `nex-rcord-securite-accueil.md`, `nex-rcord-niveaux.md`, `nex-rcord-musique-tickets.md`.

## Choix notés avant le code

1. **Panneaux publics = messages du salon** à identifiants persistants (`nexp:`) : participer, répondre, voter ou piloter son vocal reste possible des semaines après, sans le jeton d’interaction de 15 min. La commande qui publie répond en éphémère.
2. **Panneaux d’administration scellés** (auteur, 15 min), comme le reste de Nex.
3. **Un fuseau horaire par serveur**, partagé par les événements et les anniversaires (`Europe/Paris` par défaut), réglé dans `/config voir`. Sans base IANA (`tzdata` absent sous Windows), seuls `UTC` et les décalages fixes `UTC+HH:MM` sont acceptés, et la rubrique le dit.
4. **Ancienneté sur le serveur** lue par `GET /guilds/{id}/members/{user_id}/joined`, ouverte aux robots par ce jalon (la route n’acceptait qu’une session de personne).
5. **`{game}`** : jusqu’à J51d-2, rcord ne transmettait aucune présence aux robots et le nom prenait toujours le repli « Discussion ». Depuis J51e, le bot officiel lit le jeu qu’un membre partage sur les serveurs (`GET /guilds/{id}/members/{user_id}/activities`) ; un Nex installé comme application ordinaire garde le repli.
6. **Verrouiller et Masquer** accordent d’abord `CONNECT` (et `VIEW_CHANNEL` pour Masquer) aux membres déjà présents : rcord retire du vocal un membre qui perd ces droits, Discord non.
7. **Tout MP de Nex reste en texte seul** (promotion de liste d’attente, rappels, statut de suggestion).

## 1. Giveaways : points d’entrée et options

- [x] `/giveaway creer` (prix, durée, 1 à 50 gagnants, salon, conditions), assistant avant publication. — **identique**
- [x] `/giveaway modifier` : prix, fin, nombre de gagnants, conditions et bonus d’un giveaway en cours. — **identique**
- [x] `/giveaway end` : tirage immédiat. — **identique**
- [x] `/giveaway list` : giveaways du serveur, paginés. — **identique**
- [x] `/giveaway reroll` : nouveaux gagnants, nombre au choix, sans reprendre un gagnant précédent. — **identique**
- [ ] Menu « Apps › Reroll Giveaway » sur le message. — **non fait** : le jalon ne demande que la sous-commande `/giveaway reroll`, qui couvre le besoin avec l’autocomplétion ; un menu de message sortirait de son périmètre (repris en section 11)
- [x] Rubrique « Giveaways » de `/config voir` et catégorie « Communauté » de `/help`. — **adapté à rcord** : Nex se règle par panneaux dans `/config voir` (J51a-1), pas par commandes de réglage

## 2. Giveaways : comportement

- [x] Panneau public avec boutons persistants « Participer » et « Quitter », compteur des participants. — **adapté à rcord** : deux boutons « Participer » et « Quitter » exigés par le jalon, au lieu du bouton bascule de GiveawayBot
- [x] Compteur édité au plus toutes les 10 s. — **identique**
- [x] Conditions cumulables : niveau XP, temps vocal, messages (tables de J51b-1), ancienneté en jours, rôle requis ; refus qui liste ce qui manque. — **identique**
- [x] Bonus de chances pondérés par rôle (tickets), tirage pondéré sans doublon. — **identique**
- [x] Poids des participants figés au tirage et repris par le reroll. — **identique**
- [x] Tirage automatique à l’échéance, y compris après un redémarrage. — **identique**
- [x] Message du giveaway supprimé : tirage quand même, résultats publiés dans un nouveau message. — **identique**
- [x] Annonce des gagnants avec mention des seuls gagnants. — **identique**
- [x] Participants partis du serveur ou privés du rôle requis écartés au tirage. — **identique**
- [x] Aucun participant : giveaway terminé sans gagnant, annoncé. — **identique**

## 3. Giveaways : permissions et limites

- [x] Création, modification, fin et reroll réservés à « Gérer le serveur » ou au rôle des giveaways réglé dans `/config voir`. — **identique**
- [x] Participation ouverte à tout membre qui voit le salon. — **identique**
- [x] 1 à 50 gagnants ; durée de 1 min à 60 jours ; 25 giveaways en cours par serveur. — **adapté à rcord** : bornes propres à Nex (1 à 50 gagnants, 1 min à 60 jours, 25 en cours), aucune limite liée à un abonnement
- [x] Robots exclus de la participation. — **identique**

## 4. Événements datés : points d’entrée

- [x] `/evenement creer` (titre, date `JJ/MM/AAAA HH:MM` dans le fuseau du serveur, description, places, salon, lieu). — **adapté à rcord** : date saisie en texte `JJ/MM/AAAA HH:MM` dans le fuseau du serveur, faute de sélecteur de date dans les options slash de rcord
- [x] `/evenement liste` : événements à venir, paginés. — **identique**
- [x] `/evenement annuler` avec raison. — **identique**
- [x] Rubrique « Événements » de `/config voir` (fuseau horaire, rôle des organisateurs). — **adapté à rcord** : un fuseau par serveur : Discord affiche l’heure locale de chacun, un robot ne connaît pas le fuseau de ses membres

## 5. Événements datés : comportement

- [x] Panneau public avec boutons persistants « Présent », « Peut-être », « Absent » ; un second clic retire la réponse. — **adapté à rcord** : trois réponses demandées par le jalon au lieu du seul « Intéressé » de Discord ; le second clic retire la réponse comme sur Discord
- [x] Limite de places, liste d’attente ordonnée, promotion automatique quand une place se libère, MP texte seul au promu. — **adapté à rcord** : places limitées et liste d’attente viennent des robots d’événements, Discord n’en a pas ; MP texte seul (J50a)
- [x] Rappels en MP texte seul 1 h et 10 min avant, sans doublon après un redémarrage. — **adapté à rcord** : rappels en MP texte seul 1 h et 10 min avant, là où Discord prévient au démarrage
- [x] Statuts : programmé, commencé (réponses closes), annulé ; transitions de Discord. — **adapté à rcord** : programmé, commencé (réponses closes) et annulé ; ni statut « terminé » ni heure de fin, un événement Nex n’a qu’une heure de début
- [x] Annulation : panneau marqué, présents et liste d’attente prévenus en MP texte seul. — **adapté à rcord** : annonce et MP texte seul aux présents et à la liste d’attente
- [x] Date passée, date impossible ou heure sautée par le changement d’heure refusées. — **identique**
- [x] Fuseau `zoneinfo` ; repli sans base IANA documenté. — **adapté à rcord** : `zoneinfo` ; sans base IANA (Python Windows sans `tzdata`), seuls `UTC` et `UTC±HH:MM` sont acceptés et la rubrique le dit

## 6. Événements datés : permissions et limites

- [x] Création réservée à « Gérer le serveur », « Gérer les salons » ou au rôle des organisateurs ; annulation à l’organisateur ou à « Gérer le serveur ». — **adapté à rcord** : rcord n’a pas de permission « Gérer les événements » : « Gérer le serveur », « Gérer les salons » ou le rôle des organisateurs
- [x] 100 événements programmés par serveur ; 1 à 1 000 places ; au plus un an à l’avance. — **adapté à rcord** : 100 événements comme Discord ; places de 1 à 1 000 et un an à l’avance au plus, bornes propres à Nex

## 7. Suggestions : points d’entrée

- [x] `/suggestion creer` : fiche publiée dans le salon des suggestions. — **identique**
- [x] `/suggestion top` : classement par score, filtre par statut. — **identique**
- [x] Rubrique « Suggestions » de `/config voir` (salon, rôle du staff, MP à l’auteur). — **identique**

## 8. Suggestions : comportement

- [x] Votes ✅/❌ par boutons persistants, un vote par membre, modifiable et retirable, compteurs sur les boutons. — **identique**
- [x] Bouton Staff : contrôle éphémère des statuts « En attente », « En étude », « Acceptée », « Refusée », « Implémentée », avec raison. — **identique**
- [x] MP texte seul à l’auteur à chaque changement de statut (désactivable). — **identique**
- [x] Fiche mise à jour (statut, raison, couleur) sans jeton d’interaction. — **identique**

## 9. Suggestions : permissions et limites

- [x] Statut réservé à « Gérer le serveur », « Gérer les messages » ou au rôle du staff. — **identique**
- [x] Texte de 10 à 1 000 caractères ; une suggestion par minute et par membre. — **adapté à rcord** : bornes propres à Nex (10 à 1 000 caractères, une suggestion par minute)

## 10. Anniversaires : points d’entrée

- [x] `/birthday menu` : sa date (`JJ/MM` ou `JJ/MM/AAAA`), la retirer. — **identique**
- [x] `/birthday liste` : 10 par page, prochains anniversaires d’abord. — **identique**
- [x] Rubrique « Anniversaires » de `/config voir` : salon, heure et rôle. — **identique**
- [x] Message d’annonce réglable dans la rubrique. — **identique** depuis J51e : modèle avec `{user}` et `{age}`, mentions neutralisées, filtre AutoMod (`docs/parite/j51e-mise-a-niveau-nex.md`, C1)

## 11. Anniversaires : comportement

- [x] Dates validées (31/04 et 30/02 refusés), année facultative et plausible. — **identique**
- [x] 29 février fêté le 28 les années non bissextiles. — **identique**
- [x] Annonce à l’heure réglée dans le fuseau du serveur, rattrapage le jour même après un arrêt, jamais deux fois. — **identique**
- [x] Rôle d’anniversaire attribué puis retiré le lendemain, même si la configuration a changé entre-temps. — **identique**
- [x] Rôle validé dès la configuration par la règle de J51a-2, revérifié à l’attribution. — **adapté à rcord** : rôle validé dès la configuration par la règle de J51a-2 (sous le rôle de Nex, permissions détenues), revérifié à l’attribution
- [x] Liste paginée qui écarte les membres partis et donne l’âge quand l’année est connue. — **identique**

## 12. Vocaux temporaires : points d’entrée

- [x] Salons hub réglés dans `/config voir` : rejoindre un hub crée un salon vocal et y place le membre. — **adapté à rcord** : un générateur natif de rcord (`is_temp_voice_generator`) est refusé comme hub, pour ne pas créer deux salons par arrivée
- [x] Panneau `VoiceControlView` publié dans le salon : Verrouiller, Masquer, Limite, Renommer, Mute All, Transférer. — **identique**
- [x] Rubrique « Vocaux temporaires » de `/config voir` (hubs, modèle de nom, limite, salon texte privé). — **identique**

## 13. Vocaux temporaires : comportement

- [x] Modèle de nom `{user}` et `{game}`, `{game}` hors Spotify et activités qui ne sont pas des jeux, repli « Discussion ». — **adapté à rcord** (J51e) : aucun robot ne reçoit `PRESENCE_UPDATE` ; le bot officiel lit, à la création du salon, le jeu que le membre partage sur les serveurs (rien pour une personne invisible ou qui ne partage pas) ; un Nex non officiel garde « Discussion », et le formulaire du modèle le dit à l’enregistrement
- [x] Troncature propre du nom. — **adapté à rcord** : nom tronqué à 64 caractères, la borne des noms de salon de rcord
- [x] Salon texte privé facultatif, visible des seuls membres présents, supprimé avec le vocal. — **identique**
- [x] Contrôles réservés au propriétaire (et au staff), sans écraser les autres surcharges. — **adapté à rcord** : propriétaire et « Gérer les salons » ; Verrouiller et Masquer accordent d’abord `CONNECT` et `VIEW_CHANNEL` aux présents, car rcord retire du vocal un membre qui les perd
- [x] Transfert de propriété vers un membre présent. — **identique**
- [x] Suppression du salon dès qu’il est vide ; nettoyage des salons vides ou orphelins au démarrage. — **adapté à rcord** : délai de grâce de 15 s après la création (le déplacement arrive après) et deux passages espacés de 15 s pour un salon vu vide au balayage
- [x] Un membre qui possède déjà un salon temporaire y est ramené. — **identique**

## 14. Vocaux temporaires : permissions et limites

- [x] Nex doit détenir « Gérer les salons », « Gérer les permissions », « Déplacer des membres », « Voir », « Se connecter » et « Parler » ; refus clair sinon. — **identique**
- [x] Limite de 0 à 99 ; 5 hubs par serveur. — **adapté à rcord** : limite de 0 à 99 comme Discord ; 5 hubs par serveur, borne propre à Nex
- [x] Membre que Nex ne peut pas déplacer (propriétaire, rôle trop haut) : aucun salon créé. — **adapté à rcord** : rcord impose la hiérarchie des rôles aux déplacements (Discord non) : aucun salon, MP texte seul qui l’explique (une fois par heure et par membre) et note dans la rubrique

## 15. États et interactions transverses

- [x] États vides (aucun giveaway, événement, suggestion, anniversaire), erreurs et permissions manquantes rendues par le kit. — **identique**
- [x] Données effacées avec le serveur (`/config effacer-donnees`, purge à 30 jours). — **identique**
- [x] Parité FR/EN des textes, vouvoiement. — **identique**
- [x] Aucune commande à préfixe. — **identique**
- [ ] Mobile : panneaux en boutons et menus seulement, lisibles en 390 px. — **non fait** : non vérifié ; les panneaux n’emploient que des boutons et des menus, rendus par l’interface de rcord, mais aucun scénario Chrome à 390 px n’a été lancé dans ce jalon (repris en section 11)

## 16. Changements du serveur rcord dans ce jalon

- [x] `GET /guilds/{id}/members/{user_id}/joined` ouverte aux robots membres (condition d’ancienneté des giveaways), mêmes contrôles qu’une personne. — **adapté à rcord** : Discord donne `joined_at` dans l’objet membre ; rcord le sert par cette route depuis J33.
- [x] `POST /interactions` accepté dans le chat d’un salon vocal ou d’une conférence (toujours refusé dans un forum), pour que le panneau de contrôle publié dans le chat du vocal temporaire réponde aux clics. — **identique** : Discord accepte les composants et commandes dans le chat texte des salons vocaux. Test `components_and_commands_work_in_the_chat_of_a_voice_channel_but_not_in_a_forum` (`e2e_j50_bot_api_v3`).

## Bilan

71 lignes : 47 identiques, 22 adaptées à rcord, 2 non faites (menu de message « Reroll Giveaway », lecture à 390 px non vérifiée), reprises en section 11 d’`ETAT_PROJET.md` ; depuis J51e, le message d’annonce des anniversaires est réglable et les dates des panneaux sont des horodatages rendus dans le fuseau du lecteur. Les deux changements serveur sont notés à part.
