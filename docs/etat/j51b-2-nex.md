# Jalon J51b-2 — Nex : économie, boutique, bourse et casino

4 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 9, 11 et 13). J51b-2 est la seconde passe de J51b. Elle repose sur le socle de J51a-1, le kit d’interface de J51a-ui, la règle des rôles de J51a-2 et le service de niveaux de J51b-1. La fiche de parité, marquée ligne par ligne, est `docs/parite/nex-rcord-economie-casino.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Base | `core/migrations.py`, `core/store.py` | Migration v5, précédée d’une copie de la base, avec onze tables : `eco_settings`, `eco_accounts`, `eco_transactions`, `shop_items`, `shop_inventory`, `temp_roles`, `market_assets`, `market_history`, `market_holdings`, `casino_stats` et `casino_games`. Des `CHECK` posent toutes les bornes : soldes de 0 à 10^12, `bet_min <= bet_max`, `crime_min <= crime_max`, type d’article et durée d’un rôle temporaire, quantités. Les onze tables sont dans `GUILD_TABLES` et suivent l’effacement d’un serveur. |
| Économie | `core/economy.py`, `core/economy_store.py` | Logique pure : métiers, niveaux, salaires, mini-événements pondérés, série du quotidien, amendes, montants (`2k`, `moitié`, `tout`). Le store fait chaque mouvement dans une transaction (`BEGIN IMMEDIATE`), qui lit, vérifie, écrit et journalise. Il ne descend jamais sous 0, plafonne à 10^12, garde la taxe détruite et le plafond glissant sur 24 h, et purge le journal après 90 jours. |
| Boutique | `core/shop_store.py`, `cogs/shop.py` | Catalogue de 50 articles au plus, avec un stock décrémenté par `UPDATE … WHERE stock > 0`. Inventaire, rôles temporaires prolongés au rachat, consommables. Le rôle est revérifié et donné après la transaction ; en cas d’échec, `refund` rend le solde, le stock et l’échéance précédente. Le retrait des rôles échus tourne toutes les 15 s, avec reprise après une erreur (délai croissant, 24 tentatives). |
| Bourse | `core/market.py`, `core/market_store.py`, `cogs/market.py` | Neuf actifs aux cours propres à chaque serveur, en arithmétique entière (cours ×10^4, quantité ×10^6). L’achat arrondit au-dessus et la vente au-dessous. Un relevé toutes les 30 min, avec événements (krach, envolée, stabilisation) et 48 points gardés ; un cours reste entre base/20 et base×20. |
| Graphique | `core/png_engine/chart.py`, `core/publish.py` | PNG de 900 × 440 : courbe, aire, grille à 5 lignes avec graduations, minimum et maximum marqués, variation en %, moyenne mobile sur 8 points. Les données sont lues sur la boucle et le rendu tourne dans un fil. `defer_public` et `publish` sont extraits de `cogs/levels.py` et partagés. |
| Casino | `core/casino.py`, `core/casino_store.py`, `cogs/casino.py` | Blackjack (deux jeux, croupier à 17), roulette à un zéro, machine à sous (espérance ≈ 0,89), pile ou face, course de 6 chevaux. Séquestre en base : `open` débite la mise, `advance` et `settle` réclament la partie par numéro de version, et `Stale` répond « déjà pris en compte ». Le balayage, toutes les 10 s, conclut le blackjack abandonné et la course interrompue, et rembourse la roulette et le duel expirés. |
| Commandes | `cogs/economy.py`, `cogs/shop.py`, `cogs/market.py`, `cogs/casino.py` | 29 sous-commandes : `/eco` (12), `/boutique` (5), `/bourse` (5), `/casino` (7). Panneau `/eco admin` à sept pages avec résumé, fenêtres de réglage et gestion des articles. Rubrique « Économie » de `/config voir`. |
| Raccords | `core/bank.py`, `core/host.py`, `core/sections.py`, `cogs/__init__.py`, `cogs/help.py`, `ui/palette.py`, `locales/*.json` | `Bank` réunit les quatre stores (`host.economy()`). `readable` formate les montants des erreurs dans la langue du serveur. Catégories « Économie » (💰) et « Casino » (🎰) du centre d’aide. 512 clés FR et EN. |

Le protocole, le serveur Rust et les SDK n’ont pas changé.

## Défauts trouvés et corrigés

| Défaut | Correction |
| --- | --- |
| Utiliser le dernier exemplaire d’un objet répondait « erreur inattendue » (`CHECK quantity BETWEEN 1 AND …`). | `take` supprime la ligne au dernier exemplaire au lieu de passer la quantité à 0. |
| L’invitation à un duel ne mentionnait pas l’adversaire dans le texte : il n’était pas notifié. | Le message porte `<@adversaire>`, seule mention autorisée ; le test réel vérifie `mentions`. |
| Le cog de la bourse tirait son propre générateur dans `host.randomness` au démarrage, ce qui décalait la suite partagée et cassait quatre tests du captcha. | La bourse utilise `host.randomness` directement. |
| L’enregistrement « Prix et stock » d’un article écrivait le prix avant de valider le stock : une mise à jour partielle restait possible. | Le stock est validé d’abord, puis le prix et le stock sont écrits dans une seule transaction. |
| Le travail annonçait une promotion en comparant le niveau après la mise à jour. | Le niveau est lu avant le travail. |
| Le dépôt était journalisé en positif : la somme du journal ne donnait plus le portefeuille. | Dépôt en négatif, retrait en positif ; un test vérifie que la somme du journal égale le portefeuille. |
| Le plafond d’un montant trop grand était mis en forme avant d’être levé, toujours en français. | La valeur brute est levée, puis mise en forme par `readable` dans la langue du serveur. |
| `tests/test_live_levels.py` (J51b-1) a échoué une fois : l’aide `card_for` fusionnait les pièces jointes relues dans l’événement du différé, sans boutons, quand le `GET` devançait `MESSAGE_UPDATE`. | L’aide reprend tout le message relu, qui porte aussi `app` ; même correction dans `tests/test_live_economy.py`. |

## Tests

- Unitaires, nouveaux fichiers :
  - `tests/test_economy.py` (19 tests). Couvre :
    - solde de départ journalisé ;
    - jamais négatif, plafond de 10^12, aussi au niveau des `CHECK` ;
    - journal complet ;
    - taxe détruite, plafond glissant sur 24 h, refus vers soi ou vers un robot ;
    - âge du compte et exemption des administrateurs ;
    - série du quotidien ;
    - promotions aux 10e, 20e… 90e travaux, et remise à zéro au changement de métier ;
    - salaires +5 % par niveau ;
    - fréquences et règles des mini-événements sur 20 000 tirages ;
    - crime, prison, vol ;
    - montants `2k`, `moitié`, `tout` ;
    - effacement des onze tables ;
    - commandes slash : quotidien et travail, boutons du profil, historique et classement, panneau `/eco admin` ouvert depuis `/config voir`.
  - `tests/test_shop.py` (14 tests). Couvre :
    - stock atomique, et achat sans argent qui ne change rien ;
    - contrôles des articles ;
    - prolongation et remboursement d’un rôle temporaire ;
    - consommables argent et prison ;
    - règle des rôles sensibles à la création ;
    - parcours ajouter, acheter, inventaire, utiliser, avec autocomplétion ;
    - consommable d’XP par le service de J51b-1 ;
    - filtre par catégorie ;
    - rôle refusé, donc remboursé (solde, stock, échéance) ;
    - rôle devenu sensible refusé avant le paiement ;
    - rôle permanent donné une fois ;
    - expiration après un redémarrage, et reprise puis abandon après 24 tentatives ;
    - gestion des articles depuis `/eco admin`.
  - `tests/test_market.py` (12 tests). Couvre :
    - six décimales au plus ;
    - achat arrondi au-dessus et vente au-dessous, sur 5 000 tirages ;
    - bornes des cours ;
    - 48 points à l’ouverture et après 60 relevés ;
    - ordres atomiques qui ne créent pas d’argent ;
    - achat par montant ;
    - patrimoine ;
    - PNG réel de 900 × 440 ;
    - `/bourse graphique` public, avec « Fermer » et texte alternatif ;
    - refus sans « Joindre des fichiers » ;
    - relevé périodique.
  - `tests/test_casino.py` (14 tests). Couvre :
    - règles du blackjack, de la roulette, de la machine et de la course ;
    - mise prélevée avant la partie, et double clic sans effet ;
    - doublement ;
    - blackjack abandonné conclu par le balayage ;
    - limites de mise et casino désactivé ;
    - pied de page « Jeu responsable » sur chaque fiche, éditions du balayage comprises ;
    - hub et fenêtre de mise ;
    - roulette remboursée ;
    - duel accepté, puis expiré et remboursé, puis refusé ;
    - cadence de la course (5 attentes de 1,2 à 1,5 s, 1 réponse et 5 éditions), et seconde course refusée dans le même salon ;
    - course conclue après un redémarrage ;
    - statistiques.
- Mis à jour :
  - `tests/test_storage.py` : migration v4 vers v5 avec copie préalable ;
  - `tests/test_commands.py` : nouvelles racines et plafonds de rcord (50 commandes, 25 sous-commandes, 10 options, 25 choix, 16 384 octets) ;
  - `tests/test_panels.py` : rubrique « Économie », 21 rubriques sur 25 au plus, catégories de l’aide ;
  - `tests/test_i18n.py` : familles de clés dynamiques ;
  - `tests/slash.py` : aide `autocomplete`.
- `NoPrefixSyntax` parcourt tout le catalogue.
- Réel, `tests/test_live_economy.py` : serveur éphémère, trois vrais comptes, Nex dans le même processus. Le scénario enchaîne :
  1. économie désactivée, puis activée par le panneau ;
  2. `/eco daily` public ;
  3. choix du métier par le menu, puis `/eco work` ;
  4. article à rôle sensible refusé ;
  5. `/boutique ajouter-article` (rôle temporaire, consommable), puis `/boutique acheter` : le rôle est réellement attribué ;
  6. `/boutique inventaire`, puis `/boutique utiliser` ;
  7. `/bourse acheter` par montant ;
  8. `/bourse graphique` : vrai PNG de 900 × 440 téléchargé, public, avec texte alternatif ;
  9. `/casino blackjack`, avec « Rester » s’il n’y a pas de blackjack d’emblée ;
  10. duel de pile ou face, avec la mention de l’adversaire, accepté par lui ;
  11. `/casino stats`.

  Durée : 14,5 s.
- Suite complète sous Python 3.11 sans Pillow, comme la CI, tests réels compris : 405 tests, 2 sautés, un échec (`card_for`, ci-dessus). Après la correction, `tests/test_live_levels.py` et `tests/test_live_economy.py` repassent (48,6 s). Avec Pillow 12.0.0 : `test_png` et `test_market`, 26 sur 26. Pyright strict : 0 erreur, en Linux et sous Windows.
- CI du commit du jalon `b08d627` : run `47415580359` **verte** : `rust` 1 164 tests passés, 1 ignoré, 36G libres en fin de job ; `sdk` : Nex 405 tests sous Linux, 5 sautés, `test_png` 14 avec Pillow, Pyright 0 erreur ; `deny` ×2. Les quatre tests réels n’y tournent pas (pas de binaire du serveur dans le job `sdk`), et le job ne lance avec Pillow que `test_png` : le graphique de la bourse rendu par Pillow n’est vérifié qu’en local (`test_market`).

## Initiatives

Bonus de série du quotidien.

- Problème réglé : sans incitation, la récompense quotidienne ne récompense pas la régularité.
- Où le trouver : dans `/eco daily`, une ligne « Série de n jour(s) : bonus de … ». Le réglage « Bonus par jour de série (%) » est sur la page **Revenus** de `/eco admin`.
- Ce qu’il fait : +10 % par jour consécutif par défaut, jusqu’à 7 jours ; la série se perd après 48 h.
- Comment le désactiver : régler le bonus à 0.

Aperçu avant un changement de métier.

- Problème réglé : changer de métier remet la progression à zéro, sans que le membre le sache.
- Où le trouver : `/eco metier`, puis un métier dans le menu.
- Ce qu’il fait : affiche le salaire au niveau 1 et au niveau 10, et prévient de la perte de niveau. Rien ne change avant « Prendre ce métier ».
- Comment le désactiver : pas de réglage, c’est une étape de confirmation. Pour la retirer, faire choisir le métier directement par la route `ecoj:take`.

Moyenne mobile et couleur de tendance sur le graphique.

- Problème réglé : sur 48 points bruités, la tendance se lit mal.
- Où le trouver : `/bourse graphique`, avec une courbe jaune et une légende « moyenne sur 8 points ». La courbe est verte en hausse et rouge en baisse.
- Comment le désactiver : pas de réglage ; retirer le tracé de `moving_average` dans `draw_chart`.

Gestion des articles depuis le panneau.

- Problème réglé : la consigne ne prévoit que `/boutique ajouter-article`. Un article mal saisi ne pourrait être ni corrigé, ni retiré.
- Où le trouver : `/eco admin`, page **Boutique**, puis un article.
- Ce qu’il fait : retirer de la vente ou remettre en vente, changer le prix et le stock, supprimer après confirmation.
- Comment le désactiver : pas de réglage ; les boutons n’agissent qu’à la demande d’une personne qui a « Gérer le serveur ».

## Choix pris sans question

1. L’économie est désactivée par défaut. La monnaie est 🪙, le solde de départ 500 et le quotidien 250 ; le casino et la bourse sont actifs dès que l’économie l’est.
2. Les cours de la bourse sont propres à chaque serveur.
3. L’âge de compte de `/eco pay` est celui du compte rcord, lu dans l’identifiant.
4. Un blackjack abandonné n’est pas remboursé : après 5 min sans coup, Nex reste et conclut.
5. Une roulette sans pari et un duel sans réponse sont remboursés au bout de 2 min. Une course interrompue par un redémarrage est conclue d’après le gagnant tiré au départ.
6. Le journal des mouvements est gardé 90 jours.
7. Un rôle vendu est vérifié avant le paiement, puis de nouveau avant d’être donné ; un échec rembourse tout. Le retrait d’un rôle échu est abandonné après 24 tentatives.
8. Le graphique est public, avec « Fermer », car une réponse éphémère ne porte pas de fichier (`40111`).
9. Les gains affichés comprennent la mise : ×2 rend la mise doublée.
10. Une commande refusée, par exemple quand l’économie est désactivée, déclenche quand même son délai. C’est la règle commune du registre de Nex.

## Non fait

- Essai réel par un humain : **non essayé**. Rien n’a été lancé à la main sur un vrai serveur.
- « Séparer » au blackjack : non fait, hors consigne.
- Retrait d’un rôle temporaire, balayage des parties expirées, relevé de la bourse et purge du journal : couverts par les tests unitaires seulement, avec une horloge simulée. Le test réel ne laisse passer ni 2 min, ni 30 min, ni une heure.
- Rendu du graphique : non mesuré sur le Pi.
