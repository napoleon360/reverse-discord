# Parité — Sketch & Guess et Quiz (J53b)

Fiche de référence écrite avant l’intégration. Discord ne propose plus de jeu de dessin ni de quiz natifs en propre : ses Activités de dessin (Sketch Heads, ex-Doodle Crew) et de devinettes sont des applications embarquées. La référence fonctionnelle demandée par le jalon est donc **Skribbl.io** pour le dessin et **Kahoot** pour le quiz, et Discord pour l’accès (lanceur, salon vocal, invitation). Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Discord : `https://support-apps.discord.com/hc/en-us/articles/26502296609943-Sketch-Heads-FAQ` (lancement par le lanceur d’Activités d’un salon vocal, aide dans le menu, aucune modération des dessins), `https://discord.com/blog/server-activities-games-voice-watch-together`, `https://docs.discord.com/developers/activities/design-patterns`.
- Skribbl.io : `https://progameguides.com/skribbl/what-is-skribbl-io-how-to-play-it`, `https://www.crazygames.com/game/skribblio`, `https://mechanicsofmagic.com/?p=6782` (tour de dessin, choix d’un mot parmi trois, fin du tour quand tous ont trouvé ou à la fin du temps, points selon la rapidité, indices par lettres révélées, mots personnalisés de l’hôte, pas de lettre ni de chiffre dans le dessin). Ces pages sont des guides tiers : les bornes exactes (temps de 15 à 240 s, 2 à 10 manches, 0 à 5 indices) varient selon la source.
- Kahoot : `https://support.kahoot.com/hc/articles/115002303908` (« How points work » : jusqu’à 1 000 points pour une bonne réponse, arrondis), `https://medium.com/inside-kahoot/experimenting-with-answer-streaks-to-help-make-learning-awesome-3b3357e42595` (bonus de série : 100 points à partir de deux bonnes réponses de suite, plafonné à 500), `https://support.kahoot.com/hc/articles/360039900153` (après chaque question : répartition des réponses puis classement), `https://kahoot.com/blog/2016/09/06/kahoot-podium-rewarding-top-3-players/` (podium des trois premiers).

## 1. Accès et lancement (les deux jeux)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord : jeu lancé depuis le lanceur d’Activités (salon vocal, salon texte, MP) | « Sketch & Guess » et « Quiz » dans le catalogue natif de `ActivityLauncherModal` (onglet Jeux) | identique |
| 1.2 | Discord : permission « Utiliser les Activités », présence dans le salon vocal pour rejoindre | règles J52 conservées | identique |
| 1.3 | Discord : invitation postée dans le salon | carte d’invitation J52 (« Rejoindre », « Regarder ») | identique |
| 1.4 | Skribbl.io / Kahoot : salle privée réglée par l’hôte | salon de partie : seul l’hôte règle et lance, les autres voient les réglages en direct | identique |
| 1.5 | Jouer seul | Sketch : « Entraînement chrono » ; Quiz : mode solo natif, lancement immédiat | adapté à rcord : demandé par le jalon (Skribbl.io et Kahoot exigent d’autres joueurs) |
| 1.6 | Spectateurs | siège de spectateur J52 : on voit la toile, les indices et les révélations, jamais le mot ni la réponse avant l’heure | adapté à rcord : Skribbl.io n’a pas de spectateur ; utile en salon vocal |
| 1.7 | Rejoindre une partie en cours | Sketch : un nouveau joueur devine aussitôt et entre dans la rotation des dessinateurs ; Quiz : il répond dès la question suivante | identique (Skribbl.io) / adapté à rcord (Kahoot ferme la salle au lancement) |

## 2. Sketch & Guess — réglages

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Nombre de manches (2 à 10) | 2 à 5 manches | adapté à rcord : borne du jalon, une partie à 12 joueurs dure déjà une heure à 5 manches |
| 2.2 | Temps de dessin (15 à 240 s) | 60, 75 ou 90 s ; en solo 60 s, 90 s ou libre | adapté à rcord : bornes du jalon |
| 2.3 | Nombre d’indices (0 à 5) | 0 à 3 lettres révélées | adapté à rcord : au-delà, le mot se devine sans dessin |
| 2.4 | Choix parmi 1 à 5 mots | toujours 3 mots, 15 s pour choisir, choix d’office à l’expiration | identique (réglage par défaut de Skribbl.io) |
| 2.5 | Langue et banque de mots | banque française versionnée (`data/games/sketch_fr.json`) : 310 mots courants et six packs thématiques (572 mots en tout) | identique |
| 2.6 | Mots personnalisés de l’hôte (séparés par des virgules), inclusifs ou exclusifs | liste de l’hôte (100 mots au plus, 2 à 30 caractères, texte brut), ajoutée au pack ou utilisée seule ; jamais montrée aux autres joueurs (seul leur nombre est affiché) | identique |
| 2.7 | Nombre de joueurs (Skribbl.io : jusqu’à 20 ; Sketch Heads : jusqu’à 10 environ) | 1 à 12 | adapté à rcord : borne du jalon |

## 3. Sketch & Guess — dessin

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Pinceau, gomme, palette, épaisseurs | pinceau, gomme, palette de 10 couleurs, épaisseur réglable de 2 à 40 | identique |
| 3.2 | Pot de peinture (remplissage) | couleur de fond vectorielle de la toile | adapté à rcord : un remplissage au pixel casserait la toile vectorielle (reprise exacte après F5, export) |
| 3.3 | Annuler, tout effacer | annuler, rétablir, tout effacer | identique (rétablir en plus) |
| 3.4 | Raccourcis du dessinateur | B pinceau, E gomme, Ctrl+Z annuler, Ctrl+Y ou Ctrl+Maj+Z rétablir, [ et ] épaisseur | identique |
| 3.5 | Dessin à la souris, au doigt, au stylet | Pointer Events, `touch-action: none` | identique |
| 3.6 | Tracé fluide chez les autres | tracés regroupés toutes les 60 ms côté client, sous le seau de 20 actions par seconde ; les nouveaux points partent en vue partielle (`delta`) | identique |
| 3.7 | Reprise de la toile en rejoignant | la vue complète d’un spectateur ou d’un joueur après F5 contient la toile entière | identique |

## 4. Sketch & Guess — déroulement et devinettes

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Chaque joueur dessine une fois par manche | rotation dans l’ordre d’arrivée | identique |
| 4.2 | Le tour s’arrête quand tous ont trouvé ou à la fin du temps | identique | identique |
| 4.3 | Mot masqué `_ _ _` avec espaces et tirets visibles, longueur affichée | identique | identique |
| 4.4 | Lettres révélées au fil du tour | révélées à intervalles réguliers, jamais le mot entier ni plus de la moitié des lettres | identique |
| 4.5 | Discussion de devinettes du jeu | fil de devinettes propre au jeu, distinct du salon | identique |
| 4.6 | Comparaison tolérante | insensible aux accents, à la casse, aux espaces multiples, aux ligatures `œ` et `æ` | identique |
| 4.7 | « Is close! » visible du seul joueur | « Vous chauffez ! » à distance de Levenshtein 1, visible du seul joueur | identique |
| 4.8 | Un mot trouvé n’est jamais montré aux autres | la proposition gagnante n’est jamais diffusée ; les autres lisent « X a trouvé le mot ! » | identique |
| 4.9 | Les joueurs qui ont trouvé discutent entre eux | leurs messages ne vont qu’aux joueurs qui ont trouvé et au dessinateur | identique |
| 4.10 | Le dessinateur ne peut pas deviner | identique | identique |
| 4.11 | Points selon la rapidité, points du dessinateur selon le nombre de trouvailles | identique (barème en section 6 du protocole) | identique |
| 4.12 | Pouce levé ou baissé sur le dessin | identique, un vote par joueur et par tour | identique |
| 4.13 | Récapitulatif du tour (mot et points) | identique | identique |
| 4.14 | Podium final | podium des trois premiers et classement complet | identique |
| 4.15 | Rejouer | « Revanche » de l’hôte en un clic, mêmes réglages | identique |
| 4.16 | Dessinateur parti | le tour attend la grâce de 30 s de J52 sans arrêter le minuteur ; après la grâce, le tour se termine sans points et la partie continue | identique |
| 4.17 | Vote d’expulsion d’un joueur | absent | adapté à rcord : la modération passe par l’hôte et les modérateurs du salon (J52) |
| 4.18 | Modération des dessins | aucune (comme Sketch Heads) ; la toile ne quitte jamais l’instance | identique |
| 4.19 | Sons | Web Audio, coupure retenue | identique |
| 4.20 | Annonces pour lecteurs d’écran | `aria-live` : tour, lettres dévoilées, « Vous chauffez ! », trouvailles, mot du tour, fin de partie ; fil des propositions en `role="log"` | adapté à rcord : exigence d’accessibilité rcord |

## 5. Sketch & Guess — entraînement solo

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Jouer seul | lancement avec un seul joueur : pack, chrono 60 s, 90 s ou libre, choix parmi 3 mots, tous les outils | adapté à rcord : demandé par le jalon |
| 5.2 | Galerie des dessins de la session | galerie (8 derniers dessins) avec téléchargement PNG produit dans le navigateur | adapté à rcord : demandé par le jalon, 100 % local |
| 5.3 | Passage en multijoueur | si d’autres personnes rejoignent avant le lancement, la partie se lance en multijoueur | adapté à rcord : demandé par le jalon |

## 6. Quiz — banque et import

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Banque de questions | 150 questions en français, 6 catégories de 25 (`data/games/trivia_fr.json`), chacune avec explication et source ; les 147 articles Wikipédia cités existent (vérifiés par l’API), le contenu des réponses reste à relire par un humain | adapté à rcord : Kahoot n’a pas de banque intégrée, chaque quiz est créé par un auteur |
| 6.2 | Création de quiz par l’hôte | import d’un fichier `.json` ou collage, modèle copiable et téléchargeable sur place | adapté à rcord : pas d’éditeur visuel, un fichier suffit à une communauté auto-hébergée |
| 6.3 | 4 choix, une bonne réponse | identique ; le serveur refuse tout autre format | identique |
| 6.4 | Questions vrai/faux, choix multiples, réponses ouvertes, sondages, images | absents | non fait : hors du jalon (QCM à quatre choix seulement) |
| 6.5 | Mélange des questions et des réponses | mélange côté serveur des questions et de l’ordre des quatre choix | identique (option de Kahoot) |
| 6.6 | Quiz importé conservé | mémoire de la session seulement, jamais écrit sur disque | adapté à rcord : vie privée, rien ne survit à la session |

## 7. Quiz — déroulement et score

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Temps par question (5 à 240 s) | 15 ou 20 s | adapté à rcord : bornes du jalon |
| 7.2 | Nombre de questions | 5, 10, 15 ou 20 (banque) ; 1 à 50 (import) | adapté à rcord : bornes du jalon |
| 7.3 | Choix des catégories | identique | adapté à rcord : Kahoot n’a pas de catégories |
| 7.4 | Réponse verrouillée au clic | identique | identique |
| 7.5 | Compteur des réponses en direct | identique | identique |
| 7.6 | Passage à la révélation quand tous ont répondu | identique, instantané en solo | identique |
| 7.7 | Points : jusqu’à 1 000, dégressifs avec le temps (moitié au plus perdue) | identique | identique |
| 7.8 | Bonus de série | +100 par bonne réponse consécutive à partir de la deuxième, plafonné à 500 | adapté à rcord : barème de l’expérience « Answer Streak » de Kahoot, que son aide actuelle ne compte plus ; demandé par le jalon |
| 7.9 | Révélation : bonne réponse et répartition des réponses | identique, avec l’explication et la source | identique (explication et source en plus) |
| 7.10 | Classement après chaque question (top 5) | classement complet après chaque question, à plusieurs | adapté à rcord : 16 joueurs au plus, la liste complète tient à l’écran |
| 7.11 | Podium des trois premiers | podium, classement complet, taux de réussite, meilleure série | identique |
| 7.12 | Rejouer | « Rejouer » de l’hôte en un clic | identique |
| 7.13 | Raccourcis clavier | 1 à 4 et A à D | adapté à rcord : Kahoot se joue au téléphone sans clavier |
| 7.14 | Musique et sons | sons Web Audio courts, coupure retenue, pas de musique continue | adapté à rcord : sobriété de l’interface |
| 7.15 | Rapport de fin de partie (tableur) | absent | non fait : hors du jalon ; la carte de score du salon garde le classement |
| 7.16 | Annonces pour lecteurs d’écran | `aria-live` : question, réponses, révélation, classement | adapté à rcord : exigence d’accessibilité rcord |

## 8. Étanchéité (les deux jeux)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 8.1 | Le mot n’est connu que du dessinateur | le mot n’apparaît dans aucune vue ni aucun événement adressé à un devineur ou à un spectateur avant la fin du tour | identique |
| 8.2 | La bonne réponse n’est montrée qu’à la révélation | ni la bonne réponse ni l’explication ne sortent du serveur avant la révélation | identique |
| 8.3 | Réglages visibles de tous | les mots personnalisés et le quiz importé ne figurent pas dans les réglages de session (seuls un nombre et un titre) | adapté à rcord : les réglages J52 sont diffusés à tout le salon |

## 9. Interactions avec le reste de rcord

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 9.1 | Carte de résultat dans le salon | option « Publier le podium dans le salon » : classement final d’une partie à plusieurs (jamais pour une partie solo) | adapté à rcord : comme les jeux de J53a |
| 9.2 | Mode réduit | vignette (ordinateur) et bandeau (téléphone) de J52 | identique |
| 9.3 | Mobile | toile 16:9 pleine largeur, outils sur plusieurs lignes au-dessus, fil de devinettes sous la toile ; quiz en quatre tuiles empilées | adapté à rcord : la toile garde les proportions de l’ordinateur pour que le dessin soit le même pour tous |
| 9.4 | Mode streamer | aucune donnée privée dans l’état public | identique |

## 10. Salle d’attente refondue (J58-HS-a)

Sources : `https://docs.discord.com/developers/activities/design-patterns` ; Gartic Phone sépare « Presets » et « Custom settings » (`https://medium.com/gartic/unlocking-gartic-phone-how-to-fully-customize-your-gartic-phone-match-3c3d67f418de`).

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 10.1 | Discord (design patterns) : comment jouer, sans encombrer | en-tête avec emblème et badges, « Les règles en trois étapes » repliables | identique |
| 10.2 | Gartic Phone : préréglages | Sketch & Guess : Express (2 manches, 60 s), Classique (3 manches, 75 s), Marathon (5 manches, 90 s) ; Quiz : Express (5 questions, 15 s), Classique (10, 20 s), Marathon (20, 20 s) ; « Personnalisé » sinon | identique |
| 10.3 | Skribbl.io : réglages en listes déroulantes | pastilles segmentées pour 2 à 5 choix, sélecteur rcord au-delà (paquet de mots) | adapté à rcord : composants de la charte, aucun contrôle natif |
| 10.4 | Kahoot : choix des thèmes | catégories du Quiz en puces cochables, source des questions en pastilles | identique |
| 10.5 | État « prêt » | « Je suis prêt », pastille animée, compteur ; jamais bloquant | adapté à rcord : signal social |
| 10.6 | Mobile 390×844 | cartes empilées, pied d’action fixe | identique |
