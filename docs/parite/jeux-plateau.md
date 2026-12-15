# Parité — Jeux de plateau natifs : moteur, Puissance 4 et Échecs (J53a)

Fiche de référence construite avant l’intégration, à partir de la documentation officielle de Discord (Activités, Chess in the Park), de Chess.com (référence fonctionnelle demandée pour les échecs), des règles FIDE et des règles Hasbro. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Discord : `https://docs.discord.com/developers/activities/overview`, `https://docs.discord.com/developers/activities/how-activities-work`, `https://docs.discord.com/developers/activities/development-guides/multiplayer-experience`, `https://docs.discord.com/developers/developer-tools/embedded-app-sdk`, `https://docs.discord.com/developers/topics/permissions` (`USE_EMBEDDED_ACTIVITIES`), `https://discord.com/blog/server-activities-games-voice-watch-together`, articles du centre d’aide Apps `26593412574359` (« How to Use Apps »), `26502048134551` et `26502010779415` (Activités et Chess in the Park), `https://support.discord.com/hc/articles/21334461140375`.
- Chess.com : `support.chess.com/en/articles/8584509` (cadences), `8572743` (nulles), `8557986` (temps écoulé et matériel insuffisant), `8562432` (coups anticipés), `8594400` (reprise de coup), `8609759` (annulation de partie), `8593801` (abandon par déconnexion), `8568781` (flèches et cases marquées : Maj vert, Alt bleu, Ctrl jaune ; une version de l’article donne Ctrl rouge), `8705305` (PGN), `8614003` (réglages de partie en direct), `8609779` (lancer une partie), `support.chess.com/article/1304` (choix de la couleur), `support.chess.com/article/704` (plateau et pièces), `www.chess.com/terms/chess-time-controls`, `www.chess.com/terms/draw-chess`, `www.chess.com/article/view/an-introduction-to-chess-clocks`.
- FIDE : Laws of Chess, `https://handbook.fide.com/chapter/E012023` (articles 3.7, 3.8, 5.2.2, 6.9, 9.2, 9.3, 9.6).
- Validation du générateur : `https://www.chessprogramming.org/Perft_Results`.
- Salle d’attente (J58-HS-a) : `https://docs.discord.com/developers/activities/design-patterns` (consignes de jeu courtes, invitation quand il manque un adversaire, clavier sans piège, Échap ferme une fenêtre de l’Activité, couleurs contrastées jamais seules, zone sûre sur téléphone ; ni préréglage ni état « prêt » dans la page) ; Gartic Phone sépare « Presets » et « Custom settings » dans sa salle d’attente (`https://medium.com/gartic/unlocking-gartic-phone-how-to-fully-customize-your-gartic-phone-match-3c3d67f418de`).
- Bilan de partie (J58-HS-c) : `support.chess.com/en/articles/8584089-what-is-game-review` (bouton « Game Review » de la fenêtre de fin, graphe, précision, classes, « Retry », bulles « Show … », réglages « Show Arrows », « Highlight Key Moves », « Show Move Classification On Board », « Autoplay Show Moves », « Delay Between Moves »), `www.chess.com/terms/game-review` (entrée par la liste des coups et l’archive, clic sur le graphe, note par phase, « Show Moves », « Retry » avec retour immédiat), `www.chess.com/news/view/game-review-design-update` (coach en haut, meilleure suite après chaque coup, flèche verte de suggestion), Lichess `lichess.org/page/blind-mode-changelog` (F retourne le plateau dans toutes les vues), `lichess.org/blog/WFvLpiQAACMA8e9D/learn-from-your-mistakes` (« Learn from your mistakes » : après l’analyse par ordinateur, chercher un meilleur coup à chaque erreur de sa partie, solution sur demande ; ni révision d’une partie à l’autre ni rappel, demandés dans le forum `lichess.org/forum/lichess-feedback/create-learn-from-your-mistakes-across-all-games`).
- Puissance 4 : règles Hasbro (`instructions.hasbro.com`, notices A5640 et 01081), `https://en.wikipedia.org/wiki/Connect_Four`, pendules de Board Game Arena (`en.doc.boardgamearena.com/Game_clock`).

## 1. Points d’entrée et accès

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord : jeux lancés depuis le lanceur d’Activités (fusée du salon vocal, salon texte, MP) | Puissance 4 et Échecs dans le catalogue natif de `ActivityLauncherModal` (onglet Jeux) | identique |
| 1.2 | Discord : permission « Utiliser les Activités » | même contrôle que J52 (`USE_EMBEDDED_ACTIVITIES`) | identique |
| 1.3 | Discord : rejoindre exige d’être dans le même salon vocal | règle J52 conservée | identique |
| 1.4 | Discord : message « Rejoindre » posté au lancement | carte d’invitation J52, boutons « Rejoindre » (joueur) et « Regarder » (spectateur) | identique |
| 1.5 | Chess in the Park : partie verrouillée par code de table | la session suit les droits du salon ; pas de code | adapté à rcord : l’accès est celui du salon, déjà contrôlé par les permissions |
| 1.6 | Chess in the Park : deux parties ouvertes au plus par personne | salon vocal : une activité à la fois (lancer un jeu par-dessus demande de remplacer l’activité en place) ; salon texte et MP : plusieurs tables, bornées par la limite de sessions J52 (`40120`) | adapté à rcord : limites de session J52 |
| 1.7 | Discord : lancer une autre activité remplace la sienne | pendant une manche où l’on joue, ouvrir ou lancer une autre activité est refusé (« Une partie est en cours… ») et « Quitter » demande de confirmer l’abandon | adapté à rcord : protège la place d’un joueur, qui perdrait sinon sa manche par abandon |

## 2. Salon d’avant-partie (lobby)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Chess.com : choix de la cadence avant la partie | l’hôte règle la cadence dans le salon ; les autres voient le réglage en direct | identique |
| 2.2 | Chess.com / Chess in the Park : couleur Blancs, Noirs ou Aléatoire | « Couleur de l’hôte » : Blancs, Noirs, Aléatoire | identique |
| 2.3 | Puissance 4 : qui commence | « Premier joueur » : Aléatoire, Hôte, Invité | identique |
| 2.4 | Séries | Partie unique, BO3, BO5 (les deux jeux) | adapté à rcord : demandé par le jalon, absent de Chess.com en direct |
| 2.5 | Partie amicale (Chess.com : non classée) | pas de classement ; options amicales « Reprise de coup » et « Nulles automatiques » | adapté à rcord : aucun classement Elo auto-hébergé |
| 2.6 | Lancer la partie | bouton « Lancer la partie » de l’hôte, actif avec exactement deux joueurs connectés | identique |
| 2.7 | Carte de résultat | option « Publier le résultat dans le salon » (activée par défaut) | adapté à rcord : demandé par le jalon |

## 3. Cycle de vie commun

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Serveur d’autorité : un coup invalide est refusé | toute action passe par `GameEngine::apply`, refus typé `GameError`, état inchangé (tests de propriétés) | identique |
| 3.2 | Pendules tenues par le serveur | horloge monotone côté serveur, temps restant et `server_now` envoyés, interpolation fluide côté client | identique |
| 3.3 | Abandon avec confirmation | bouton « Abandonner » puis confirmation | identique |
| 3.4 | Revanche en un clic | « Revanche » : les deux joueurs acceptent, couleurs ou premier joueur alternés, même session ; le score repart à 0–0 pour le nouveau match, les manches d’une série restant cumulées | adapté à rcord : le tableau suit le match (série BO3 ou BO5), notion absente de Chess.com |
| 3.5 | Spectateurs illimités en direct | spectateurs de la session J52, état projeté sans informations privées | identique |
| 3.6 | Reconnexion transparente | RESUME et F5 rendent l’état exact, l’historique complet et les pendules à jour | identique |
| 3.7 | Chess.com : abandon après déconnexion (minuteur de déconnexion) | grâce de reconnexion J52 de 30 s, puis la partie est perdue par abandon ; les pendules continuent ; dans un salon vocal, la place suit la connexion et non la présence vocale (un F5 ne fait pas perdre la partie) | adapté à rcord : la grâce J52 tient lieu de minuteur ; Discord retire d’une Activité qui quitte le vocal, rcord garde la place d’un joueur pour que F5 reste transparent |
| 3.8 | Inactivité | Échecs : pendule et minuteur du premier coup ; Puissance 4 : minuteur par tour, coup joué d’office puis défaite au deuxième dépassement consécutif | adapté à rcord : le coup d’office évite une défaite sur une seule absence |
| 3.9 | Fin de partie publiée | fiche de score postée au nom de l’hôte dans le salon de la partie, chat d’un salon vocal compris (résultat, raison, score de série, nombre de coups, « Revanche », « Regarder », « Exporter le PGN », « Copier le PGN ») ; jamais pour une partie annulée | adapté à rcord : demandé par le jalon |
| 3.10 | Bornes | 16 Kio par action, débit par participant J52, refus typés non limités à 1/s | identique |
| 3.11 | Annulation d’une manche dans une série | une manche annulée (premier coup non joué, « Annuler la partie ») après une manche déjà jouée compte comme un abandon de celui qui l’a provoquée | adapté à rcord : les séries BO3 et BO5 n’existent pas sur Chess.com ; sans cette règle, un joueur mené pourrait annuler pour échapper au score |
| 3.12 | Options d’un jeu | réglées par l’hôte dans le salon de partie, en direct ; les réglages génériques J52 (places, état) sont masqués et refusés (`40122`) pour un jeu | adapté à rcord : le moteur est seul maître des places et des phases |

## 4. Puissance 4

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Grille de 7 colonnes sur 6 rangées, deux joueurs, 21 jetons chacun | identique | identique |
| 4.2 | Victoire sur quatre alignés horizontalement, verticalement ou en diagonale | identique ; toutes les cases gagnantes sont renvoyées et surlignées | identique |
| 4.3 | Grille pleine sans alignement : nulle | identique | identique |
| 4.4 | Minuteur par tour (Board Game Arena) | 15 s, 30 s, 60 s ou Illimité | identique |
| 4.5 | Aperçu du jeton au-dessus de la colonne survolée | jeton fantôme au survol et au clavier, colonne pleine signalée | identique |
| 4.6 | Animation de chute | chute avec léger rebond, coupée sous `prefers-reduced-motion` | identique |
| 4.7 | Dernier coup, jetons gagnants, tableau de série, compteur de coups | identique | identique |
| 4.8 | Sons discrets | Web Audio : chute, victoire, nulle, temps bas ; coupure en un clic retenue | identique |

## 5. Échecs — règles

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Génération légale complète | générateur validé par perft (départ profondeur 4, Kiwipete 4, positions 3, 4, 4 miroir, 5) | identique |
| 5.2 | Roque des deux côtés, droits perdus au mouvement du roi ou de la tour, ou à la prise de la tour chez elle ; interdit en échec, à travers ou vers une case attaquée (FIDE 3.8.2) | identique | identique |
| 5.3 | Prise en passant au coup suivant seulement (FIDE 3.7.3), y compris clouage horizontal | identique | identique |
| 5.4 | Promotion en Dame, Tour, Fou ou Cavalier (FIDE 3.7.3.3–5) | identique, sélecteur ancré sur la colonne | identique |
| 5.5 | Mat, pat | identique | identique |
| 5.6 | Matériel insuffisant (FIDE 5.2.2) : R contre R, R+F contre R, R+C contre R, R+F contre R+F de même couleur de cases | identique | identique |
| 5.7 | Triple répétition et 50 coups : automatiques sur Chess.com, réclamables selon FIDE 9.2 et 9.3 | option « Nulles automatiques » (défaut, comme Chess.com) ; désactivée : réclamation « Réclamer la nulle » et fin d’office à 5 répétitions et 75 coups (FIDE 9.6) | identique |
| 5.8 | Temps écoulé : nulle si l’adversaire ne peut pas mater (FIDE 6.9, règle Chess.com) | identique ; R+C+C contre roi seul est nul, mais gagne si le camp tombé a d’autres pièces | identique |
| 5.9 | Proposition de nulle, acceptation, refus ; jouer un coup refuse | identique ; nouvelle proposition seulement après un coup adverse | identique |
| 5.10 | Annulation de la partie avant les premiers coups | « Annuler la partie » tant que le joueur n’a pas joué son premier coup | identique |
| 5.11 | Minuteur du premier coup : 15 s (bullet), 20 s (blitz), 60 s (rapide), sinon annulation | identique ; aucun minuteur sans pendule | identique |
| 5.12 | Reprise de coup (Chess.com : parties par correspondance seulement) | option amicale du lobby : demande, acceptation ou refus ; nouvelle demande après un nouveau coup | adapté à rcord : demandée par le jalon pour les parties en direct, réservée aux parties amicales |

## 6. Échecs — pendules

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Préréglages Bullet 1+0, 2+1 ; Blitz 3+0, 3+2, 5+0, 5+3 ; Rapide 10+0, 10+5, 15+10 | identique | identique |
| 6.2 | Partie sans pendule | « Sans pendule (amical) » | identique |
| 6.3 | Cadence personnalisée | minutes (1 à 180, par demi-minute) et incrément (0 à 60 s) bornés ; le serveur accepte de 30 s à 3 h | identique |
| 6.4 | Incrément Fischer ajouté après chaque coup | identique ; la pendule démarre après le premier coup de chaque camp | identique |
| 6.5 | Alerte de temps bas | pendule rouge et son sous 10 s | identique |
| 6.6 | Dixièmes de seconde sous 20 s | identique | identique |

## 7. Échecs — coups anticipés

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Coup anticipé pendant le tour adverse, aspect distinct | cases rouges, coup visible du seul joueur | identique |
| 7.2 | Jusqu’à 5 coups anticipés en file | identique | identique |
| 7.3 | Annulation par clic droit (ou Échap) | identique | identique |
| 7.4 | Joué d’office s’il est légal, sinon toute la file est annulée | identique | identique |
| 7.5 | Coût de 0,1 s par coup anticipé joué | identique | identique |
| 7.6 | Jamais visible de l’adversaire ni des spectateurs | `state_for` ne le projette qu’à son auteur (tests unitaires, de propriétés et e2e) | identique |
| 7.7 | Réglage « Activer les coups anticipés » | interrupteur dans les réglages de l’échiquier | identique |

## 8. Échecs — historique, revue et export

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 8.1 | Notation algébrique exacte (désambiguïsation, `+`, `#`, `=D`) | SAN produite par le serveur | identique |
| 8.2 | Notation figurine ou texte | réglage « Notation à figurines » | identique |
| 8.3 | Navigation : clic sur un coup, premier, précédent, suivant, dernier, flèches | identique, bandeau « Position historique — Revenir en direct » | identique |
| 8.4 | Pièces prises et avantage matériel (P=1, C/F=3, T=5, D=9) | identique | identique |
| 8.5 | Téléchargement du PGN avec en-têtes et temps de pendule | « Copier le PGN » et « Télécharger le PGN » : Event, Site, Date, Round, White, Black, Result, TimeControl, Termination, et `[%clk]` | identique |
| 8.6 | Copie du FEN | « Copier le FEN » de la position affichée (directe ou inspectée) | identique |
| 8.7 | Analyse par moteur après la partie | bilan calculé par le serveur (J58-HS-b) et écran « Bilan de la partie » ouvert depuis l’écran de fin et la carte du salon (J58-HS-c, détail en section 13) | identique |
| 8.8 | Classement Elo, parties classées | absent | adapté à rcord : instance auto-hébergée sans classement global |

## 9. Échecs — plateau et ergonomie

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 9.1 | Glisser-déposer et clic-clic (souris et tactile) | identique | identique |
| 9.2 | Contrôle au clavier | entrée dans l’échiquier au clavier (Tab) : flèches pour la case, Entrée ou Espace pour choisir puis jouer, Échap pour annuler ; après un clic de souris, les flèches parcourent l’historique comme sur Chess.com ; Puissance 4 : colonnes en tabulation itinérante, flèches, Début, Fin et touches 1 à 7 | adapté à rcord : Chess.com n’a pas de jeu au clavier, ajouté pour l’accessibilité |
| 9.3 | Cases marquées au clic droit, flèches au glisser droit (en L pour un cavalier), rouge par défaut, vert avec Maj, bleu avec Alt, jaune avec Ctrl (article 8568781) ; effacées au clic gauche ; locales | identique ; Cmd vaut Ctrl sur macOS ; marques jamais envoyées à l’adversaire | identique |
| 9.4 | Retourner l’échiquier | bouton « Retourner l’échiquier » et touche `X` | identique |
| 9.5 | Coordonnées a–h, 1–8 (Chess.com les inscrit dans les cases du bord) | en marge du plateau, côté du joueur, désactivables | adapté à rcord : lisibles et contrastées sur les trois thèmes de plateau et les six thèmes rcord, sans masquer les pièces |
| 9.6 | Pièces Staunton nettes, thèmes de plateau | pièces SVG originales de style Staunton ; thèmes Classique vert, Bois, Ardoise ; le cadre, les pendules et le panneau suivent les six thèmes rcord | adapté à rcord : trois thèmes au lieu du catalogue Chess.com, pièces dessinées pour rcord (pas celles de Chess.com) |
| 9.7 | Coups légaux (point sur case vide, anneau sur prise), case choisie, dernier coup, roi en échec | identique ; « Afficher les coups légaux » désactivable | identique |
| 9.8 | « Toujours promouvoir en Dame » | réglage proposé | identique |
| 9.9 | Sons : coup, prise, roque, échec, promotion, début et fin, temps bas | Web Audio, coupure retenue | identique |
| 9.10 | Annonce des coups aux lecteurs d’écran | `aria-live` : coup, échec, promotion, coups anticipés, fin de partie ; chaque coup de l’historique a un nom qui commence par sa notation visible | adapté à rcord : exigence d’accessibilité rcord |
| 9.11 | Mobile : plateau carré, pendules compactes | vue 390×844 : plateau carré pleine largeur, pendules et pièces prises compactes, historique déroulant | identique |
| 9.12 | Discussion pendant la partie | le salon texte ou vocal reste ouvert à côté de la scène | adapté à rcord : discussion du salon plutôt qu’une discussion de partie |

## 10. Interactions avec le reste de rcord

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 10.1 | Mode réduit et image dans l’image de l’Activité | ordinateur : vignette avec plateau miniature, résultat et pendules ; téléphone : bandeau réduit J52 (titre, agrandir, quitter) ; après F5, un joueur assis d’une manche en cours retrouve la scène agrandie, les autres la vignette | identique |
| 10.2 | Modération | fermeture de la session par l’hôte ou un modérateur (J52) | identique |
| 10.3 | Recherche et notifications | la carte de résultat est un message ordinaire, cherchable, qui suit les notifications du salon | identique |
| 10.4 | Mode streamer | aucune information privée dans l’état public des jeux | identique |

## 11. Mode solo contre un bot (J53b)

Sources ajoutées : `support.chess.com/en/articles/8614091` (jouer contre les bots : choix du bot, de la couleur et des options, parties jamais classées), `https://www.chess.com/announcements/view/new-vs-computer-taken-over-by-bots` (niveaux, reprises de coup et indices en mode amical), wiki de Stockfish `https://github.com/official-stockfish/Stockfish/wiki/UCI-&-Commands` (`UCI_LimitStrength`, `UCI_Elo` borné à 1320–3190 dans les versions récentes, `Skill Level` 0 à 20, `Threads`, `Hash`).

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 11.1 | Chess.com : « Jouer contre un bot » depuis le menu Jouer | « Adversaire : Humain ou Bot » dans le salon de partie des deux jeux ; une personne seule lance aussitôt | identique |
| 11.2 | Chess.com : choix de la couleur Blancs, Noirs, Aléatoire | identique | identique |
| 11.3 | Chess.com : bots de 250 à 3 200 Elo | 400 et 800 Elo (moteur maison en Rust), 1350, 1500, 1800, 2000 et 2400 Elo (Stockfish externe, `UCI_Elo`) | adapté à rcord : Stockfish ne descend pas sous 1320 Elo, les niveaux débutants sont maison |
| 11.4 | Bot indisponible | sans `stockfish` sur le serveur, les paliers Stockfish sont grisés avec « Nécessite Stockfish sur le serveur » ; jamais remplacés par le moteur maison | adapté à rcord : instance auto-hébergée, moteur externe facultatif |
| 11.5 | Partie non classée | aucune partie classée | identique |
| 11.6 | Reprise de coup en partie amicale | « Reprise de coup » acceptée d’office par le bot : vos deux derniers demi-coups sont annulés | identique |
| 11.7 | Proposition de nulle | le bot l’accepte s’il s’estime nettement moins bien (évaluation du moteur maison ou de Stockfish) | identique |
| 11.8 | Indices et entraîneur | absents | non fait : hors du jalon |
| 11.9 | Pendules, coups anticipés, abandon, revanche, export PGN | identiques à une partie entre humains ; le PGN nomme le bot (`Bot rcord (1800 Elo)`) | identique |
| 11.10 | Spectateurs | un spectateur peut regarder une partie contre un bot | identique |
| 11.11 | Puissance 4 contre l’ordinateur | quatre niveaux : Facile, Moyen, Difficile, Maître | adapté à rcord : référence Board Game Arena et applications Hasbro |
| 11.12 | Stockfish en panne en cours de partie | une seconde tentative, puis la partie est annulée (« le moteur du bot n’a pas répondu »), sans fiche de score | adapté à rcord : jamais de coup maison à la place d’un palier Stockfish |

## 12. Salle d’attente refondue (J58-HS-a)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 12.1 | Discord (design patterns) : comment jouer, sans encombrer | en-tête avec l’emblème du jeu, badges (2 joueurs, solo contre un bot possible, cadence ou temps par coup) et « Les règles en trois étapes » repliables, illustrées | identique |
| 12.2 | Gartic Phone : préréglages à côté des réglages libres | Échecs : Express (Blitz 3+2), Classique (Rapide 10+0), Match (10+5 au meilleur des 3), Amicale (sans pendule, reprise de coup) ; Puissance 4 : Express (15 s), Classique (30 s), Match (au meilleur des 3), Détente (sans limite) ; « Personnalisé » s’allume dès qu’un réglage s’en écarte | identique |
| 12.3 | Chess.com : cadences rangées par famille | familles Bullet, Blitz, Rapide, Amicale, Personnalisée en pastilles, puis les cadences de la famille ; forme libre (minutes et incrément) sous « Personnalisée » | identique |
| 12.4 | Choix de l’adversaire, du format, de la couleur, du premier joueur | pastilles segmentées au clavier (flèches, Début, Fin) | identique |
| 12.5 | Niveau du bot | Puissance 4 : quatre pastilles ; Échecs : sept niveaux dans un sélecteur rcord, les paliers Stockfish indisponibles grisés avec leur raison | identique |
| 12.6 | Thème du plateau | pastilles avec aperçu des deux couleurs de cases | identique |
| 12.7 | État « prêt » (absent de la page Discord) | « Je suis prêt » sur votre ligne, pastille animée, compteur ; jamais bloquant pour l’hôte | adapté à rcord : signal social sans figer une partie |
| 12.8 | Pied d’action | récapitulatif (« 10 min + 0 s (Rapide) · Partie unique · à deux joueurs ») et bouton principal fixés en bas, raison du blocage affichée à côté | identique |
| 12.9 | Mobile 390×844 | cartes empilées, pied fixe, cibles de 44 px | identique |
| 12.10 | Contrôles du navigateur | aucun `select`, case à cocher, bouton radio ni champ numérique natif dans les jeux, le lanceur et la scène | adapté à rcord : composants de la charte, mêmes dans les six thèmes |

## 13. Bilan de partie d’échecs (J58-HS-c)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 13.1 | Chess.com : bouton « Game Review » dans la fenêtre de fin | « Bilan de la partie » sur l’écran de fin (« Bilan de la dernière manche » dans une série), actif dès que la manche est archivée | identique |
| 13.2 | Chess.com : entrée depuis la liste des coups et l’archive | « Bilan » sur la carte de score du salon ou de la conversation, et carte « rcord://review/… » partagée | adapté à rcord : la carte de score tient lieu d’archive |
| 13.3 | Analyse rapide puis complète | lancement automatique en profil rapide, texte « Analyse Stockfish en cours : coup N / M » (« coup 1 / 18 » au début de la partie du scénario) et barre de progression en direct | identique |
| 13.4 | Moteur absent ou analyse partielle | message propre « Stockfish n'est pas installé sur ce serveur… », avertissement de bilan partiel, erreurs 403, 429, 503, 40144, 40145, 40146 (quatre bilans au plus en file ou en cours par personne, depuis J58-fix-a) et hors ligne avec « Réessayer » | adapté à rcord : moteur facultatif sur une instance auto-hébergée |
| 13.5 | Barre d’évaluation | verticale (horizontale sur téléphone), animée, valeur chiffrée (« -9.0 » après la gaffe du scénario, « M3 » pour un mat), retournée avec le plateau, annoncée en texte | identique |
| 13.6 | « Show Move Classification On Board » | badge SVG de la classe sur la case d’arrivée, icône, signe (`!!`, `!`, `?!`, `?`, `??`) et nom accessible, jamais la couleur seule | identique |
| 13.7 | « Show Arrows » : meilleur coup, visualisations du coach | flèche émeraude du meilleur coup, flèche du coup joué, flèche de la menace, chacune basculable et mémorisée sur l’appareil | identique |
| 13.8 | Pièces prises et avantage matériel | pièces prises et avantage (« +9 » après la prise de la Dame dans le scénario) dans le bandeau de chaque joueur | identique |
| 13.9 | Sons en avançant dans la partie | sons `chess.move`, `chess.capture`, `chess.castle`, `chess.check`, `chess.promote` en avançant, selon les préférences audio | identique |
| 13.10 | Précision, « Game Rating » par joueur | face-à-face Blancs contre Noirs : avatars, jauge de précision, performance estimée avec sa confiance, ACPL | identique |
| 13.11 | Note par phase | tableau Ouverture, Milieu de jeu, Finale, avec pastille et pourcentage par camp | identique |
| 13.12 | Décompte des classes | dix classes par camp, chaque compte annoncé « Gaffes des Blancs : 1, aller au coup » ; un clic saute au coup suivant de la classe | identique |
| 13.13 | Graphe d’évaluation cliquable | courbe SVG : marqueurs des coups notables, ligne du coup courant, infobulle au survol et au focus, clic et clavier pour sauter ; depuis J58-fix-c, chaque marqueur est un bouton nommé « Aller au coup … », atteint un par un aux flèches, Début et Fin, Entrée pour aller au coup | identique |
| 13.14 | Bulle du coach | carte du coach : ouverture ECO, badge, explication en français | adapté à rcord : texte sans avatar ni voix (pas de synthèse vocale embarquée) |
| 13.15 | « Show Moves », meilleure suite | « Voir la suite » joue la ligne du moteur coup par coup, bandeau « Variante suggérée », « Revenir à la partie » | identique |
| 13.16 | « Retry » | « Réessayer ce coup » sur imprécision, erreur, occasion manquée et gaffe : solution masquée, position avant l’erreur, indices progressifs (la pièce puis la solution), « Bravo, c'est le meilleur coup ! » ou « Presque, réessayez » | identique |
| 13.17 | Analyse libre | exploration au clic ou au clavier avec validation des coups légaux, fil d’Ariane, retour instantané | identique |
| 13.18 | Moments clés guidés | visite « Moments clés (1/6) » sur la partie du scénario, « Moment précédent », « Moment suivant », Échap pour en sortir | identique |
| 13.19 | Liste des coups annotée | deux colonnes Blancs et Noirs avec badges, défilement automatique vers le coup courant | identique |
| 13.20 | Raccourcis | ↑ et Origine, ←, Espace (lecture automatique), →, ↓ et Fin, F (retourner, comme Lichess) | identique |
| 13.21 | Export | copier ou télécharger le PGN annoté | identique |
| 13.22 | Partage du bilan | « Partager le bilan dans le salon » : carte avec les précisions, l’ouverture et le lien, après confirmation et contrôle du droit d’écrire ; jamais dans une conversation secrète | adapté à rcord : partage dans la discussion où la partie a eu lieu |
| 13.23 | Limites d’usage | aucun quota par jour ; dix lancements d’analyse par dix minutes et file d’analyse bornée | adapté à rcord : instance auto-hébergée sans abonnement |
| 13.24 | « Highlight Key Moves For », avatar et voix du coach, recommandations de cours, « Skills » | absents | adapté à rcord : pas de catalogue de cours ni de synthèse vocale ; les moments clés couvrent les deux camps |
| 13.25 | Analyse approfondie (« Deep », « Maximum ») | bouton « Lancer l’analyse approfondie » dans le panneau latéral du bilan une fois le bilan rapide prêt (profil `deep`, profondeur 20 par défaut) ; progression avec le bilan rapide gardé à l’écran ; refus en français (file pleine `40145`, 4 bilans par personne `40146`, Stockfish absent `40147`, partie trop longue ou sans coups `40144`, hors ligne, limite de requêtes) ; échec affiché avec « Relancer l’analyse approfondie » (J58-fix-c) | adapté à rcord : un seul niveau d’approfondissement, pas de « Maximum » |
| 13.26 | Mobile 390×844 | barre d’évaluation horizontale, panneau sous le plateau, cibles de 44 px | identique |
| 13.27 | Lichess « Learn from your mistakes », exercices tirés de ses propres parties | « Mes exercices » : chaque erreur, occasion manquée ou gaffe d’une partie analysée devient un exercice privé, revu après 1, 3, 7 et 21 jours, maîtrisé à quatre réussites de suite, retirable et exporté avec les données | adapté à rcord : révision espacée entre appareils, initiative à valider (section 8 d’`ETAT_PROJET.md`) |
| 13.28 | « Autoplay Show Moves » et « Delay Between Moves » | « Voir la suite » joue la ligne d’elle-même ; « Vitesse de lecture » Lente, Normale, Rapide (2 s, 1,2 s, 0,6 s par coup en lecture ; 1,5 s, 0,9 s, 0,45 s dans une variante), mémorisée sur l’appareil | adapté à rcord : trois crans au lieu d’un délai libre, lecture de la suite toujours automatique (Espace la met en pause) |
