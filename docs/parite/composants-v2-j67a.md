# Composants v2 des messages de robots — fiche de parité (J67a)

Fonction : un robot compose un message avec des blocs (texte, sections, galeries, fichiers, séparateurs, conteneurs) au lieu d’un texte suivi d’encarts.

## Sources consultées

Lues le 31 décembre 2026 :

- `docs.discord.com/developers/components/reference` : liste des composants, champs, bornes, imbrication.
- `docs.discord.com/developers/components/using-message-components` : drapeau `IS_COMPONENTS_V2`, champs désactivés, 40 composants, 4 000 caractères.
- `docs.discord.com/developers/resources/message` : drapeaux de message, modification, pièces jointes à conserver.
- `docs.discord.com/developers/resources/webhook` : `with_components`.

Une ligne marquée « non sourcé » décrit l’usage connu de Discord sans page officielle lue pour la confirmer.

## Le message

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 1.1 | Drapeau `IS_COMPONENTS_V2` (`1 << 15`) dans `flags` | Même drapeau, même valeur | identique |
| 1.1 bis | Le drapeau se combine avec d’autres : `EPHEMERAL` (64), `SUPPRESS_NOTIFICATIONS` (4096) | `flags` vaut exactement 32768, sinon 400 `40200` ; `ephemeral` et `silent` sont des champs à part | adapté à rcord : sans ce refus, une réponse voulue privée partirait en public |
| 1.2 | `content`, `embeds`, `poll` et `stickers` sont refusés avec le drapeau | Même refus, 400 `40200` | identique |
| 1.3 | Le drapeau ne se retire plus d’un message envoyé | Même règle, 400 `40202` | identique |
| 1.4 | Un message classique peut passer en v2 par une modification, `content` et `embeds` vidés (non sourcé) | Permis si le message n’a ni sondage ni autocollant | identique |
| 1.5 | 40 composants au plus, imbriqués compris ; les médias d’une galerie ne comptent pas | Même compte | identique |
| 1.6 | 4 000 caractères au plus pour tous les `Text Display` réunis | Même borne, comptée après la mise en forme des emojis | identique |
| 1.7 | Aucune profondeur publiée ; un conteneur n’en contient pas un autre | 3 niveaux (conteneur, section, texte), 64 Kio de JSON | adapté à rcord : bornes écrites, contrôlées avant de garder l’arbre |
| 1.8 | `custom_id` unique dans le message | Même règle, sections comprises | identique |
| 1.9 | `content` vide dans la réponse de l’API | `content` porte un texte lisible tiré des blocs | adapté à rcord : recherche, export, notifications, aperçus et anciennes applications le lisent sans connaître les blocs |
| 1.10 | L’arbre revient dans `components` | Il revient dans `app.layout` ; `app.components` reste réservé aux rangées classiques | adapté à rcord : un ancien client ou un ancien SDK ne rencontre aucun type inconnu |
| 1.11 | Types donnés par un nombre (`17`) | Types donnés par un nom (`container`) | adapté à rcord : règle de l’API depuis J31 |
| 1.12 | Champ `id` numérique facultatif sur chaque composant | Accepté et ignoré | adapté à rcord : aucun usage côté serveur |

## Les composants

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 2.1 | `Container` : `accent_color`, `spoiler`, blocs | Mêmes champs ; la couleur ne teinte que la bordure | identique |
| 2.2 | `Section` : 1 à 3 textes et un accessoire, vignette ou bouton | Même composition | identique |
| 2.3 | `Section` avec un menu de débordement (`Overflow Menu`) | — | non fait : hors du jalon |
| 2.4 | `Text Display` : Markdown, mentions | Le Markdown des encarts, liens masqués confirmés au clic | identique |
| 2.5 | `Thumbnail` : image, `description` (1 024), `spoiler` | Mêmes champs, image seulement | identique |
| 2.6 | `Thumbnail.size` | — | non fait : hors du jalon |
| 2.7 | `Media Gallery` : 1 à 10 médias, `description`, `spoiler` | Même composition, images et vidéos | identique |
| 2.8 | `File` : `attachment://nom`, `spoiler` | Mêmes champs | identique |
| 2.9 | `Separator` : `divider`, `spacing` 1 ou 2 | `divider`, `spacing` `small` ou `large` | identique |
| 2.10 | `Action Row` : 5 boutons ou un menu, à la racine ou dans un conteneur | Même composition | identique |
| 2.11 | `Collapsible` | — | non fait : hors du jalon |
| 2.12 | Boutons `premium` | — | adapté à rcord : aucune vente |

## Les médias

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 3.1 | Un média peut être n’importe quelle adresse `https://` | `attachment://nom`, ou une adresse de média déjà donnée par ce serveur ; toute autre adresse est refusée (400 `40201`) | adapté à rcord : personne ne révèle son adresse IP en lisant |
| 3.2 | Les fichiers joints ne s’affichent que si un composant les cite | Un fichier non cité s’affiche sous la mise en page | adapté à rcord : aucun fichier envoyé ne reste caché à celui qui lit |
| 3.3 | Une galerie se dispose selon le nombre de médias (non sourcé) | 1, 2, 3, 4 puis 5 à 10 médias : grilles propres à chaque nombre | identique |
| 3.4 | Un média s’ouvre dans la visionneuse | Même visionneuse que les pièces jointes, avec les médias montrés de la galerie | identique |
| 3.5 | Spoiler sur un média, un fichier ou un conteneur | Même chose, au clic et au clavier ; aucune adresse dans la page avant | identique |
| 3.6 | Les médias sensibles se floutent (non sourcé) | Mêmes marques et mêmes choix que les pièces jointes ; aucune adresse dans la page avant | adapté à rcord : règle de J62b |
| 3.7 | Économie de données : images allégées (non sourcé) | Rien ne se charge avant le clic, sauf une image légère | adapté à rcord : règle de l’application |

## Interactions, modification et webhooks

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 4.1 | Un bouton de section envoie la même interaction qu’un bouton de rangée | Même interaction | identique |
| 4.2 | Réponse, suivi, réponse différée et modification acceptent les composants v2 | Même chose | identique |
| 4.3 | Réponse éphémère en v2 | Même chose, dans la mémoire du serveur ; un fichier y est refusé (`40111`) | adapté à rcord : règle de J50b |
| 4.4 | Une modification nomme dans `attachments` les fichiers à garder | Sans `attachments`, tous les fichiers restent ; `[]` les retire tous. Un message privé garde toujours les siens | adapté à rcord : règle de J50b |
| 4.5 | — | Une modification qui retire un fichier encore cité est refusée (`40201`) | adapté à rcord : jamais d’image manquante |
| 4.6 | Un webhook demande `?with_components=true` | Le drapeau suffit | adapté à rcord : un geste de moins |
| 4.7 | Un webhook sans application n’envoie que des boutons lien | Même règle | identique |
| 4.8 | Mentions réglées par `allowed_mentions` | Champ absent de rcord, en v1 comme en v2 | non fait : hors du jalon |
| 4.9 | Une mention dans un `Text Display` prévient la personne | Même règle, par identifiant (`<@id>`, `<@&id>`), avec les droits du robot | identique |

## Partout où un message se lit

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 5.1 | AutoMod lit les messages de robots selon ses réglages (non sourcé) | Il lit les textes, les descriptions, les noms de boutons et leurs adresses, et un mot coupé entre deux textes, même séparés par un bouton ou une image | adapté à rcord : pas de contournement par la mise en page |
| 5.2 | Recherche | Texte lisible indexé, mêmes droits, mis à jour à la modification et à la suppression | identique |
| 5.3 | Notification et aperçu | Texte lisible, sans spoiler ni image | identique |
| 5.4 | — | Page publique : un message de robot n’y paraît pas, mis en page ou non | adapté à rcord : règle des pages publiques de rcord |
| 5.5 | — | Une application pas à jour montre le texte lisible et les pièces jointes | adapté à rcord : instances mises à jour à des moments différents |
| 5.6 | Message transféré : la mise en page suit (non sourcé) | Texte lisible et pièces jointes, sans bouton, comme pour les encarts | adapté à rcord : règle de J37 |
| 5.7 | — | Enregistrés, recherche de messages privés et demandes : texte lisible et pièces jointes | adapté à rcord : listes compactes |
| 5.8 | Mise en page sans réseau (non sourcé) | Texte lisible, et une phrase le dit | adapté à rcord |
| 5.9 | Lecteur d’écran : descriptions des médias, boutons nommés | Même chose, axe sans alerte dans les six thèmes | identique |
