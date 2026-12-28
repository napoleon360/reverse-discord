# Statistiques du serveur (J65a) — fiche de référence

Référence : « Server Insights » de Discord. Fiche écrite avant le code, le 28 décembre 2026.

## Sources consultées

- [Getting to Know Your Server With Server Insights](https://discord.com/community/understanding-server-insights) : lue.
- [Using Insights to Improve Community Growth and Engagement](https://discord.com/community/using-insights-to-improve-community-growth-engagement) : lue.
- [Server Insights FAQ](https://support.discord.com/hc/en-us/articles/360032807371-Server-Insights-FAQ) : page refusée (403), connue seulement par le résumé d'une recherche. Ce qui en vient porte « non vérifié ».

## Fiche

| Chez Discord | Dans rcord | Marque |
| --- | --- | --- |
| Entrée dans les paramètres du serveur | « Statistiques », dans les paramètres du serveur | identique |
| Réservé aux serveurs « Communauté » d'au moins 500 membres (non vérifié) | Aucun minimum : un serveur de dix personnes y a droit | adapté à rcord : auto-hébergement ; le seuil « moins de 5 » protège les petits serveurs |
| Permission propre « Voir les statistiques du serveur » (non vérifié) | « Gérer le serveur » ou « Voir le journal d'audit » | adapté à rcord : pas de permission de plus à expliquer |
| Compte toujours, sans choix du serveur | Ne compte rien avant qu'un gestionnaire le demande ; arrêter efface tout | adapté à rcord : vie privée |
| Information des membres : rien trouvé dans les sources lues | « Vue d'ensemble » des paramètres du serveur dit à tout membre que le serveur compte, et combien de jours | adapté à rcord : vie privée |
| Nombre de membres et arrivées par jour | Membres, arrivées, départs, croissance nette, par jour | identique, départs en plus |
| Communicants : membres qui ont écrit ou parlé | Auteurs actifs et utilisateurs vocaux, séparés, par jour, arrondis au multiple de 5 inférieur | adapté à rcord : deux nombres, jamais une liste ; arrondis pour la vie privée |
| Visiteurs : membres qui ont ouvert un salon | Absent | non fait, exprès : il faudrait suivre ce que chacun ouvre |
| Rétention : nouveaux membres revenus entre 7 et 14 jours après leur arrivée | Part des arrivants encore membres 1 et 7 jours après leur arrivée | adapté à rcord : « encore membre » se compte sans suivre les visites |
| Activation du premier jour | Absente | non fait, exprès : il faudrait suivre ce que fait chaque nouveau membre |
| Messages et participants par salon | Messages et minutes vocales par salon, sans nombre de participants | adapté à rcord : sur un petit salon, ce nombre désigne quelqu'un |
| Minutes de parole | Heures passées en vocal | adapté à rcord : le temps de présence, pas la parole |
| Provenance des arrivées, groupes de moins de 50 personnes réunis dans « Autres » (non vérifié) | Arrivées par code d'invitation et par adresse personnalisée, « moins de 5 » sous le seuil | adapté à rcord |
| Pays, appareils des visiteurs (non vérifié) | Absent | non fait, exprès : donnée personnelle |
| Vue par jour, semaine ou mois ; plage personnalisée (non vérifié) | 7, 30 ou 90 jours | adapté à rcord |
| Données jusqu'à 120 jours en arrière (non vérifié) | De 30 à 365 jours, 180 au départ | adapté à rcord |
| Données à jour de la veille (non vérifié) | Relevées toutes les 5 minutes ; l'infobulle dit « jour en cours » | adapté à rcord |
| Export CSV par graphique (non vérifié) | Un seul fichier CSV pour toute la période | adapté à rcord |
| Entonnoir de l'écran d'accueil | Absent | non fait : hors du jalon |
| Repères de réussite (30 % de communicants) | Absent | non fait, exprès : ces repères visent de grandes communautés |
| Fuseau non précisé | Jours en UTC, dit à l'écran ; carte horaire dans le fuseau du lecteur | adapté à rcord |

## États prévus

Collecte jamais demandée, premier jour, aucune donnée sur la période, chargement, erreur, hors ligne, permission retirée pendant la lecture, jours où le serveur était arrêté, téléphone, clavier, lecteur d'écran (tableau de données).

## Interactions

Mode streamer : les codes d'invitation sont masqués. Compte protégé et salons 18+ : le salon rejoint « Autres salons ». Salon vocal temporaire : il porte le nom d'un membre, il rejoint donc « Autres salons » pour tout le monde. Robots et webhooks : jamais comptés. Conversations privées et secrètes : jamais comptées. Notifications, recherche, boîte de réception : aucun effet.
