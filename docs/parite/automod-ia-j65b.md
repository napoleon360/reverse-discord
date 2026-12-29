# AutoMod par l'IA de l'instance (J65b) — fiche de référence

Référence : l'AutoMod de Discord, et « AutoMod AI », une expérience limitée annoncée en mars 2023. Fiche écrite avant le code, le 29 décembre 2026.

## Sources consultées

- [Auto Moderation, documentation des développeurs](https://docs.discord.com/developers/resources/auto-moderation) : lue.
- [AutoMod FAQ](https://support.discord.com/hc/en-us/articles/4421269296535-AutoMod-FAQ) : page refusée (403), connue seulement par le résumé d'une recherche. Ce qui en vient porte « non vérifié ».
- Articles de presse de mars 2023 sur « AutoMod AI », lus par le résumé d'une recherche : « non vérifié ». Aucune page de Discord trouvée sur son état actuel.
- Ollama : [Cloud](https://docs.ollama.com/cloud), [FAQ](https://docs.ollama.com/faq), [`api/types.go`](https://github.com/ollama/ollama/blob/main/api/types.go) et `internal/modelref/modelref.go` : lus, pour reconnaître un modèle exécuté chez ollama.com.

## Fiche

| Chez Discord | Dans rcord | Marque |
| --- | --- | --- |
| Paramètres du serveur, AutoMod, « Enforce Server Rules » (non vérifié) | Paramètres du serveur, Sécurité & AutoMod, « AutoMod par l'IA de l'instance » | identique pour l'endroit |
| L'IA lit les règles affichées du serveur (non vérifié) | L'équipe écrit une consigne de 400 caractères au plus | adapté à rcord : la consigne dit exactement ce que l'IA cherche |
| Un fournisseur choisi par Discord (OpenAI, non vérifié) | Le moteur choisi par l'administrateur de l'instance, sur son réseau | adapté à rcord : auto-hébergement |
| Activation par l'équipe du serveur, arrêt à tout moment (non vérifié) | Éteint à deux niveaux : l'instance, puis chaque règle | adapté à rcord : vie privée |
| Signale à l'équipe, ne supprime pas (non vérifié) | Trois actions : alerte seule, suppression et alerte, blocage avant publication | adapté à rcord : demandé par le jalon ; l'alerte seule est proposée au départ |
| « Gérer le serveur » pour toute règle | « Gérer le serveur » | identique |
| Exclusion temporaire : `MODERATE_MEMBERS` en plus | Même droit, relu à l'exécution avec la hiérarchie des rôles | identique, hiérarchie en plus |
| Exclusion réservée aux règles de mots et de mentions | Permise aussi pour une règle par IA, jamais seule : l'équipe reçoit une alerte ou le message est bloqué | adapté à rcord |
| 20 rôles et 50 salons exemptés au plus | 50 et 50, comme les autres règles de rcord | adapté à rcord : limites déjà en place |
| Salons exemptés et salon d'alerte | Un gestionnaire qui ne voit pas un de ces salons lit « Salon hors de votre vue » ; enregistrer la règle ne l'efface pas | adapté à rcord : rien n'est dit d'un salon caché |
| Propriétaire, administrateurs et « Gérer le serveur » toujours exemptés | Pareil | identique |
| Robots et webhooks exemptés (non vérifié) | Jamais envoyés à l'IA | identique |
| Salons texte, fils, texte des salons vocaux, forums | Pareil | identique |
| Une à six règles selon le type | Trois règles par IA au plus, dans la limite de 25 règles | adapté à rcord : chaque règle est un appel de plus à une petite machine |
| Alerte dans un salon choisi | Pareil, avec la raison et la confiance de l'IA | identique, détails en plus |
| Message de refus personnalisé, 150 caractères | Absent | non fait : hors du jalon, vaut pour toutes les règles |
| Événements de passerelle pour les règles | `GUILD_AUTOMOD_UPDATE`, à l'équipe seule | adapté à rcord |
| Journal d'audit des règles | Pareil, avec la suppression par l'AutoMod et la revue « Faux positif » | identique, détails en plus |
| Information des membres : rien trouvé dans les sources lues | « Vue d'ensemble » dit à tout membre qu'une IA lit, où elle tourne et dans quels salons qu'il voit | adapté à rcord : vie privée |
| Essai d'une règle avant de l'activer : rien trouvé | « Essayer » | adapté à rcord : demandé par le jalon |
| Données envoyées à OpenAI (non vérifié) | L'écran dit « Sur la machine du serveur », « Sur le réseau privé », « Service extérieur » ou « Non vérifié » | adapté à rcord : vie privée |

## Ce qui part à l'IA, et par qui

| Voie d'écriture | Envoyé à l'IA ? | Ce qui part |
| --- | --- | --- |
| Message d'une personne dans un salon, un fil ou le texte d'un salon vocal | oui | son texte et celui de son sondage |
| Premier message d'une publication de forum | oui | titre et texte ; s'il est supprimé, la publication prend le titre « Message retiré par AutoMod », et se ferme si personne n'y a répondu |
| Message modifié | oui, à chaque modification du texte | le nouveau texte |
| Message programmé | oui, à l'heure de l'envoi | son texte |
| Message gardé hors ligne, ancien client | oui, comme un message ordinaire | son texte |
| Carte d'activité ou de résultat de partie, écrite par rcord au nom d'une personne | non | rien : la personne n'a pas écrit ce texte |
| Extrait d'une alerte AutoMod, dans les résumés de conversations | non | rien : l'extrait peut venir d'un salon qui n'est pas résumé |
| Message transféré | non | rien : le texte peut venir d'une conversation privée |
| Réponse à un message | oui | la réponse seule, sans le message cité |
| Robot, webhook, flux, réponse à une commande | non | rien |
| Publication relayée d'un autre serveur | non | rien |
| Nom de fil, titre de forum modifié seul, statut de salon vocal | non | rien |
| Fichiers, images, autocollants, aperçus de liens | non | rien |
| Message privé, de groupe ou secret | jamais | rien |
| Demande de message, candidature, signalement, résumé de famille | jamais | rien |
| `/ask` tapé à Nex, en message privé ou dans un salon | pas par l'AutoMod | la question part à l'IA de l'instance, à la demande de la personne ; la réponse dit si elle a quitté l'instance |
| « Essayer » | oui | le texte tapé par l'équipe |

Ne partent jamais : le nom de l'auteur, un identifiant, le nom du salon ou du serveur. Une mention devient « @membre », « @rôle » ou « #salon ». Un nom écrit en toutes lettres dans le message en fait partie et part avec lui. Un passage caché en spoiler part aussi : chacun peut l'ouvrir dans le salon.

## États prévus

IA non configurée, AutoMod par IA non permis par l'administrateur, moteur extérieur non confirmé (AutoMod, résumés, `/ask` et `/recap ia` en pause ensemble), moteur muet, file pleine, règle en pause, règle éteinte, chargement, erreur, hors ligne, permission retirée, version périmée, téléphone, clavier.

## Interactions

Salon 18+ : lu seulement si l'équipe le choisit. Mode spoiler : la raison et l'extrait restent voilés ensemble. Modèle de serveur : une règle par IA importée arrive éteinte. Mode lent : compté après le contrôle. Recherche et notifications : un message bloqué n'existe nulle part ; un message supprimé après coup peut avoir déjà été notifié.
