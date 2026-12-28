# Boosts, styles de rôles et pages publiques (J64b)

Référence relevée le 28 décembre 2026 par la recherche web dans le centre d'aide et la documentation de Discord. Un point absent de ces extraits porte « non vérifié ».

Sources : [Server Boosting FAQ](https://support.discord.com/hc/en-us/articles/360028038352-Server-Boosting-FAQ), [Enhanced Role Styles](https://support.discord.com/hc/en-us/articles/31444213087255-Enhanced-Role-Styles), [Permissions, objet Role Colors](https://docs.discord.com/developers/topics/permissions), [Discoverable Content on the Web](https://support.discord.com/hc/en-us/articles/44302319454359-Discoverable-Content-on-the-Web), [Discord Server Web Pages](https://support.discord.com/hc/en-us/articles/4673515000983-Discord-Server-Web-Pages), [annonce de décembre 2026](https://discord.com/announcements/889960284020699156/1564684072683577474).

## Boosts

| Discord | rcord | Marque |
|---|---|---|
| Booster depuis le menu du serveur | « Soutenir le serveur » dans le menu du serveur | identique |
| Boosts payants, liés à Nitro | Gratuits : 2 par compte, réglable par l'instance | adapté : ni paiement ni Nitro |
| Niveaux à 2, 7 et 14 boosts | Paliers à 2, 5 et 10, réglables, ou tout ouvert sans seuil | adapté : petites instances |
| Emplacements : emojis 100, 150, 250 ; autocollants 15, 30, 60 ; sons 24, 36, 48 | Départ à 200, 60 et 48 (les limites d'avant), puis 250, 350, 500 ; 75, 90, 120 ; 60, 72, 96 | adapté : personne ne perd rien |
| Déplacer un boost vers un autre serveur | Possible 7 jours après l'avoir placé | adapté : le délai de Discord est non vérifié |
| Le serveur perd un niveau si un boost part | Le palier baisse ; rien n'est supprimé ni coupé, seul l'ajout est refusé au-dessus de la limite | adapté : aucune perte |
| Audio à 128, 256 et 384 kbit/s | Non livré : aucune mesure du débit montant | non fait |
| Tag, bannière animée, adresse personnalisée liés aux boosts | Ouverts à tous les serveurs, comme avant | adapté : aucune régression |
| Badge de soutien sur le profil | Badge « Soutient ce serveur », visible seulement depuis ce serveur | adapté : aucun lien entre deux serveurs |
| Liste des soutiens | Nombre de boosts seulement | adapté : vie privée |
| Boost retiré au départ du serveur | Retiré au départ, à l'expulsion, au bannissement et à la désactivation du compte | identique |

## Styles de rôles

| Discord | rcord | Marque |
|---|---|---|
| Couleur unie, dégradé à deux couleurs, holographique | Les trois styles | identique |
| Trois champs de couleur ; valeurs fixées pour l'holographique | `style` et `color_secondary` ; le reflet part de la couleur du rôle | adapté : deux champs suffisent |
| Débloqué par 3 boosts | Ouvert à tous les serveurs | adapté : gratuit |
| Sans l'avantage, retour à la couleur unie | Un client ancien lit `color` et reste en couleur unie | identique |
| Visible dans le chat, la liste, les mentions | Chat, liste des membres, mentions, pastilles de rôle | identique |
| Priorité avec les styles de pseudo : non vérifié | Dans un serveur, la couleur du rôle, unie ou non, passe devant celle du style de pseudo ; la police choisie reste (règle de J56) | adapté |
| Contraste : non vérifié | Chaque couleur est corrigée à 4,5:1 au moins, dans les six thèmes | adapté |
| Mouvement réduit : non vérifié | Reflet qui bouge seulement sous le pointeur, immobile avec « réduire les animations », couleur unie en contraste élevé | adapté |

## Pages publiques

| Discord | rcord | Marque |
|---|---|---|
| Réservées aux serveurs de Découvrir (1 000 membres, 8 semaines) | Tout serveur, si l'instance l'a permis | adapté : petites instances |
| Salons publics inclus par défaut | Rien par défaut : l'instance, le serveur, puis chaque salon | adapté : vie privée |
| Le membre choisit si ses messages paraissent (éteint par défaut dans l'Union européenne, entre autres) | Le membre voit la marque « Public sur le web » avant d'écrire ; ses messages paraissent sous « Membre » | adapté |
| Messages d'une personne qui a quitté le serveur : non vérifié | Ils quittent la page à son départ et y reviennent si elle revient | adapté : vie privée |
| Ni pseudo ni avatar | « Membre » par défaut ; chacun peut montrer son nom, serveur par serveur ; jamais d'avatar | adapté |
| Messages d'avant le lancement exclus | Messages d'avant l'ouverture du salon exclus ; fermer puis rouvrir repart de zéro | identique |
| Un moteur de recherche peut garder une copie un temps | Dit avant l'ouverture d'un salon | identique |
| Salons privés, messages privés et groupes exclus | Exclus, avec les salons 18+, les fils, les forums et les vocaux | identique |
