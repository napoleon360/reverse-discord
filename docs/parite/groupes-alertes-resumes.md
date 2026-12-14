# Parité Discord — Groupes inactifs, alertes « ami en ligne » et résumés de conversations (J58c)

Fiche de référence construite avant le code du jalon J58c. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `support.discord.com/hc/en-us/articles/12926016807575` (In-Channel Conversation Summaries) : lecture directe refusée (403) le 13 décembre 2026 ; vu par les extraits de recherche : résumés regroupés par sujets dans un sous-en-tête des salons texte, dépliable en extraits résumés, montrés ou masqués par tout membre avec l’icône de l’en-tête du salon ; masquables par salon dans les paramètres du salon par le propriétaire ou un administrateur qui a « Gérer le salon » ; jamais de message auquel la personne n’a pas accès (salon privé) ; disponibles dans un nombre limité de serveurs.
- `techcrunch.com/2023/03/09/discord-updates-its-bot-with-chatgpt-like-features-rolls-out-ai-generated-conversation-summaries-and-more` (lu directement) : panneau à droite qui liste les sujets abordés, messages regroupés par sujet pour rattraper une conversation, activation dans « Paramètres du serveur ».
- `notebookcheck.net` et `discord.com/blog/making-content-from-discoverable-servers-easier-to-discover` (extraits de recherche) : résumés générés par IA, « peuvent ne pas être exacts », jamais pour les salons privés, les serveurs privés ni les messages privés.
- Départ d’un groupe : aucune page d’aide officielle trouvée. Les publications de la communauté (`support.discord.com/hc/*/community/posts/4415338773271`, `1500000258742`, `360041566951`, `360032708471`, `1500001215421`) confirment qu’un départ de groupe prévient les autres membres par un message système (« X a quitté le groupe ») et demandent un départ discret. Aucune source n’atteste un outil de nettoyage groupé.
- Alertes « ami en ligne » : aucune fonction équivalente dans Discord (ni page d’aide, ni réglage) ; la partie 2 est propre à rcord.

## 1. Quitter des groupes et nettoyer les groupes inactifs

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Quitter un groupe : clic droit sur le groupe, « Quitter le groupe », confirmation | clic droit (ou appui long) sur le groupe : « Quitter le groupe » et « Quitter sans prévenir le groupe », chacun confirmé par un second clic ; « Gérer le groupe » → « Quitter le groupe » affiche la case « Partir sans prévenir le groupe » avant la confirmation | identique pour le geste ; adapté à rcord pour le départ discret |
| 1.2 | Un départ affiche « X a quitté le groupe » chez les autres | ligne système « X a quitté le groupe » dans la conversation des membres restants, en direct et après F5 ; elle ne compte ni comme non-lu notifié, ni comme activité pour le nettoyage, et n’accepte aucune action (modification, suppression, réaction, épinglage, réponse, transfert), comme un message système ; si la personne partie supprime son compte, la ligne devient « Utilisateur supprimé a quitté le groupe » | identique |
| 1.3 | Départ discret (demande de la communauté) | case « Partir sans prévenir le groupe » : aucune ligne système ; les membres voient seulement la liste des membres changer | adapté à rcord : absent de Discord |
| 1.4 | Le propriétaire qui part transmet le groupe | règle existante gardée : le membre restant au plus petit identifiant devient propriétaire, pour un départ seul comme pour un départ groupé | identique dans l’esprit (Discord désigne un autre membre) |
| 1.5 | Dernier membre qui part : le groupe disparaît | conversation, messages et fichiers supprimés, comme avant | identique |
| 1.6 | Nettoyer les groupes inactifs | Accueil, en-tête « Messages privés » : bouton « Nettoyer les groupes inactifs » ; liste des groupes sans message depuis 30, 60 ou 90 jours (nom, membres, dernière activité), cases à cocher, « Tout sélectionner », confirmation qui dit combien de groupes seront quittés et combien il en restera, case « Partir sans prévenir le groupe » | adapté à rcord : absent de Discord |
| 1.7 | Départ groupé | `POST /users/@me/groups/leave`, 100 groupes au plus, chacun dans sa propre transaction ; résultat détaillé (`left`, `failed` avec la raison) ; échecs listés dans la fenêtre avec leur raison, les groupes concernés restant cochés pour un nouvel essai | adapté à rcord |
| 1.8 | États | chargement, liste vide, erreur avec « Réessayer », hors ligne (actions désactivées), limite de débit annoncée | adapté à rcord |

## 2. Alertes « ami en ligne » (propre à rcord)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Activer par ami | clic droit sur un ami (liste d’amis, membres, MP, popout) : case « M’avertir quand cette personne se connecte » | adapté à rcord : absent de Discord |
| 2.2 | Interrupteur général | Paramètres → Notifications, section « Alertes de connexion des amis » : interrupteur « M’avertir quand un ami suivi se connecte », liste des amis suivis (« Ne plus suivre ») et liste filtrable des autres amis (« Suivre »), 100 au plus | adapté à rcord |
| 2.3 | Synchronisation | réglages gardés par le serveur, `READY.online_alerts` et `ONLINE_ALERTS_UPDATE` vers les seules sessions de la personne ; interrupteur général dans les préférences (`USER_SETTINGS_UPDATE`) | adapté à rcord |
| 2.4 | Livraison | client ouvert : notification locale (bulle dans la fenêtre si elle a le focus, notification du système sinon) ; aucun client ouvert : notification poussée | adapté à rcord |
| 2.5 | Règles de notification | Ne pas déranger, sourdine générale, mode streamer (appliqué par le client à `FRIEND_ONLINE`, et depuis J58-fix-a par le serveur à la notification poussée, voilée ou supprimée selon le réglage synchronisé) : rien ; une alerte au plus toutes les 10 minutes par ami ; reconnexion de moins de 2 minutes et premières minutes après le démarrage du serveur ignorées | adapté à rcord |
| 2.6 | Invisible | une personne Invisible ne déclenche jamais d’alerte ; passer d’Invisible à En ligne en déclenche une, comme la présence vue par les amis | adapté à rcord |
| 2.7 | Discrétion | l’ami suivi n’en sait rien : aucun événement, champ ni export ne le lui révèle | adapté à rcord |
| 2.8 | Fin de l’amitié | retrait d’ami, blocage et suppression de compte effacent le suivi | adapté à rcord |

## 3. Résumés de conversations par l’IA de l’instance

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Activation dans les paramètres du serveur | Paramètres du serveur → Vue d’ensemble : « Résumés de conversations », réservé à `MANAGE_GUILD`, grisé avec son explication si l’administrateur de l’instance n’a pas configuré l’IA | identique ; adapté à rcord pour la dépendance à l’IA de l’instance |
| 3.2 | Désactivation par salon (Gérer le salon) | paramètres du salon : interrupteur « Résumer ce salon » (actif par défaut), réservé à `MANAGE_CHANNELS` ; le couper supprime les résumés du salon | identique |
| 3.3 | Où les voir | bouton « Sujets récents » de l’en-tête d’un salon résumé, tiroir chargé à la demande | adapté à rcord : tiroir plutôt que sous-en-tête |
| 3.4 | Contenu d’un sujet | titre, résumé, période, nombre de participants et de messages, « Aller au premier message » | identique |
| 3.5 | Mention IA et signalement | « Résumé produit par l’IA de l’instance » et « Signaler un résumé inexact » ; le signalement est gardé, les modérateurs du salon le voient, trois signalements ou celui d’un modérateur retirent le résumé | adapté à rcord |
| 3.6 | Jamais de message inaccessible | lecture vérifiée à chaque appel par `VIEW_CHANNEL` (rcord n’a pas de permission séparée d’historique : `VIEW_CHANNEL` donne l’historique) | adapté à rcord |
| 3.7 | Messages privés et conversations secrètes | jamais résumés ; une conversation secrète est refusée par son code (`40142`) | identique |
| 3.8 | Fournisseur d’IA | l’IA de l’instance (réseau privé, réglée par l’administrateur), jamais un service extérieur | adapté à rcord : auto-hébergement |
| 3.9 | Rafales | tâche de fond : plus de 25 messages dans une fenêtre réglable (60 min par défaut) ; résumé une fois la rafale calmée | adapté à rcord |
| 3.10 | Messages modifiés ou supprimés | un résumé dont un message couvert change n’est plus servi : il est régénéré ou retiré ; la suppression d’un compte rend périmés les résumés qui couvrent ses messages, régénérés sous le nom anonyme, y compris un résumé écrit pendant la suppression ; un retrait n’inscrit au journal d’audit que l’identifiant et le nombre de signalements, jamais le sujet | adapté à rcord |
| 3.11 | Salons Spoiler | jamais résumés ; un spoiler `||…||` d’un autre salon est masqué avant l’envoi à l’IA | adapté à rcord |
| 3.12 | Visibilité | tout membre voit que le salon est résumé (bouton de l’en-tête, mention du tiroir) | identique |
| 3.13 | Conservation | durée réglable par l’administrateur (30 jours par défaut) | adapté à rcord |

## 4. Ajouts propres à rcord (initiative, à valider)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | « Ce que vous avez manqué » | au retour dans un salon résumé avec des messages non lus, bandeau « Ce que vous avez manqué : N sujets » qui ouvre le tiroir sur les sujets postérieurs à votre dernière lecture ; désactivable dans Paramètres → Notifications | adapté à rcord : absent de Discord |
| 4.2 | Alertes regroupées | plusieurs amis connectés en quelques secondes donnent une seule alerte (« 3 amis viennent de se connecter ») | adapté à rcord : absent de Discord |
