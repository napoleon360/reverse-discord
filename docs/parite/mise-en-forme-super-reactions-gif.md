# Parité Discord — Barre de mise en forme, Super Réactions et GIF joints (J58b)

Fiche de référence construite avant le code du jalon J58b. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `docs.discord.com/developers/resources/message` (lu directement le 12 décembre 2026) : objet Reaction (`count` « total, Super Réactions comprises », `count_details` `{ burst, normal }`, `me`, `me_burst`, `burst_colors` « couleurs HEX de la Super Réaction ») ; `GET …/reactions/{emoji}` accepte `type` (0 normal, 1 burst, 0 par défaut).
- `discord.com/blog/super-reactions-make-emoji-burst-to-life-discord-nitro` (lu directement le 12 décembre 2026) : option « Super Reaction » au moment de choisir une réaction (« Enable Super Reactions » dans le menu des emojis), animation qui « surgit » sur la page, tout emoji utilisable, retrait par la modération comme une réaction ordinaire, Super Réactions illimitées pour les abonnés Nitro.
- `support.discord.com/hc/articles/12102061808663` (Reactions and Super Reactions FAQ) : lecture directe refusée (403) ; vu seulement par les extraits de recherche : réservé aux abonnés Nitro, visible par tous, retrait par la fenêtre « Voir les réactions » (croix à côté de son nom sous l’emoji).
- Événements gateway `MESSAGE_REACTION_ADD`/`REMOVE` : champs `burst` et `burst_colors` vus dans les types de `discord.js` (`GatewayMessageReactionData`), `discordeno` (`DiscordMessageReactionAdd`) et `serenity` (`Reaction`), la page officielle des événements n’ayant pas été lue.
- Barre de mise en forme : `support.discord.com/hc/articles/210298617` (Markdown Text 101) refusé (403) ; vu par les extraits de recherche et par des articles tiers (`zapier.com/blog/bold-text-discord`, `beebom.com/discord-text-formatting-guide`) : sélectionner du texte dans le champ ouvre un menu flottant avec gras, italique, barré, citation, code en ligne et spoiler ; raccourcis Ctrl+B, Ctrl+I, Ctrl+U dans le champ ; ces sources tierces peuvent ne pas refléter l’interface actuelle.
- GIF : aucune source officielle sur un Maj+clic ; les publications de la communauté (`support.discord.com/hc/*/community/posts/360050361914`, `4412989028119`, `360038153272`) confirment qu’un clic sur un GIF l’envoie aussitôt et demandent justement un Maj+clic pour l’ajouter au message. La partie 3 est donc propre à rcord.

## 1. Barre de mise en forme

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Une sélection dans le champ du message ouvre une barre flottante | barre au-dessus de la sélection dans le compositeur (salons, MP, fils), l’édition d’un message, l’édition d’un message programmé, le premier message d’une publication de forum, la légende d’une publication Médias, le titre et le texte d’une annonce système, le message, le titre et la description d’embed d’une automatisation, la bio globale, la bio de serveur et le message privé rapide de la carte de profil (treize champs) | identique pour le compositeur et l’édition ; adapté à rcord : étendue à tous les champs dont le rendu accepte le Markdown de rcord |
| 1.2 | Boutons : gras, italique, barré, citation, code, spoiler | gras, italique, souligné, barré, code en ligne, bloc de code, citation, spoiler, lien, titres 1 à 3 et sous-texte dans les champs de message ; gras, italique, souligné, barré, code en ligne, spoiler et lien dans le titre d’un embed (rendu sur une ligne, sans bloc ni citation) ; les mêmes sans le gras dans le titre d’une annonce système, déjà rendu en gras (un italique en fin de titre reste dans ce gras) ; le rendu lit toute combinaison de deux marques que la barre produit, italique autour d’un gras compris (`*un **mot** ici*`, `***un** mot ici*`, `**un *mot***`, `***texte***`), comme Discord ; gras, italique, souligné, barré et code en ligne dans les bios (ce que leur rendu accepte) | adapté à rcord : toutes les marques que le rendu de rcord accepte déjà, et seulement elles, champ par champ |
| 1.3 | Chaque bouton ajoute ou retire la marque | bascule : la marque est retirée si la sélection l’a déjà (à l’intérieur ou autour), gardée sélectionnée après coup | identique |
| 1.4 | Annuler et rétablir | chaque bascule est un seul pas de l’historique natif du champ (`Ctrl+Z`, `Ctrl+Y`, `Ctrl+Maj+Z`) | identique |
| 1.5 | Raccourcis Ctrl+B, Ctrl+I, Ctrl+U | Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+Maj+X (barré), Ctrl+E (code), Ctrl+Maj+E (bloc de code), Ctrl+Maj+. (citation), Ctrl+Maj+S (spoiler), Ctrl+K (lien), affichés dans les info-bulles ; ils n’agissent que sur une sélection non vide, si bien que Ctrl+I (boîte de réception) et Ctrl+K (palette) gardent leur rôle sans sélection | adapté à rcord : raccourcis en plus pour chaque marque ; Ctrl+I et Ctrl+K partagés avec la navigation |
| 1.6 | Lien sur la sélection | boîte « Texte » et « Adresse » ; adresse `https://` seulement, sans espace ni `()<>`, 2 048 caractères au plus, texte de 1 à 256 caractères sans `[`, `]` ni saut de ligne : exactement la règle des liens masqués, rendus ensuite par `guardMaskedLink` (confirmation si le texte ressemble à une autre adresse) | adapté à rcord : Discord ne propose pas de bouton lien dans sa barre (sources tierces) |
| 1.7 | Coller une adresse sur une sélection | crée `[sélection](adresse)` en un seul pas annulable, si l’adresse et la sélection passent la règle des liens masqués ; sinon collage ordinaire | adapté à rcord : comportement des éditeurs de texte, absent des sources Discord lues |
| 1.8 | Clavier et lecteur d’écran | `role="toolbar"`, flèches gauche et droite, Début et Fin, Alt+F10 depuis le champ pour y entrer, Échap pour revenir au champ avec la sélection intacte, Échap dans le champ ferme la barre sans annuler l’édition en cours ; état « enfoncé » annoncé (`aria-pressed`) | adapté à rcord : Discord ne documente pas l’accès clavier à sa barre |
| 1.9 | Bords de l’écran et téléphone | barre placée au-dessus de la sélection, sous la sélection s’il n’y a pas la place, contenue dans la fenêtre à 8 px des bords (16 px sous 768 px) et replacée quand sa taille change ou que le champ se déplace (carte de profil qui se recale, contenu chargé au-dessus) ; au toucher (390×844), sous la sélection quand la place le permet pour laisser le menu natif au-dessus, au-dessus sinon (cas du compositeur en bas d’écran), une seule rangée de boutons de 44 px (gras, italique, souligné, barré, lien, « Plus », aperçu), les autres marques sous « Plus » | identique pour le placement ; adapté à rcord pour le menu « Plus » |
| 1.10 | Thèmes, mouvement réduit | jetons `--rcord-*` des six thèmes, apparition coupée sous mouvement réduit | identique |

## 2. Super Réactions

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Bascule « Super Réaction » dans le sélecteur de réaction | interrupteur « Super Réaction » en tête du sélecteur de la barre d’actions d’un message, avec le reste de l’heure ; sous-menu « Super Réaction » du clic droit (et de l’appui long sur téléphone) ; clic sur une pastille de Super Réaction existante pour en ajouter une à son tour | identique pour l’interrupteur ; adapté à rcord : sous-menu du clic droit en plus |
| 2.2 | Réservées à Nitro, illimitées pour les abonnés | gratuites pour tous ; plafond anti-abus par personne et par heure : `RCORD_SUPER_REACTIONS_PER_HOUR` (20 par défaut, 0 à 500, 0 les coupe), abaissable par serveur dans Paramètres du serveur → Emojis ; un retrait ne rend pas la place | adapté à rcord : pas de Nitro ; le plafond protège l’instance et les membres contre le bruit |
| 2.3 | Message quand la limite est atteinte | refus `40140` et texte « Vous avez atteint la limite de N Super Réactions par heure sur ce serveur (ou cette instance). Prochaine possible vers HH:MM. » ; dans le sélecteur, le quota est relu à chaque ouverture, l’interrupteur affiche « Limite atteinte, prochaine vers HH:MM » et les emojis redeviennent des réactions ordinaires | adapté à rcord : pas de limite chez Discord pour les abonnés |
| 2.4 | Réaction normale et Super Réaction du même emoji coexistent | la même personne peut avoir les deux ; comptées à part (`count_details.normal`, `count_details.burst`), `count` total comme Discord ; deux pastilles, la Super Réaction d’abord | identique |
| 2.5 | Couleurs de l’animation (`burst_colors`) | couleur d’accent dérivée de l’emoji dans le client (échantillonnage du glyphe ou de l’image, une fois, mémorisée en mémoire et dans le stockage local), repli sur une teinte calculée de l’emoji | adapté à rcord : le serveur ne dessine pas les emojis Unicode (polices du client) ; pas de `burst_colors` dans le protocole |
| 2.6 | Animation à l’arrivée | éclatement CSS d’environ 250 ms sur la pastille quand une Super Réaction arrive en direct (jamais au chargement de l’historique ni après F5), coupé sous `prefers-reduced-motion` et « Réduire les animations » (Accessibilité) | adapté à rcord : effet plus sobre, limité à la pastille |
| 2.7 | Son | son « Super Réaction » (catégorie Notifications & Chat) quand quelqu’un d’autre en ajoute une dans la conversation ouverte ; muet en Ne pas déranger, sous sourdine, en mode streamer, et désactivable dans Paramètres → Sons | adapté à rcord : pas de son chez Discord |
| 2.8 | Événements `MESSAGE_REACTION_ADD`/`REMOVE` avec `burst` | `REACTION_ADD`, `REACTION_REMOVE`, `DM_REACTION_ADD`, `DM_REACTION_REMOVE` portent `burst` (toujours présent) | adapté à rcord : noms d’événements propres à rcord depuis J2, inchangés |
| 2.9 | `GET …/reactions/{emoji}?type=1` | `?burst=true` sur `PUT`, `DELETE` et `GET …/reactions/{emoji}` (salons et MP) ; le détail `GET …/reactions` rend une entrée par emoji et par sorte, marquée `burst` | adapté à rcord : booléen plutôt qu’un entier de type |
| 2.10 | Fenêtre « Voir les réactions » avec Super Réactions | onglets « Réactions » et « Super Réactions » (avec leurs totaux) dès qu’une Super Réaction existe ; retrait de la sienne par la croix | identique |
| 2.11 | Robots | les robots voient `burst` dans les événements, les messages et le détail ; ils ne peuvent pas en ajouter (`40141`) ; SDK TypeScript et Python typés, `reactionUsers(…, { burst })` | identique (les robots Discord ne peuvent pas super-réagir) |
| 2.12 | Modération | « Retirer toutes les réactions » retire aussi les Super Réactions ; automatisations « rôle par réaction » : une Super Réaction compte comme une réaction, et retirer l’une des deux sortes ne retire pas le rôle tant que l’autre reste | identique pour la modération ; adapté à rcord pour les automatisations (fonction propre à rcord) |
| 2.13 | Messages privés | Super Réactions dans les MP et les groupes, même plafond d’instance | identique |
| 2.14 | Export | archive HTML et Markdown d’un salon : Super Réactions marquées à part | adapté à rcord : Discord n’a pas d’export de salon |
| 2.15 | Désactiver les animations des Super Réactions | réglage « Réduire les animations » (Accessibilité) et préférence du système | identique dans l’esprit |

## 3. GIF joint au message (propre à rcord)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Clic sur un GIF : envoi immédiat | inchangé | identique |
| 3.2 | Maj+clic pour l’ajouter au message (demande de la communauté) | Maj+clic, Maj+Entrée sur le GIF au clavier, ou clic droit « Ajouter au message » : le GIF rejoint les pièces jointes en attente du compositeur (aperçu, retrait), le curseur revient au champ pour écrire un commentaire ; info-bulle explicite | adapté à rcord : absent de Discord |
| 3.3 | Téléphone | appui long sur un GIF puis « Ajouter au message » (ou « Envoyer maintenant ») | adapté à rcord : absent de Discord |
| 3.4 | Chemin serveur | même récupération (bibliothèque de l’instance ou fournisseur relayé par le serveur) et même téléversement qu’un GIF envoyé directement | identique à l’envoi direct de rcord |
| 3.5 | Limites | plafond de pièces jointes du message et droit d’envoyer des fichiers vérifiés avant l’ajout, avec un message clair | adapté à rcord |
| 3.6 | Relâcher le doigt après l’appui long | le relâchement qui suit l’appui long n’active ni la vignette ni l’entrée du menu apparue sous le doigt ; un toucher bref envoie toujours tout de suite | adapté à rcord |

## 4. Ajouts propres à rcord (initiative, à valider)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Aperçu du rendu | bouton « Aperçu » de la barre et entrée « Aperçu du rendu Markdown » du menu « Plus » du compositeur : rendu du message entier, mis à jour pendant la frappe, avec les vrais noms des mentions, salons et rôles ; « Fermer l’aperçu » ou Échap | adapté à rcord : absent de Discord |
| 4.2 | Coller sans mise en forme | `Ctrl+Maj+V` colle le texte tel quel : les marques Markdown, les débuts de ligne (`>`, `#`, `-#`) et `@everyone`/`@here` sont échappés, les adresses restent cliquables | adapté à rcord : Discord colle le texte brut sans échapper le Markdown |
