# Fiche de parité : Nex, économie, boutique, bourse et casino (J51b-2)

Fiche du jalon J51b-2 (4 décembre 2026), écrite avant le code puis marquée ligne par ligne à la fin du jalon. Rien n’a été essayé par un humain : chaque ligne est vérifiée par des tests unitaires, et les parcours principaux par `tests/test_live_economy.py`. Nex (`bots/nex-rcord/`) est le robot communautaire francophone de rcord.

Discord n’a ni économie, ni boutique, ni bourse, ni casino natifs : ces fonctions viennent de robots (UnbelievaBoat, DraftBot, Dank Memer…). La référence fonctionnelle est donc la documentation officielle d’UnbelievaBoat, robot d’économie le plus répandu, et les règles de Discord qui encadrent ces usages (politique sur les jeux d’argent, interactions). Les contraintes du protocole de rcord (J50a, J50b) s’appliquent par-dessus.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (4 décembre 2026)

- UnbelievaBoat, liste des commandes. Points retenus :
  - `money` (solde et place au classement), `deposit` et `withdraw` (montant ou `all`), `give-money` (virement entre membres) ;
  - `leaderboard` trié par liquide, banque ou total ;
  - commandes d’administration : `add-money`, `remove-money`, `set-start-balance`, `maximum-balance`, `set-currency`, `money-audit-log` ;
  - réglages des revenus et des jeux : `set-bet-limit` (mise minimale et maximale), `set-cooldown`, `set-payout`, `set-fail-rate`, `set-fine-amount`, `set-fine-type`, `set-game-cooldown` ;
  - jeux : `blackjack`, `roulette`, `slot-machine`, `cock-fight`, `russian-roulette`, `higher-lower`.

  https://unbelievaboat.com/commands
- UnbelievaBoat, « Configuring ». Points retenus :
  - délai minimal des revenus : 30 s ;
  - `work` : 20 à 250, une fois par heure ;
  - `crime` : 300 à 900, 50 % d’échec, amende de 10 à 20 %, toutes les 2 h ;
  - `rob` : échec entre 20 et 80 % selon la fortune des deux membres, amende comme `crime`, toutes les 12 h ;
  - mise minimale de 100 par défaut, sans maximum.

  https://faq.unbelievaboat.com/getting-started/configuring
- UnbelievaBoat, « Server Shop ». Article avec nom, prix, icône et catégorie ; action « donner des rôles » ; objet de collection (inventaire, non utilisable) ; caisse mystère (objet utilisable à gain aléatoire) ; stock limité ; conditions d’achat. https://faq.unbelievaboat.com/guides/economy/server-shop/
- UnbelievaBoat, « Timed Roles ». Rôle retiré automatiquement au bout de sa durée, donné à l’achat, achat bloqué tant que le rôle est détenu dans leur exemple. https://faq.unbelievaboat.com/guides/economy/timed-roles/
- UnbelievaBoat, jeux. Points retenus :
  - mise prise sur le liquide ;
  - blackjack : tirer, rester, doubler sur les deux premières cartes, séparer ; le croupier tire jusqu’à 17 ; gain 1 pour 1, blackjack 3 pour 2, égalité rendue ; partie expirée après 5 min sans coup, mise perdue ;
  - roulette à un zéro : rouge, noir, pair, impair et moitiés paient ×2, numéro ×36 (mise comprise) ;
  - machine à sous : trois symboles alignés, multiplicateurs par symbole affichés par un bouton « Payouts ».

  https://faq.unbelievaboat.com/games/overview/ · https://faq.unbelievaboat.com/games/blackjack/ · https://faq.unbelievaboat.com/games/roulette/ · https://faq.unbelievaboat.com/games/slot-machine/
- Discord, « Gambling Policy Explainer » (15 mars 2024). Est interdit un pari de valeur réelle, avec des gains de valeur réelle, au résultat surtout dû au hasard et prohibé par la loi applicable ; une monnaie virtuelle compte si elle a une valeur marchande réelle ou s’échange contre de l’argent. La page ne parle ni de jeu simulé sans valeur, ni de « jeu responsable ». https://discord.com/safety/gambling-policy-explainer
- Discord, réception des interactions : jeton valable 15 minutes, première réponse sous 3 secondes, réponse éphémère, édition de la réponse d’origine. https://docs.discord.com/developers/interactions/receiving-and-responding
- Protocole rcord :
  - `docs/protocol/rest-api.md` : 50 commandes par robot, 25 sous-commandes par groupe, 10 options par commande, 16 384 octets d’options par commande ; réponse éphémère avec fichier refusée en `40111` ; MP de robot en texte seul ; fenêtre REST des robots de 20 requêtes par 10 s ; 10 interactions par 10 s et par personne ;
  - attribution de rôle soumise à `MANAGE_GUILD`, à la hiérarchie et aux permissions du rôle (`crates/rcord-server/src/api/roles.rs`, règle reprise par `core/assign.py`).
- Fiches du dépôt : `docs/parite/nex-rcord-socle-moderation.md` (J51a-1), `docs/parite/nex-rcord-presentation.md` (J51a-ui), `docs/parite/nex-rcord-securite-accueil.md` (J51a-2) et `docs/parite/nex-rcord-niveaux.md` (J51b-1).

## Choix notés avant le code

1. Les cours de la bourse sont **propres à chaque serveur** : la consigne demande une économie isolée par serveur, et un marché commun laisserait les membres d’un serveur faire bouger les cours d’un autre.
2. L’« âge de compte » de `/eco pay` est l’âge du **compte rcord** de l’expéditeur, lu dans son identifiant (horodatage du snowflake), comme l’âge de compte de l’anti-raid de J51a-2.
3. Une partie de blackjack abandonnée **n’est pas remboursée** : après 5 minutes sans coup, Nex reste à votre place et conclut la partie. Rembourser permettrait d’annuler une main perdante en la laissant expirer ; UnbelievaBoat garde la mise.
4. Une roulette ouverte sans pari, une invitation à un duel sans réponse et une course interrompue par un redémarrage sont **remboursées ou conclues** par un balayage périodique de la base : la mise est en séquestre dans SQLite et non en mémoire.

## 1. Points d’entrée

- [x] Groupes de commandes slash `/eco`, `/boutique`, `/bourse` et `/casino`, largement sous les plafonds (25 sous-commandes par groupe, 50 commandes par robot, 10 options par commande). — **adapté à rcord** : quatre groupes slash (29 sous-commandes ; 15 commandes enregistrées pour tout Nex, menus contextuels compris) au lieu des commandes à plat d’UnbelievaBoat, pour tenir sous les 50 commandes par robot ; plafonds vérifiés par `test_specs_fit_the_limits_of_rcord`.
- [x] Panneau d’administration `/eco admin`, multi-pages avec un résumé, réservé à « Gérer le serveur ». — **adapté à rcord** : UnbelievaBoat se règle par commandes et par un tableau de bord web ; Nex n’a pas de site, tout passe par un panneau à sept pages modifié sur place.
- [x] Rubrique « Économie » de `/config voir`, qui ouvre le même panneau, modifiable sur place. — **adapté à rcord** : propre à Nex, demandé par la consigne ; ouvre le même panneau.
- [x] Catégories « Économie » et « Casino » du centre d’aide `/help`, avec la fiche de chaque commande. — **identique** au centre d’aide de Nex (J51a-ui).
- [x] Aucune commande à préfixe (`NoPrefixSyntax`). — **adapté à rcord** : UnbelievaBoat garde un préfixe ; Nex est 100 % slash depuis J51a-ui.
- [x] Textes en français (vouvoiement) et en anglais, mêmes clés. — **identique** : parité vérifiée par `test_i18n`.

## 2. Portefeuille, banque et revenus

- [x] Comptes isolés par serveur : portefeuille et banque, jamais négatifs, plafonnés à 10^12. — **adapté à rcord** : UnbelievaBoat laisse un solde passer sous zéro après une amende ; ici l’amende est un pourcentage du liquide, le solde ne descend jamais sous 0, et un `CHECK` de la base le garantit.
- [x] Solde de départ réglable. — **identique** (`set-start-balance`), 500 par défaut.
- [x] `/eco profil` : portefeuille, banque, patrimoine, métier et niveau, place au classement, prison ; boutons de dépôt et de retrait. — **identique** à `money`, avec en plus le métier et la prison (consigne).
- [x] `/eco deposer` et `/eco retirer`, montant ou « tout ». — **identique** (`deposit`, `withdraw`), avec aussi `moitié` et les suffixes `k` et `m`.
- [x] `/eco daily` : récompense quotidienne réglable. — **adapté à rcord** : UnbelievaBoat n’a pas de quotidien (il passe par des revenus de rôles) ; la consigne le demande. Bonus de série en initiative.
- [x] `/eco work` : métiers, un niveau tous les 10 travaux jusqu’au niveau 10, +5 % de salaire par niveau, remise à zéro au changement de métier, message de promotion. — **adapté à rcord** : `work` d’UnbelievaBoat n’a pas de métier ; métiers à niveaux demandés par la consigne.
- [x] Mini-événements de `/eco work` : pourboire, prime, salaire doublé, mauvaise journée, amende. — **adapté à rcord** : demandés par la consigne.
- [x] `/eco metier` : choix du métier. — **adapté à rcord** : demandé par la consigne, avec un aperçu du salaire en initiative.
- [x] `/eco crime` : gain risqué, ou saisie et prison ; taux d’échec, gains et amende réglables. — **identique** pour le gain (300 à 900), l’échec (50 %) et l’amende (15 %) ; la prison est **adaptée** (consigne).
- [x] `/eco rob` : vol d’une fraction du portefeuille d’un membre, ou amende et prison ; la banque protège. — **adapté à rcord** : chance de réussite fixe et réglable (40 %) au lieu d’un taux qui dépend des deux fortunes, plus lisible ; un membre avec moins de 100 en poche ne peut pas être volé.
- [x] Délais de chaque revenu réglables, 30 s au minimum. — **identique**, avec 7 jours au plus.
- [x] Prison : plus de travail, de crime ni de vol jusqu’à la libération. — **adapté à rcord** : absente d’UnbelievaBoat, demandée par la consigne.
- [x] Journal `transactions` de chaque mouvement ; `/eco historique` paginé. — **adapté à rcord** : `money-audit-log` d’UnbelievaBoat est réservé au staff ; ici chaque membre lit ses mouvements, gardés 90 jours.
- [x] `/eco classement` par patrimoine (portefeuille + banque + valeur du portefeuille boursier). — **identique** au classement total, avec la valeur des placements en plus.

## 3. Virements

- [x] `/eco pay` : virement du portefeuille vers un membre. — **identique** (`give-money`).
- [x] Refus vers soi-même et vers un robot. — **identique**.
- [x] Taxe facultative en %, détruite. — **adapté à rcord** : demandée par la consigne, 0 % par défaut.
- [x] Plafond glissant sur 24 h. — **adapté à rcord** : demandé par la consigne, sans plafond par défaut.
- [x] Âge minimal du compte de l’expéditeur, administrateurs exemptés. — **adapté à rcord** : âge du compte rcord lu dans l’identifiant (choix 2), aucune exigence par défaut.

## 4. Boutique et inventaire

- [x] `/boutique voir` : articles par catégorie, filtre et autocomplétion. — **identique**.
- [x] `/boutique acheter` avec autocomplétion des articles. — **identique**.
- [x] `/boutique ajouter-article` : nom, prix, catégorie, description, stock, type. — **adapté à rcord** : une commande à options au lieu de l’assistant pas à pas ; pas d’icône, les commandes slash de rcord n’ayant pas d’option d’emoji libre.
- [x] Stock limité décrémenté atomiquement. — **identique**.
- [x] Objet simple (de collection) dans l’inventaire. — **identique**.
- [x] Rôle permanent donné à l’achat. — **identique**, refusé si le membre l’a déjà.
- [x] Rôle temporaire donné à l’achat, retiré à l’échéance, prolongé par un nouvel achat, échéance gardée en base et tenue après un redémarrage. — **adapté à rcord** : un nouvel achat prolonge l’échéance au lieu d’être bloqué (consigne).
- [x] Consommables : XP (service de niveaux de J51b-1), argent entre un minimum et un maximum, sortie de prison. — **adapté à rcord** : l’argent tiré au hasard reprend la caisse mystère ; l’XP et la sortie de prison sont propres à Nex (consigne).
- [x] `/boutique inventaire` et `/boutique utiliser`. — **identique**.
- [x] Rôle vendu validé à la création (règle J51a-2), revérifié à l’attribution, remboursement automatique (solde et stock) en cas d’échec. — **adapté à rcord** : règle de délégation de rcord (`MANAGE_GUILD`, hiérarchie, permissions du rôle) et refus des rôles sensibles de J51a-2.
- [x] Gestion des articles (activer, réapprovisionner, supprimer) depuis le panneau d’administration. — **identique** à `edit-item` et `remove-item`, par le panneau plutôt que par commandes.

## 5. Bourse virtuelle

- [x] Neuf actifs : `BTC`, `ETH`, `DOGE`, `SOL`, `XRP`, `ADA`, `NEX`, `GOLD`, `OIL`. — **adapté à rcord** : aucune référence Discord ni UnbelievaBoat ; fonction propre à Nex, demandée par la consigne. Cours simulés, propres à chaque serveur (choix 1).
- [x] `/bourse marche`, `/bourse acheter`, `/bourse vendre`, `/bourse portefeuille`, `/bourse graphique`. — **adapté à rcord** : propre à Nex (consigne).
- [x] Achats et ventes sans fraction gratuite ni arrondi abusif. — **adapté à rcord** : arithmétique entière (6 décimales de quantité, 4 de cours), achat arrondi au-dessus, vente au-dessous.
- [x] Événements de marché périodiques (krach, envolée, stabilisation). — **adapté à rcord** : propre à Nex (consigne), environ un relevé sur huit.
- [x] Historique glissant de 48 points par actif. — **adapté à rcord** : propre à Nex (consigne), un point toutes les 30 min.
- [x] `/bourse graphique` : PNG lisible publié dans le salon (courbe, grille, minimum et maximum, variation en %), jamais en éphémère (`40111`). — **adapté à rcord** : public par contrainte (`40111`), avec « Fermer » et un texte alternatif ; moyenne mobile et couleurs de tendance en initiative.

## 6. Casino

- [x] Monnaie virtuelle seulement, sans valeur réelle. — **identique** à la politique de Discord : rien ne s’achète ni ne se revend.
- [x] Pied de page « Jeu responsable » sur toutes les fiches du casino. — **adapté à rcord** : demandé par la consigne ; la politique de Discord n’en parle pas.
- [x] Mises minimale et maximale réglables par serveur. — **identique** (`set-bet-limit`), de 10 à 100 000 par défaut au lieu de 100 sans maximum.
- [x] Mise débitée avant la partie, gains et statistiques crédités atomiquement, double clic sans effet. — **identique** ; séquestre en base, partie réclamée par numéro de version.
- [x] `/casino menu` : hub des jeux. — **adapté à rcord** : propre à Nex (consigne), avec règles et table des gains.
- [x] Séparer une paire au blackjack — **identique** depuis J51e : une séparation par partie sur deux cartes de même valeur, mise doublée dans la transaction du changement d’état, as séparés servis d’une carte, 21 après séparation payé 1 pour 1 (`docs/parite/j51e-mise-a-niveau-nex.md`, E1 et E2).
- [x] `/casino blackjack` : tirer, rester, doubler (débit vérifié du supplément). — **identique** (croupier à 17, ×2, blackjack ×2,5, égalité rendue) ; partie abandonnée conclue par Nex (choix 3).
- [x] `/casino roulette` : couleur, parité ou numéro. — **identique** (un zéro, ×2, ×36), avec aussi manque et passe.
- [x] `/casino machine` : rouleaux et table des gains. — **identique** ; table toujours affichée au lieu d’un bouton « Payouts ».
- [x] `/casino pile-ou-face` : seul ou en duel tout-ou-rien (accepter, refuser, remboursement au refus ou à l’expiration). — **adapté à rcord** : propre à Nex (consigne) ; l’adversaire est mentionné et seul lui peut accepter ou refuser.
- [x] `/casino course` : course animée par éditions, cadence bornée, une course à la fois par salon. — **adapté à rcord** : remplace le combat de coqs, demandé par la consigne ; 5 images à 1,2–1,5 s d’intervalle.
- [x] `/casino stats` : parties, victoires, ratio, total misé, gains nets, plus gros gain. — **adapté à rcord** : propre à Nex (consigne).

## 7. États, limites et interactions

- [x] Économie désactivée : refus clair, invitation à l’activer. — **identique**.
- [x] Solde insuffisant, délai en cours, prison, stock épuisé, article inconnu : refus avec la cause et le remède. — **identique**.
- [x] Panneau d’un autre membre ou expiré : refus (identifiants scellés de J51a-ui). — **identique**.
- [x] Effacement des données du serveur et purge à 30 jours après départ : toutes les tables de l’économie. — **identique** : les onze tables sont dans `GUILD_TABLES` et suivent l’effacement (`test_erasing_a_server_removes_every_economy_row`).
- [x] MP envoyés par Nex en texte seul. — **identique** : ces modules n’envoient aucun MP.
- [x] Fenêtre REST des robots respectée par la course. — **adapté à rcord** : 6 requêtes par course, 2 courses au plus en même temps, sous les 20 requêtes par 10 s.
