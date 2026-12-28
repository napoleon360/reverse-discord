# Salons 18+, médias sensibles, compte protégé et Espace Famille (J63b) : fiche de référence Discord

Relevée le 28 décembre 2026, avant le code. Les pages du centre d'aide refusent la lecture automatique : leur contenu a été relevé par la recherche web, sans lecture directe.

Sources :

- <https://support.discord.com/hc/en-us/articles/115000084051-NSFW-Channels-and-Content>
- <https://discord.com/safety/360043653552-age-restricted-content-on-discord>
- <https://support.discord.com/hc/articles/10123937946007>
- <https://docs.discord.com/developers/platform/age-restricted-labels-for-apps.md>
- <https://support.discord.com/hc/articles/18210995019671>
- <https://support.discord.com/hc/en-us/articles/14155039712407-What-is-Family-Center>
- <https://support.discord.com/hc/en-us/articles/14155043715735>
- <https://support.discord.com/hc/en-us/articles/14155060633623>


## Salons 18+

| Discord | rcord | Marque |
|---|---|---|
| « Salon soumis à une limite d'âge » dans les paramètres du salon | « Salon 18+ » dans les paramètres du salon (`MANAGE_CHANNELS`), inscrit au journal d'audit | identique |
| Salons textuels | Salons textuels, annonces, forums, médias, et aussi vocaux et conférences | adapté à rcord : ces salons ont une discussion, la règle est la même partout |
| Écran d'avertissement à l'ouverture, réponse déclarative | « J'ai 18 ans ou plus » ou « Revenir », avec ce qui est enregistré | identique |
| Réponse demandée une fois | Une fois par compte, valable sur tous ses appareils, retirable dans « Confidentialité » | adapté à rcord : retrait possible à tout moment |
| Vérification d'âge par document ou visage dans certains pays | Aucune : rcord ne vérifie pas l'âge et ne garde aucune date de naissance | adapté à rcord : hébergement personnel, vie privée |
| Contenu fermé tant que la réponse n'est pas donnée | Salon visible dans la liste ; le serveur ne sert ni historique, ni fils, ni fichiers, ni recherche, ni épinglés, ni événements, ni notifications | identique |
| Un compte d'adolescent n'y entre pas | Un compte protégé ne voit pas du tout le salon, même propriétaire du serveur | adapté à rcord : absent de la liste, donc sans invitation à insister |
| Absents de la recherche de serveurs | Découvrir ne montre aucun salon, quel qu'il soit | identique |
| Serveur entier soumis à une limite d'âge | Non repris | non fait |
| Commandes réservées aux adultes, seulement dans un salon 18+ | Le robot lit `Channel.nsfw` et décide ; pas de drapeau sur une commande | non fait |
| Un robot n'a pas d'âge | Un robot lit un salon 18+ selon ses permissions, sans confirmation | identique |
| Texte d'un salon 18+ recopié par un robot | Nex ne recopie ni le texte ni l'élément trouvé dans un salon de logs qui n'est pas 18+ (AutoMod, « Signaler au staff »), et `/stats serveur` ne compte pas ces salons | adapté à rcord |

## Médias sensibles

| Discord | rcord | Marque |
|---|---|---|
| Filtre par type d'expéditeur : amis, autres MP, salons de serveur | Un seul réglage de quatre valeurs : tout afficher, marqués sensibles, aussi ceux des non-amis, tout masquer | adapté à rcord : un choix lisible d'un coup d'œil |
| Afficher, flouter ou bloquer | Masquer avec « Cliquer pour révéler » ; pas de blocage définitif | adapté à rcord : une seule action à comprendre |
| Détection automatique du contenu sensible | Aucune analyse d'image. Marque posée par l'auteur, par un modérateur, ou d'office dans un salon 18+ | adapté à rcord : aucun modèle, aucun envoi à un tiers |
| Image floutée | Vignette neutre, sans aucune adresse d'image dans la page avant le clic | adapté à rcord : rien n'est reconnaissable ni téléchargé |
| Vaut pour les anciens et les nouveaux médias | Même chose | identique |
| Un adolescent ne peut pas tout désactiver | « Tout afficher » n'est pas proposé à un compte protégé | identique |
| Aperçus de liens | Suivent le même réglage | adapté à rcord : même règle qu'un fichier |
| Fichiers d'une conversation secrète | Marque absente : le serveur ne lit pas ces fichiers. « Non-amis » et « tout masquer » s'appliquent | adapté à rcord : chiffrement de bout en bout |

## Compte protégé

| Discord | rcord | Marque |
|---|---|---|
| Comportement d'adolescent selon l'âge déclaré | Case à l'inscription ou interrupteur dans « Confidentialité », sans âge | adapté à rcord : seul le choix est gardé |
| Messages d'inconnus dans les demandes | Toujours, quel que soit le réglage des MP | identique |
| Médias sensibles floutés | Même chose | identique |
| Réglages plus stricts verrouillables par un tuteur | Verrou de la protection par un parent lié, tant que le lien existe | adapté à rcord : un seul verrou, l'adolescent peut rompre le lien |
| Alerte sur un lien suspect | Avertissement avant chaque lien extérieur, sans « ne plus demander » | adapté à rcord : plus strict |
| Activité | Activité en cours montrée aux seuls amis ; un classement de parties activé par un serveur reste visible de ses membres | adapté à rcord : pas d'équivalent exact |

## Espace Famille

| Discord | rcord | Marque |
|---|---|---|
| QR code créé par l'adolescent, scanné par le parent, puis accepté par l'adolescent | Même ordre ; le code peut aussi être recopié | identique |
| Code de courte durée | 256 bits, 10 minutes, une seule fois, gardé sous forme de condensat | identique |
| Plusieurs tuteurs | 3 parents par adolescent, 10 adolescents par parent | adapté à rcord : limites propres à rcord |
| Activité des 7 derniers jours : amis ajoutés, serveurs rejoints, appels | Aujourd'hui et les 7 jours d'avant, par jours entiers (UTC) ; les appels privés sont deux nombres | adapté à rcord : aucun correspondant |
| Moment d'une activité | Jamais d'heure. Amis, serveurs et réglages : le jour, visible tout de suite. Appels : comptés le lendemain | adapté à rcord : un parent qui relit sans cesse ne peut pas dater un appel ; il peut encore deviner le moment d'un ami, d'un serveur ou d'un réglage, et l'adolescent le lit avant d'accepter |
| Personnes et serveurs à qui l'on a écrit | Non montrés | non fait : jugé trop proche du contenu |
| Aucun contenu de message | Même chose | identique |
| Changements de réglages de sécurité | Type du changement et jour, sans l'heure | adapté à rcord |
| L'adolescent voit ce que le parent voit | Une seule route et une seule fonction : mêmes octets pour les deux | adapté à rcord : prouvé par un test |
| Résumé par e-mail chaque semaine | Aucun e-mail | non fait |
| L'un ou l'autre se déconnecte | Même chose, sans mot de passe parental, l'autre est averti aussitôt | identique |
| Lien rompu d'office à la majorité | Aucun âge connu, donc aucune rupture d'office | adapté à rcord |
| Un nouveau lien | Repart de zéro ; les anciennes données sont effacées à la rupture | adapté à rcord : plus strict |
