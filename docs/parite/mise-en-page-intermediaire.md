# Parité Discord — Mise en page entre 768 et 1 100 px (J58-fix-b)

Fiche de référence de la disposition de l’écran d’un salon quand la fenêtre mesure entre 768 et environ 1 100 px : compositeur, barre de mise en forme, en-tête du salon, panneau des fils, recherche et épingles, liste des membres. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `support.discord.com/hc/en-us/articles/4403205878423` (« What Are Threads? », vu par les extraits de recherche le 14 décembre 2026) : présentation des fils de discussion, ouverts depuis un message du salon.
- `support.cci.drexel.edu/getting-connected/discord/discord-threads/` (guide universitaire, vu le 14 décembre 2026) : « Split View » (fil à côté du salon) et « Full View » (fil seul, la liste des membres montre alors les membres du fil).
- Forum communautaire de Discord, messages `360061322632`, `10094303933079`, `360055310871` et `1500000568061` (vus par les extraits de recherche le 14 décembre 2026) : demandes d’utilisateurs sur la liste des membres et les fenêtres étroites. Discord ne documente pas officiellement la disposition entre 768 et 1 100 px : les lignes ci-dessous décrivent donc la règle propre à rcord quand la référence manque.

## 1. Liste des membres

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Bouton « Afficher la liste des membres » dans l’en-tête du salon, choix mémorisé | au-delà de 1 100 px : inchangé (colonne dans la grille, choix gardé dans `rcord.memberList`) | identique |
| 1.2 | Fenêtre étroite : comportement non documenté | de 768 à 1 100 px : la liste devient un panneau superposé à droite, fermé à l’ouverture du salon ; le bouton de l’en-tête l’ouvre et le ferme sans toucher au choix mémorisé | adapté à rcord, **à valider** : la colonne de 240 px écrasait le compositeur (64 px à 800 px avant correctif) |
| 1.3 | Fermeture d’un panneau | Échap, clic sur le voile ou bouton de l’en-tête ; le focus revient au bouton des membres ; le focus reste piégé dans le panneau tant qu’il est ouvert | adapté à rcord : même règle que le tiroir mobile (J34) |
| 1.4 | Agrandir la fenêtre | au-delà de 1 100 px, le panneau se referme et la colonne revient selon le choix mémorisé | adapté à rcord |

## 2. Fils, recherche et épingles

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Fil ouvert à côté du salon (« Split View ») | colonne du salon d’au moins 700 px : le fil, les sujets, la recherche et les épingles restent à côté de la conversation, larges de 320 à 400 px (380 px pour les tiroirs) | identique |
| 2.2 | Fil en plein écran (« Full View ») | colonne du salon sous 700 px (de 768 à environ 1 030 px, et de 1 101 à environ 1 270 px avec la liste des membres) : le panneau recouvre la conversation, comme sur téléphone, et la conversation devient inerte tant qu’il est affiché | adapté à rcord, **à valider** : à 800 px, côte à côte, chaque compositeur tombait à 12 px |
| 2.3 | « Aller au message » depuis la recherche ou les épingles | en superposition, le saut referme la recherche ou les épingles pour montrer le message (le sujet résumé faisait déjà de même sur téléphone) | adapté à rcord |
| 2.4 | Panneau qui ne se charge pas (hors ligne) | repli J47e affiché ; la conversation ne devient inerte que si un panneau est réellement monté | adapté à rcord |

## 3. En-tête et compositeur

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | En-tête : nom, sujet, recherche, boutons | quand ses éléments ne tiennent plus sur une ligne, la recherche passe sur une seconde ligne, pleine largeur ; aucun bouton ne sort du cadre et la page ne défile plus horizontalement | adapté à rcord : la recherche de 200 px poussait la page à 909 px de large |
| 3.2 | Compositeur et ses outils | sous 660 px de formulaire (contre 640 px depuis J58b), les outils passent dans le menu « + » ; le champ garde au moins 167 px en mode complet avec la barre d’outils d’un propriétaire | adapté à rcord, **à valider** : à 640 px, le champ tombait à 152 px |
| 3.3 | Barre de mise en forme sur sélection | reste dans la fenêtre, dans le salon comme dans le fil, à 800 et 1 024 px | identique |
| 3.4 | Message privé | même compositeur ; l’en-tête (nom, recherche, appel, conversation secrète, profil) passe aussi sur deux lignes quand il déborde, remesuré quand son contenu change (appel en cours, changement de conversation sans rechargement) ; mesuré à 800, 900, 1 024 et 1 440 px, pendant un appel à 800 et 1 024 px, et à 390×844 (trois rangées sur téléphone, ligne 4.2) | adapté à rcord : à 800 px, la recherche tombait à 42 px et le nom du correspondant sortait de son cadre |

## 4. États, thèmes, téléphone

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Thèmes | la géométrie mesurée est la même dans les six thèmes (800, 1 024 et 1 440 px) | identique |
| 4.2 | Téléphone (390×844) | salon inchangé : tiroirs de navigation et de membres, panneaux plein écran ; en-tête d’une conversation privée désormais sur trois rangées (nom et premiers boutons, boutons restants, puis recherche pleine largeur ; 154 px de haut) | identique pour le salon ; adapté à rcord, **à valider**, pour la conversation privée : le nom du correspondant y était réduit à 0 px et la recherche à rien |
| 4.3 | Hors ligne | message en attente conservé, écrans préchargés après connexion, repli J47e pour ce qui ne l’est pas | adapté à rcord : Discord n’a pas de file d’envoi hors ligne visible |
| 4.4 | Salon en sourdine dans la liste | nom atténué par une opacité de 0,6, signalé par axe-core (contraste insuffisant) dans les six thèmes, déjà avant ce jalon | non fait : hors du périmètre de ce correctif, reporté en section 11 |
