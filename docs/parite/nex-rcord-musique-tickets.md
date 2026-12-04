# Fiche de parité : Nex, musique et radio, tickets (J51c-1)

Fiche du jalon J51c-1 (4 décembre 2026), écrite avant le code puis marquée ligne par ligne à la fin du jalon. Nex (`bots/nex-rcord/`) est le robot communautaire francophone de rcord.

Discord n’a ni lecteur de musique ni tickets natifs : ces fonctions viennent de robots. La référence fonctionnelle est donc la documentation de robots répandus (JMusicBot pour la musique, Tickets Bot et Ticket Tool pour les tickets), encadrée par les règles officielles de Discord (permissions des salons, voix des robots, interactions). Les contraintes du protocole de rcord (J50a, J50b) s’appliquent par-dessus.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (4 décembre 2026)

- Discord, permissions (développeurs) : ordre d’évaluation des surcharges (`@everyone` refus puis autorisations, rôles, membre), `VIEW_CHANNEL` refusé qui retire implicitement les autres droits du salon, `ADMINISTRATOR` qui passe outre les surcharges, salon « synchronisé » avec sa catégorie, un robot n’accorde que les permissions qu’il détient. https://docs.discord.com/developers/topics/permissions
- Discord, support, « Paramètres des permissions des salons » : ajouter un rôle ou un membre aux permissions d’un salon puis régler ses droits. https://support.discord.com/hc/en-us/articles/206029707
- Discord, connexions vocales (développeurs) : connexion vocale distincte du gateway, audio Opus ; les bibliothèques attendent des trames de 20 ms. https://docs.discord.com/developers/topics/voice-connections
- JMusicBot, liste des commandes et configuration. Points retenus :
  - rôle DJ réglé par un administrateur (`setdj`, `setdj none`) ; les administrateurs ont d’office les commandes DJ ;
  - `skip` : passe directement le titre de son auteur, sinon compte un vote ; environ 55 à 60 % des auditeurs actifs ; `forceskip` réservé aux DJ ;
  - `seek` en `SS`, `MM:SS`, `HH:MM:SS`, relatif avec `+` ou `-` ;
  - `remove` : ses propres titres seulement, sauf administrateur ou DJ ; `movetrack <de> <vers>` ;
  - `volume` de 0 à 150, 100 conseillé ; `queue` paginée ;
  - playlists nommées (`playlist make`, `append`, `delete`, `play playlist`) ;
  - `alonetimeuntilstop` : départ après un temps seul dans le salon (désactivé par défaut) ; `stayinchannel` : rester après la fin de la file.

  https://jmusicbot.com/commands · https://jmusicbot.com/config/ · https://github.com/jagrosh/MusicBot/wiki/Full-Command-Reference
- Tickets Bot, documentation. Points retenus :
  - panneaux (titre « Open a ticket », bouton « Open Ticket ») ; nom de salon `ticket-%id%` ; au plus 10 tickets ouverts par membre (0 = sans limite par défaut) ;
  - une catégorie Discord tient 50 salons ;
  - formulaires de 5 champs au plus, libellé de 45 caractères au plus, réponse jusqu’à 4 000 caractères ;
  - prise en charge (`/claim`, `/unclaim`, `/transfer`), administrateurs toujours autorisés ;
  - fermeture avec raison, demande de fermeture acceptée ou refusée par le membre ;
  - transcript gardé à la fermeture, lien envoyé au membre en MP ;
  - statistiques : temps moyen de première réponse, par membre du staff, tickets par panneau.

  https://docs.tickets.bot/dashboard/ticket-panels · https://docs.tickets.bot/dashboard/forms · https://docs.tickets.bot/dashboard/settings/claiming-tickets · https://docs.tickets.bot/dashboard/transcripts · https://docs.tickets.bot/features/close-requests · https://docs.tickets.bot/dashboard/analytics
- Ticket Tool : `/claim`, `/close` avec raison, `/reopen`, `/delete`, `/transcript`. https://docs.tickettool.xyz/general/commands
- Protocole rcord :
  - `docs/protocol/voice.md` : voix des robots par paquets Opus de 20 ms, 50 par seconde, rafale de 10, connexion fermée après 250 refus en 10 s ; un siège vocal par robot **et par serveur** (J50a) ;
  - `docs/protocol/rest-api.md` : création de salon (`MANAGE_CHANNELS`), surcharges (`MANAGE_ROLES` dans le salon, bits détenus `40112`, `MANAGE_ROLES` réservé aux administrateurs `40113`, rôle au-dessus `40114`) ; fenêtre de 5 champs au plus ; MP de robot en texte seul et sans réponse possible (`40048`) ; réponse éphémère sans fichier (`40111`) ; un HTML envoyé devient du texte servi en téléchargement ;
  - plafonds : 50 commandes, 25 sous-commandes, 10 options, fenêtre REST de 20 requêtes par 10 s, 10 interactions par 10 s et par personne.
- Fiches du dépôt : `nex-rcord-socle-moderation.md`, `nex-rcord-presentation.md`, `nex-rcord-securite-accueil.md`, `nex-rcord-niveaux.md`, `nex-rcord-economie-casino.md`.

## Choix notés avant le code

1. **Volume par ffmpeg seulement.** Un robot rcord pousse de l’Opus déjà encodé, sans champ de gain : changer le volume demande de décoder et réencoder. Sans ffmpeg, le volume est enregistré et affiché, 0 % joue du silence, 50 % joue la source telle quelle, et les autres valeurs ne s’appliquent qu’avec ffmpeg, ce que le lecteur, la commande et `/config diagnostic` disent. 50 % est le niveau de la source ; 100 % double l’amplitude (+6 dB) avec un limiteur, 200 % la quadruple.
2. **Nex lit lui-même les flux HTTPS** (adresse publique vérifiée, TLS vérifié, aucune redirection) et ne passe jamais une adresse à ffmpeg, qui ne reçoit que des octets.
3. Les playlists et titres likés sont **propres à un membre sur un serveur** : ils suivent l’effacement des données du serveur.
4. Le lecteur est un **message public unique** par serveur, à identifiants persistants : tout membre du salon vocal peut s’en servir, sans expiration de 15 min.
5. Un ticket est un **vrai salon** `ticket-0042` créé par Nex, rendu privé par surcharges dans l’ordre de J51a-2 (Nex, staff, auteur, `@everyone` en dernier) ; les réponses du formulaire ne sont postées qu’une fois le salon privé.
6. Le salon d’un ticket fermé est supprimé **10 minutes** après la fermeture, **seulement après la livraison du transcript** dans le salon des journaux.

## 1. Musique : points d’entrée

- [x] Groupe slash `/music` avec ses 17 sous-commandes, sans préfixe. **Identique.**
- [x] `/music radio` : lecteur public avec menu des stations intégrées. **Adapté à rcord** : quatre boucles synthétisées et livrées dans le dépôt (aucune radio commerciale, aucun droit à céder, aucune dépendance à un service tiers) ; un lien HTTPS en Ogg Opus reste possible avec `/music play`.
- [x] Contrôles du lecteur par boutons et menus (pause, passer, arrêter, j’aime, file, déplacement de 10 s, volume, filtre, quitter). **Identique.**
- [x] Rubrique « Musique » de `/config voir`, modifiable sur place. **Adapté à rcord** : les robots de référence passent par un tableau de bord web ; Nex est auto-hébergé, sans site public, et tout se règle dans rcord.
- [x] Catégorie « Musique » du centre d’aide `/help`. **Identique.**

## 2. Musique : fonctions

- [x] Stations intégrées en Ogg Opus, prêtes sans rien installer. **Adapté à rcord** : voir la ligne `/music radio`.
- [x] Fichiers locaux Ogg Opus (dossier de Nex), autres formats avec ffmpeg. **Identique** ; ffmpeg est facultatif (aucune dépendance obligatoire), le dossier est confiné à `NEX_MUSIC_DIR`.
- [x] Flux et liens HTTPS, protégés contre la SSRF, TLS vérifié. **Adapté à rcord** : HTTPS seulement, en Ogg Opus sans ffmpeg ; ni YouTube ni Spotify (pas d’extracteur, conditions d’utilisation, SSRF), aucune redirection suivie, adresse privée refusée.
- [x] File d’attente : ajout, affichage paginé, retrait, déplacement, vidage. **Identique.**
- [x] `skip` direct pour l’auteur du titre, le DJ ou le staff ; sinon vote à la moitié arrondie au supérieur des auditeurs humains. **Adapté à rcord** : seuil de la moitié arrondie au-dessus (1, 1, 2, 2, 3) fixé par le jalon, au lieu d’environ 55 à 60 % chez JMusicBot ; les auditeurs en sourdine ne votent pas.
- [x] `stop` et `clearqueue` directs pour l’auteur, le DJ ou le staff ; sinon vote. **Adapté à rcord** : JMusicBot les réserve aux DJ ; Nex ouvre un vote, comme pour `skip`, pour ne pas bloquer un salon sans DJ.
- [x] `seek` en `83`, `1:23`, `1:02:03`. **Identique** ; le déplacement relatif passe par les boutons ±10 s au lieu de `+10` en texte.
- [x] Pause et reprise, position exacte (horloge de lecture), vitesse du filtre comprise. **Identique.**
- [x] Volume de 0 à 200 %, 50 % par défaut, gardé après un redémarrage. **Adapté à rcord** : bornes fixées par le jalon ; un robot rcord envoie de l’Opus déjà encodé, donc le volume ne s’applique qu’avec ffmpeg (sans lui, 50 % et 0 % seulement, et Nex le dit).
- [x] Filtres `aucun`, `bassboost`, `nightcore` (1,25×) avec ffmpeg. **Adapté à rcord** : même raison que le volume.
- [x] Playlists personnelles et titres likés, avec autocomplétion. **Adapté à rcord** : propres à un membre sur un serveur, pour suivre l’effacement des données du serveur.
- [x] `join` qui déplace Nex sans couper la file ni le volume ; `leave`. **Identique.**
- [x] Départ après inactivité ou salon vide (3 min par défaut, réglable). **Adapté à rcord** : actif par défaut (désactivé chez JMusicBot) pour libérer le siège vocal du robot, fixé par le jalon.
- [x] Relance jusqu’à 3 fois après une coupure, puis arrêt propre. **Identique.**
- [x] Deux serveurs jouent en même temps des pistes différentes. **Identique** : un siège vocal par robot et par serveur, vérifié au SFU réel.

## 3. Musique : permissions et limites

- [x] Commandes du lecteur réservées aux membres du même salon vocal. **Identique.**
- [x] Rôle DJ et staff (`administrator`, `manage_guild`, `manage_channels`, `move_members`). **Identique.**
- [x] `djrole` et `idle` réservés à « Gérer le serveur ». **Identique.**
- [x] Nex doit pouvoir voir le salon, s’y connecter et y parler ; refus clair sinon. **Identique.**
- [x] Lecteur édité au plus une fois toutes les 4 s, barre de progression réelle. **Adapté à rcord** : rythme choisi pour rester sous la fenêtre REST de rcord (20 requêtes par 10 s) avec plusieurs serveurs.

## 4. Musique : états

- [x] Rien en cours, file vide, membre hors du vocal, autre salon, flux en direct (pas de déplacement), ffmpeg absent, Nex refusé en vocal, flux coupé. **Identique.**

## 5. Tickets : points d’entrée

- [x] `/ticket setup` (panneau d’administration) et `/ticket stats`. **Adapté à rcord** : panneau dans rcord au lieu d’un tableau de bord web (auto-hébergement).
- [x] Panneau public d’ouverture à boutons, ou menu au-delà de 5 catégories. **Identique.**
- [x] Rubrique « Tickets » de `/config voir` et catégorie « Tickets » de `/help`. **Identique.**

## 6. Tickets : fonctions

- [x] Catégories multiples : nom, emoji, description, rôle staff, catégorie cible. **Identique.**
- [x] Formulaire de 5 questions au plus en fenêtre. **Adapté à rcord** : 5 questions comme Discord, mais 1 000 caractères par réponse au lieu de 4 000, parce que chaque réponse est affichée dans un champ d’embed, plafonné à 1 024 caractères par rcord.
- [x] Compteur atomique par serveur, nom `ticket-0042`. **Identique.**
- [x] Un seul ticket ouvert par membre et par catégorie. **Adapté à rcord** : règle fixe du jalon, là où Tickets Bot la laisse réglable.
- [x] Salon privé : auteur, staff et Nex seulement. **Identique.**
- [x] Prise en charge et libération. **Identique.**
- [x] Temps de première réponse du staff. **Identique.**
- [x] Fermeture confirmée, avec raison facultative. **Identique.**
- [x] Transcript HTML autonome et échappé, en pièce jointe dans le salon des journaux. **Adapté à rcord** : pièce jointe dans rcord plutôt qu’un lien vers un site du robot (auto-hébergement, vie privée) ; sans script ni image distante.
- [x] Résumé en MP texte seul à l’auteur. **Adapté à rcord** : Tickets Bot envoie un lien du transcript ; un MP de robot rcord est en texte seul, et le transcript reste réservé au staff.
- [x] « Rouvrir » pendant 10 minutes, puis suppression du salon, qui survit à un redémarrage. **Adapté à rcord** : réservé au staff, car rcord refuse toute interaction d’un membre passé en lecture seule ; la suppression attend toujours la livraison du transcript.
- [x] Statistiques globales, par membre du staff, par catégorie. **Identique.**

## 7. Tickets : permissions, limites et états

- [x] `/ticket setup` réservé à « Gérer le serveur » ; `/ticket stats` au staff. **Identique.**
- [x] Nex doit avoir « Gérer les salons », « Gérer les permissions » et « Joindre des fichiers » : refus clair et `/config diagnostic`. **Identique.**
- [x] Catégorie désactivée ou supprimée, aucun salon des journaux, catégorie pleine, ticket déjà ouvert, ticket déjà fermé. **Adapté à rcord** : rcord n’a pas de plafond de 50 salons par catégorie, mais 500 salons par serveur ; au-delà, la création échoue, la place est libérée et le membre reçoit `tickets.open_failed`. Un salon de ticket supprimé à la main est rapproché et libère la place.

## 8. Interactions avec le reste de Nex

- [x] Rien n’est envoyé hors de l’`Outbox` ; mentions limitées. **Identique.**
- [x] Données des deux modules effacées avec le serveur. **Identique.**
- [x] Parité FR et EN des textes, vouvoiement. **Identique.**

Aucune ligne « non fait ».
