# Jalon J51a-1 — Nex : socle, moteur PNG et modération

3 décembre 2026. Détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 11 et 13). Première des deux passes de J51a : la sécurité (AutoMod, anti-raid, anti-nuke, captcha), l’accueil et les panneaux de rôles sont pour J51a-2.

## Ce qui a été livré

Paquet Python `bots/nex-rcord/nex_rcord/`, lancé par `python -m nex_rcord`. Dépendances : le SDK `sdk/python` (0.3) et la bibliothèque standard ; Pillow est facultatif.

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Démarrage | `__main__.py`, `app.py`, `core/config.py`, `core/instance.py` | Réglages depuis l’environnement et le `.env` du dossier de lancement ; journal tournant `logs/nex.log` (5 Mo × 5) qui masque jeton et clés ; arrêt propre sur Ctrl+C et SIGTERM. Codes de sortie : 0 arrêt, 1 erreur fatale, 2 configuration, 3 copie déjà lancée. |
| Base | `core/db.py`, `core/migrations.py`, `core/store.py`, `core/backup.py` | SQLite en WAL, `foreign_keys=ON`, `synchronous=NORMAL`, `PRAGMA optimize` à la fermeture. Schéma v1 migré automatiquement, copie avant migration. Sauvegarde à chaud atomique : fichier `.part`, `integrity_check`, rotation sur 7 jours qui garde toujours la plus récente. |
| Commandes | `core/commands.py`, `core/parsers.py`, `core/pipeline.py`, `core/errors.py` | Commandes hybrides (slash et préfixe `%`), cinq menus contextuels. Délais par commande (3 à 30 s, administrateurs exemptés). Gestionnaire d’erreurs éphémères. `DeadlineGuard`, qui diffère une réponse trop lente. Chaîne `on_message` dans l’ordre imposé, une étape en échec n’arrêtant pas les suivantes. Synchronisation des commandes par empreinte. |
| Permissions | `core/permissions.py`, `core/access.py`, `core/mentions.py` | Hiérarchie (supérieur, propriétaire, robot), aucune attribution automatique d’un rôle sensible, mentions de rôles et `@everyone` neutralisées. |
| Langues | `core/i18n.py`, `locales/fr.json`, `locales/en.json` | 330 clés FR et EN ; langue du serveur et langue personnelle, repli sur le français. |
| Traduction | `core/translate.py` | DeepL et LibreTranslate ; désactivée par défaut ; jamais de message chiffré. |
| PNG | `core/png_engine/` | Encodeur et décodeur zlib + struct, formes, dégradés, barres, cercles, courbes et bruit, police bitmap accentuée anticrénelée, carte 900×280, Pillow au pixel près s’il est installé. |
| Modération | `core/sanctions.py`, `core/scheduler.py`, `cogs/moderation.py`, `cogs/menus.py`, `cogs/config.py`, `cogs/general.py` | Seize sous-commandes `/mod`, casier numéroté, journal, MP, paliers, expiration, levée des bannissements temporaires persistante, `/config` et `/langue`. |
| Déploiement | `README.md`, `.env.example`, `deploy/nex-rcord.service` | PC et Raspberry Pi (systemd durci, données dans `/var/lib/nex-rcord`, pas de relance après le code 2, nouvel essai toutes les 30 s après le code 3), section « Qui lance Nex ? ». |

## Instance unique

- **Verrou du dossier de données** (`nex.lock`, `fcntl` ou `msvcrt`) : un second lancement sur le même dossier s’arrête avant d’ouvrir la base, avec le code 3.
- **Même jeton ailleurs** :
  - le serveur indique dans `READY` le rang de la session (`application.sessions`, ajout de J51a-1 dans `rcord-proto`, `gateway/bots.rs` et `gateway/connection.rs`) ;
  - Nex refuse de démarrer quand son premier `READY` vaut plus de 1, avant de traiter le moindre événement ;
  - une fermeture `4014` (deux sessions au plus par robot) mène au même code 3 (`GatewayFatalError.close_code`, renseigné par le SDK depuis ce jalon).
- **Test réel** : un jumeau lancé avec le même jeton s’arrête avec le code 3 et le message attendu ; l’original reste en vie ; un `%note` envoyé ensuite reçoit exactement une réponse et crée exactement un cas.

## Défauts trouvés par les tests et corrigés

| Défaut | Comment il est apparu | Correction |
| --- | --- | --- |
| La modification de la raison d’un cas expirait (9,5 s pour un délai de 5 s). | Test réel. Une trace a montré que l’envoi au salon du journal attendait la fenêtre REST du SDK (20 requêtes par 10 s) avant la réponse. | Réponse avant le journal. `DeadlineGuard` diffère toute réponse lente : réponse éphémère différée (`auto_defer`) pour une commande, un menu ou une fenêtre qui répond, mise à jour différée (`deferred_update_message`) pour un bouton ou une fenêtre ouverte depuis un message. Mode « fenêtre » pour un gestionnaire qui ouvre une fenêtre. |
| La fiche du cas n’était pas mise à jour après la fenêtre. | Test réel, une fois l’expiration réglée. Le serveur n’envoie pas `message` avec une soumission de fenêtre. | La fenêtre ne s’ouvre que depuis le bouton de la fiche : la soumission met toujours la fiche à jour. |
| `%clear 100` aurait envoyé 101 identifiants à la suppression groupée, plafonnée à 100 (400). | Relecture pour la fiche de parité. | Suppression par lots de 100 (`deletion_batches`), test unitaire. |
| Le modèle de MP déclarait 1500 caractères, au-delà du plafond de 1000 du SDK, ce qui faisait échouer la synchronisation des commandes. | Test des spécifications. | `TEMPLATE_MAX = 1000`. |
| Une erreur d’usage déclenchait le délai entre deux utilisations. | Test des commandes à préfixe. | Analyse avant le délai. |
| Un membre sans rôle et un rôle en position 0 étaient à égalité. | Test de hiérarchie. | Absence de rôle = −1, comme le serveur. |
| Libellés de permissions différents de ceux de rcord (« Gérer les rôles » au lieu de « Gérer les permissions »). | Rédaction du README. | Catalogue aligné sur `permissions.ts` de l’interface. |

## Tests

- **Unitaires** : 156 tests en 11 modules (`tests/`), plus le test réel.
  - Invariants : pas de `print`, pas d’import étoilé, aucun commentaire, `i18n` sans dépendance interne, graphe d’imports du cœur sans cycle, ordre explicite des cogs, texte sortant seulement par l’outbox, catalogues en LF.
  - Parité FR/EN des clés et des `{variables}`.
  - Analyseurs.
  - Ordre et isolement de la chaîne.
  - PNG : aller-retour, corruption, formes, accents, carte d’exemple écrite dans un dossier temporaire, moins d’une seconde, Pillow au pixel près.
  - Migrations et sauvegardes.
  - Modération : paliers, casier, numéros jamais réutilisés, hiérarchie, levée après redémarrage, lots de suppression.
  - Traduction contre des faux services HTTP.
  - Garde de délai, dont une erreur levée après le report d’une mise à jour : elle part en suivi éphémère, sans toucher au message cliqué (vrai `Interaction` du SDK).
  - Arrêt propre : une demande d’arrêt donne le code 0, « Nex stopped » et un verrou libéré. Les vrais SIGTERM et SIGINT, envoyés à un processus enfant, sont testés seulement sous Linux (en CI) : Windows ne sait pas les envoyer sans tuer le processus.
  - `.env` et fichiers livrés.
- **Test réel** (`tests/test_live.py`, 27 s) : un `rcord-server` éphémère, trois comptes et Nex comme processus séparé. Il parcourt dans l’ordre :
  - `/config logs` et les paliers ;
  - `/mod warn` ;
  - `/mod timeout` de « 1h30 », avec MP et raison au journal d’audit ;
  - `/mod case`, puis la fenêtre de modification et la mise à jour de la fiche ;
  - `/mod history` ;
  - `/mod untimeout` ;
  - `/mod lock` avec mentions neutralisées, membre refusé, refus de lancer une commande dans le salon verrouillé, puis `/mod unlock` depuis le salon du journal ;
  - « Signaler au staff », de la fenêtre jusqu’au journal ;
  - *Warn rapide*, de la fenêtre jusqu’au palier qui exclut 10 min ;
  - *Infos membre* ;
  - la carte PNG en pièce jointe (mêmes pixels après le réencodage du serveur) ;
  - un redémarrage sans resynchronisation ;
  - le jumeau refusé.
- **Python 3.13** : 157 tests, dont 1 sauté (le vrai signal, sous Windows).
- **Python 3.11** (`uv`) :
  - la suite complète avant les trois derniers tests : 154 tests, dont 1 sauté (Pillow absent de cet environnement) ;
  - ensuite `test_runtime` et `test_commands` : 38 tests, dont 1 sauté ;
  - `test_png` avec Pillow 12.0.0 (la version que la CI installe) : 14 tests.
- **Pyright strict** : 0 erreur, dans le dossier du robot (plateformes Windows et Linux) comme à la racine (`pyrightconfig.json` couvre désormais `bots/nex-rcord`).
- **CI** : job `sdk` étendu. Les tests unitaires tournent avec et sans Pillow, puis Pyright. Le test réel y est sauté, car ce job ne compile pas `rcord-server`.
  - Run `47104740654` vert : 157 tests sous Linux, dont l’arrêt par vrai SIGTERM et SIGINT ; 2 sautés : le test réel, et la comparaison Pillow avant son installation. Puis `test_png` avec Pillow 12.0.0 (14 tests) et Pyright à 0 erreur. Les jobs `rust` et `deny` sont verts.

## Mesures

| Moteur | Python | Premier rendu | Médiane de dix |
| --- | --- | --- | --- |
| Pur | 3.13 | 30 ms | 13 ms |
| Pur | 3.11 | 32 ms | 15 ms |
| Pillow | 3.13 | 72 ms (import compris) | 14 ms |

Carte 900×280 sur le PC de développement. Non mesurée sur un Raspberry Pi 4.

## Choix à valider

1. Python 3.11 minimum au lieu de 3.10 : le SDK 0.3 l’exige.
2. Fournisseur `google_web` reporté : point d’accès non publié et hors des conditions d’utilisation de Google.
3. `READY.application.sessions` ajouté au protocole pour détecter une seconde copie avant tout traitement. Le serveur n’en est pas changé autrement : deux sessions restent admises, la limite reste `4014`.
4. Le `.env` du dossier de lancement est lu par Nex, une variable d’environnement l’emportant. Sous systemd, la configuration vit dans `/etc/nex-rcord/nex.env` (`EnvironmentFile`). Pas de relance après le code 2. Après le code 3, nouvel essai toutes les 30 s (session d’avant une coupure de courant) et abandon après cinq échecs en cinq minutes.
5. Réponses différées automatiquement 1,5 s avant l’échéance. La fiche d’un cas est mise à jour avant l’écriture au journal ; ailleurs, le journal passe d’abord et le report tient le délai.
6. Signalements envoyés au salon du journal (demande du prompt), et non aux signalements natifs de rcord (`/guilds/{id}/reports`).
7. Dans un salon verrouillé, `unlock` se lance depuis un autre salon : rcord exige « Envoyer des messages » pour une interaction, comme Discord pour les commandes utilisateur.
8. Bannissement sans purge des messages (le `softban` purge) : hors du prompt.

## Initiatives (section 9 du prompt)

| Initiative | Problème résolu | Où la trouver | Comment la désactiver |
| --- | --- | --- | --- |
| `/config diagnostic` | Un module qui échoue faute d’intent ou de permission ne dit pas pourquoi. | Commande slash, réponse éphémère. | Ne pas la lancer ; elle ne change rien. |
| Garde de délai | Une interaction expire quand les écritures au journal saturent la fenêtre REST. | Automatique. | Aucun réglage. |
| Lecteur `.env` | Sans lui, le `.env.example` demandé ne servirait à rien sur un PC. | Dossier de lancement. | Ne pas créer de `.env`. |
| Échappement des mentions dans les raisons | Un `@everyone` glissé dans une raison de verrouillage pingait tout le serveur. | Automatique. | Aucun réglage. |
| Analyse avant le délai entre deux utilisations | Une faute de frappe bloquait la commande pendant le délai. | Automatique. | Aucun réglage. |
| Lots de suppression | Une suppression groupée au-delà de 100 messages échouait. | Automatique. | Aucun réglage. |
| Libellés de permissions alignés sur rcord | Les messages de Nex nommaient les permissions autrement que l’interface. | Automatique. | Aucun réglage. |
| `close_code` du SDK | Le code de fermeture fatale était perdu. | Automatique. | Aucun réglage. |

## Essais réels

Aucun. Ont seulement été vérifiés par des tests automatiques :

- Nex sur un vrai serveur avec de vraies personnes ;
- les menus contextuels depuis l’interface ;
- le Raspberry Pi (systemd, temps de rendu) ;
- DeepL et LibreTranslate réels ;
- une coupure réseau longue.
