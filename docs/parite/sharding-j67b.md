# Répartition d’un robot sur plusieurs connexions (parts) — fiche de parité (J67b)

Fonction : un gros robot ouvre plusieurs connexions au gateway ; chacune, appelée une part (« shard »), reçoit les événements de ses serveurs et d’eux seuls.

## Sources consultées

Lues le 31 décembre 2026 :

- `docs.discord.com/developers/events/gateway` : « Sharding », « Get Gateway Bot », « Session Start Limit », limites d’`IDENTIFY`, reprise.
- `docs.discord.com/developers/topics/opcodes-and-status-codes` : codes de fermeture du gateway.

Une ligne marquée « non sourcé » décrit l’usage connu de Discord sans page officielle lue pour la confirmer.

## Obtenir le nombre de parts

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 1.1 | `GET /gateway/bot`, jeton de robot exigé | `GET /api/v1/gateway/bot`, même règle ; une personne reçoit 403 | identique |
| 1.2 | `url` : adresse `wss://` complète | Chemin relatif à l’instance, `/gateway`, comme `resume_gateway_url` | adapté à rcord : le serveur ne devine pas son adresse publique, et un en-tête `Host` faux ne peut pas la changer |
| 1.3 | `shards` : nombre conseillé (un pour 1 000 serveurs ; non sourcé) | Un par tranche de 1 000 serveurs, 1 au moins, le plafond de l’instance au plus | identique |
| 1.4 | `session_start_limit` : `total`, `remaining`, `reset_after` (millisecondes), `max_concurrency` | Mêmes champs, mêmes unités | identique |
| 1.5 | La réponse ne se garde pas longtemps | `Cache-Control: no-store` | identique |

## Ouvrir une part

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 2.1 | `shard: [shard_id, num_shards]` dans `IDENTIFY` | Même champ | identique |
| 2.2 | Sans `shard` : une seule connexion reçoit tout | Même chose ; les règles d’avant J67b ne changent pas (deux connexions au plus, trois `IDENTIFY` par 30 secondes) | identique |
| 2.3 | Une valeur fausse ferme en `4010` | Ferme en `4015`, avec une phrase qui dit la règle | adapté à rcord : `4010` veut déjà dire « session en retard, reprenez » ici, et les robots existants y répondent par une reprise |
| 2.4 | Au-delà de 2 500 serveurs par part, `4011` impose les parts | Jamais imposées | adapté à rcord : une instance n’a pas ce volume |
| 2.5 | Aucun plafond publié de `num_shards` | 64 au plus, réglable par `RCORD_BOT_MAX_SHARDS` (1 à 256) | adapté à rcord : protège une petite machine |
| 2.6 | Plusieurs sessions sur la même part, ou des `num_shards` différents en même temps, sont permis et reçoivent tout en double | Une seule connexion par part, un seul `num_shards` à la fois | adapté à rcord : aucun événement n’arrive deux fois |
| 2.7 | — | Une nouvelle connexion sur la même part remplace l’ancienne, fermée en `4016` après son dernier événement ; une copie coupée du réseau pendant ce temps reçoit `4016` à son retour | adapté à rcord : suite de 2.6, et deux copies ne se chassent pas sans fin |
| 2.8 | Changer de `num_shards` se fait en doublant les connexions (non sourcé) | Refusé en `4017` tant qu’une ancienne connexion vit ; fermez-les d’abord | adapté à rcord : suite de 2.6, et une erreur de réglage ne coupe pas un robot qui marche |
| 2.9 | `max_concurrency` départs par 5 secondes, par groupe `shard_id % max_concurrency` | Même règle, `max_concurrency` de 2 | identique |
| 2.10 | Un départ trop rapide reçoit `Invalid Session` (opcode 9) | Ferme en `4013` avec `retry_after=` en secondes | adapté à rcord : règle des robots depuis J31, et l’attente est dite |
| 2.11 | 1 000 `IDENTIFY` par 24 heures, reprises non comptées | Même compte, pour les connexions qui envoient `shard` | identique |
| 2.12 | Le dépassement ferme toutes les sessions et remplace le jeton | Le départ de trop est refusé en `4013` avec `retry_after=` ; rien d’autre n’est coupé | adapté à rcord : une boucle ne casse pas les parts qui marchent |
| 2.13 | `READY` rappelle `shard` (non sourcé) | Même champ, seulement si le robot l’a envoyé | identique |
| 2.14 | `presence`, `large_threshold` et `compress` se règlent dans `IDENTIFY` | Refusés en `4015` avec une phrase quand `shard` est présent ; sans `shard`, sans effet comme avant | adapté à rcord : la présence se règle par l’opcode 3, et rien n’est ignoré en silence |
| 2.15 | — | Un compte de personne qui envoie `shard` est refusé en `4015` | adapté à rcord : les parts servent aux robots |

## Répartir les événements

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 3.1 | `shard_id = (guild_id >> 22) % num_shards` | Même formule | identique |
| 3.2 | Un événement sans `guild_id` va à la part 0 | Même règle | identique |
| 3.3 | Messages privés sur la part 0 | Même règle | identique |
| 3.4 | Interaction d’un serveur sur la part de ce serveur | Même règle | identique |
| 3.5 | Interaction d’une application personnelle dans un serveur où le robot n’est pas (non sourcé) | Part 0, même quand elle porte un `guild_id` | adapté à rcord : aucune part ne s’occupe d’un serveur que le robot n’a pas rejoint |
| 3.6 | `VOICE_STATE_UPDATE` et `VOICE_SERVER_UPDATE` sur la part du serveur | Même règle ; l’opcode 4 envoyé par une autre part est refusé par `VOICE_STATE_REFUSED` (`40203`) | adapté à rcord : le refus est dit à la connexion qui s’est trompée |
| 3.7 | `READY` ne liste que les serveurs de la part | Même règle : serveurs, salons, présences, voix et emojis de la part | identique |
| 3.8 | Serveurs d’abord « indisponibles », puis un `GUILD_CREATE` chacun | Les serveurs sont entiers dans `READY` | adapté à rcord : règle du gateway depuis J2 |
| 3.9 | Chaque part a ses intentions | Même règle | identique |
| 3.10 | Limite de 120 trames par minute et par connexion | Même limite, par part | identique |

## Vivre et reprendre

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 4.1 | Chaque part reprend sa session seule (`RESUME`) | Même règle, 120 secondes et 256 événements, dans une réserve de mémoire commune aux parts | identique |
| 4.2 | Une reprise impossible rend `Invalid Session` | Même chose (`d` à `false`) | identique |
| 4.3 | Chaque part a sa présence (non sourcé) | Une présence pour le robot entier : en ligne tant qu’une part vit, une seule annonce | adapté à rcord : personne ne voit un robot clignoter quand une part se reconnecte |
| 4.4 | Commande vers une part absente : « L’application ne répond plus » (non sourcé) | Refus immédiat `40041`, décidé pour la part concernée | adapté à rcord : règle des robots depuis J31 |
| 4.5 | — | Jeton remplacé, application supprimée ou propriétaire suspendu : toutes les parts tombent | adapté à rcord : règle des robots depuis J31, appliquée à chaque part |
| 4.6 | — | Les parts ont leurs propres places : 256 sur l’instance, 128 pour les robots d’un même propriétaire ; elles ne prennent pas celles des personnes | adapté à rcord : protège une petite instance |

## SDK

| N° | Discord (bibliothèques courantes, non sourcé) | rcord | Marque |
|---|---|---|---|
| 5.1 | Un client qui choisit et lance ses parts seul | `AutoShardedClient` | identique |
| 5.2 | Un client à qui l’on donne ses parts | `ShardedBotClient` | identique |
| 5.3 | Répartition entre plusieurs processus par la bibliothèque | Chaque processus reçoit sa liste de parts ; aucun processus n’est lancé par le SDK | adapté à rcord : aucun besoin sur une instance auto-hébergée |
