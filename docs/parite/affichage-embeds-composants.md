# Fiche de parité : affichage des embeds, boutons, menus et fenêtres des applications (J51a-ui)

Fiche du jalon J51a-ui (3 décembre 2026). Elle couvre le rendu, dans le client rcord, de ce qu’une application (robot) envoie : embeds riches, boutons, menus de sélection, fenêtres (modales) et réponses aux interactions. La référence est Discord. Le protocole reste celui de rcord (`crates/rcord-proto/src/interaction.rs`), décrit dans `docs/protocol/rest-api.md`.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

« Non documenté, comportement constaté » signale un point que la documentation de Discord ne décrit pas et qui a été relevé à l’usage.

## Sources consultées (3 décembre 2026)

- Message Resource (objet embed, limites des embeds : titre 256, description 4096, 25 champs, nom 256, valeur 1024, pied 2048, auteur 256, 6000 caractères au total, 10 embeds par message ; `attachment://`) : https://docs.discord.com/developers/resources/message
- Component Reference (rangées d’action, styles de boutons, libellé 80, `custom_id` 100, menus à 25 options, libellé, valeur et description de 100, `placeholder` 150, `min_values` et `max_values`, menus d’utilisateurs, de rôles, de mentionnables et de salons, `channel_types`, `default_values`, champs de texte `short` et `paragraph`, libellé 45, `placeholder` 100, `min_length` et `max_length` jusqu’à 4000, `value` prérempli) : https://docs.discord.com/developers/components/reference
- Receiving and Responding (réponse sous 3 s, jeton valable 15 min, `UPDATE_MESSAGE` et `DEFERRED_UPDATE_MESSAGE` pour un composant, `MODAL`, drapeau éphémère) : https://docs.discord.com/developers/interactions/receiving-and-responding
- Ephemeral Messages FAQ (« Seul vous pouvez voir ceci », « Ignorer le message », disparition) : https://support-apps.discord.com/hc/en-us/articles/26501839512855-Ephemeral-Messages-FAQ
- Markdown Text 101 (gras, italique, souligné, barré, code, citations, listes, liens masqués) : https://support.discord.com/hc/en-us/articles/210298617
- Using Webhooks and Embeds (rendu d’un embed : bordure colorée, vignette, image, champs en ligne) : https://discord.com/safety/using-webhooks-and-embeds
- Guide Pycord, embeds et boutons vus du côté d’un robot Python : https://guide.pycord.dev/getting-started/more-features et https://guide.pycord.dev/interactions/ui-components/buttons

## 1. Embeds

- [x] Titre, avec lien quand `url` est donné. — **identique** ; le titre accepte le Markdown en ligne (gras, italique, code).
- [x] Auteur : nom, icône, lien. — **identique**.
- [x] Description en Markdown : gras, italique, souligné, barré, spoiler, code en ligne et en bloc, citations, titres, sous-texte, liens masqués, horodatages. — **identique** (J51a-ui, `EmbedMarkdown.svelte`, même moteur que les messages) ; un lien masqué passe par la confirmation de sortie de rcord, comme le « Vous quittez Discord » de Discord.
- [ ] Listes à puces ou numérotées. — **non fait** : le moteur Markdown de rcord n’a pas de listes, ni dans les messages ni dans les embeds ; Nex écrit ses listes ligne par ligne. Repris en section 11.
- [x] Mentions de membre, de rôle et de salon dans un embed, affichées par leur nom, sans notifier personne. — **identique** (J51a-ui) ; un membre inconnu s’affiche « utilisateur inconnu », un rôle supprimé « rôle supprimé ».
- [x] Champs : 25 au plus, nom et valeur en Markdown, champ pleine largeur quand `inline` est faux. — **identique** (J51a-ui).
- [x] Champs en ligne par rangées de trois, deux à côté d’une vignette. — **identique**, non documenté, comportement constaté : la documentation de Discord ne fixe pas le nombre de colonnes.
- [x] Champs en ligne sur un écran étroit. — **adapté à rcord** : sous 340 px de largeur d’embed, deux colonnes au lieu de trois (requête de conteneur), pour que le téléphone en 390×844 garde des colonnes lisibles ; le rendu mobile de Discord n’est pas documenté.
- [x] Vignette en haut à droite, image en pleine largeur sous les champs. — **identique** (J51a-ui pour la vignette à côté des champs).
- [x] Images externes servies par le serveur, jamais chargées par le navigateur chez un tiers ; `attachment://` pour un fichier du message. — **identique** au proxy de médias de Discord.
- [x] Pied de page avec icône et horodatage localisé, séparés par un point. — **identique**.
- [x] Couleur en bordure gauche. — **identique**.
- [x] Limites : 10 embeds, 6000 caractères au total, titre 256, description 4096, nom de champ 256, valeur 1024, pied 2048, auteur 256. — **identique**, refusées par le serveur avec un message clair.
- [x] Texte de l’embed lu par un lecteur d’écran (`aria-label` réunissant le titre, la description et les champs). — **adapté à rcord** : Discord ne documente pas l’accessibilité des embeds.

## 2. Boutons

- [x] Styles principal, secondaire, succès, danger et lien. — **identique**.
- [x] Style « premium » (achat d’un SKU). — **adapté à rcord** : rcord n’a ni boutique ni abonnement.
- [x] Emoji et libellé (80 caractères), bouton désactivé. — **identique** (emoji affiché devant le libellé, masqué aux lecteurs d’écran).
- [x] Bouton lien : icône « site externe », confirmation de sortie, mention « ouvre un site externe » pour les lecteurs d’écran. — **identique** pour la confirmation ; l’icône et la mention sont **adaptées à rcord** (accessibilité).
- [x] 5 rangées de 5 boutons au plus. — **identique**.
- [x] Bouton occupé pendant l’attente de la réponse (désactivé, `aria-busy`). — **identique** au bouton en attente de Discord.

## 3. Menus de sélection

- [x] Menu de texte : 25 options, libellé, valeur et description de 100 caractères, emoji d’option, option par défaut, `placeholder` (150), `min_values`, `max_values`, menu désactivé. — **identique** (J51a-ui pour l’emoji et la valeur par défaut affichée).
- [x] Menu à choix multiple. — **adapté à rcord** : cases à cocher et bouton « Valider » au lieu d’une liste déroulante à cases, pour le clavier et les lecteurs d’écran (choix antérieur à J51a-ui) ; l’emoji et la description de chaque option y sont affichés depuis J51a-ui.
- [x] Menus de membres, de rôles et de salons, `channel_types` (salons proposés filtrés), `default_values` (choix déjà sélectionnés). — **identique** (J51a-ui) ; un salon vocal porte la mention « Vocal ».
- [ ] Menu de mentionnables (membres et rôles mêlés). — **non fait** : le protocole de rcord ne l’a pas, et aucune commande de Nex n’en a besoin ; repris en section 11.

## 4. Fenêtres (modales)

- [x] Titre (45), 5 champs au plus, champ court ou paragraphe, libellé (45), `placeholder` (100), valeur préremplie, longueur minimale et maximale (jusqu’à 4000), champ obligatoire. — **identique** ; l’astérisque rouge suit le libellé sur la même ligne (corrigé en J51a-ui, il passait dessous).
- [x] Compteur de caractères sous chaque champ et message d’erreur sous le champ fautif. — **adapté à rcord** : rcord montre la limite avant l’envoi ; Discord ne le documente pas.
- [x] Durée de validité affichée (« Expire dans 10 min »). — **adapté à rcord** : une fenêtre de rcord expire au bout de 10 min ; Discord ne documente pas de délai propre à la fenêtre, seulement les 15 min du jeton.
- [x] Avertissement « Ne saisissez jamais de mot de passe ni de code de connexion ». — **adapté à rcord** (protection contre l’hameçonnage par robot).
- [ ] Composants récents des fenêtres de Discord (menus, étiquettes, envoi de fichier). — **non fait** : hors du protocole de rcord ; repris en section 11.

## 5. Réponses et états

- [x] Réponse éphémère : « Visible uniquement par vous · Ignorer ce message ». — **identique**.
- [x] Mise à jour du message en place après un clic ou une fenêtre (`update`). — **identique** ; depuis J51a-ui, une mise à jour arrivée avant la réponse HTTP du clic ou de la fenêtre lève bien l’attente : plus de « … réfléchit » ni de faux « n’a pas répondu ».
- [x] Attente : « Nex réfléchit… » sous le composeur, puis avis « n’a pas répondu » après le délai. — **adapté à rcord** : 5 s au lieu de 3 s (auto-hébergement sur Raspberry Pi), choix antérieur.
- [x] Clic sur un message éphémère expiré ou d’une autre personne. — **adapté à rcord** : « Ce message n’est plus disponible, relancez la commande. » (J51a-ui) au lieu du « Échec de l’interaction » de Discord, qui ne dit pas quoi faire.
- [x] Fenêtre expirée : « Ce formulaire n’est plus valable, relancez la commande. » — **adapté à rcord** (même raison).
- [ ] Composants « V2 » de Discord (conteneurs, sections, textes, séparateurs, galeries). — **non fait** : hors du protocole de rcord, les embeds et les rangées couvrent les besoins de Nex ; repris en section 11.

## 6. Thèmes et tailles

- [x] Rendu vérifié dans les six thèmes (Sombre, Clair, Obsidienne, Cyan abyssal, Éclipse pourpre, Forêt d’émeraude) et en 390×844. — **adapté à rcord** (thèmes propres à rcord) ; scénario Chrome de J51a-ui (130 contrôles, vitrine postée par Nex, 66 captures relues), axe-core sans violation grave.
- [x] Couleurs d’embed de Nex lisibles dans les six thèmes (contraste d’au moins 3 contre la surface des messages). — **adapté à rcord**, vérifié par `tests/test_kit.py` de Nex à partir de `theme.css`.
