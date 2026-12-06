# Fiche de parité : Nex, socle, moteur PNG et modération (J51a-1)

Fiche du jalon J51a-1 (3 décembre 2026). Nex (`bots/nex-rcord/`) est le robot communautaire francophone de rcord. Discord n’a ni avertissements, ni casier, ni bannissement temporaire natifs : pour ces fonctions, la référence est celle des robots de modération du marché (MEE6, DraftBot, Dyno, Carl-bot), adossée à ce que l’API de Discord permet. Pour l’exclusion temporaire, le bannissement, la hiérarchie, le mode lent, la suppression en masse et les menus contextuels, la référence est Discord lui-même.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

## Sources consultées (3 décembre 2026)

- Guild Resource (Modify Guild Member, `communication_disabled_until` jusqu’à 28 jours, `MODERATE_MEMBERS`, 403 sur un administrateur ou le propriétaire ; Create Guild Ban, `delete_message_seconds` de 0 à 604800, `X-Audit-Log-Reason`) : https://docs.discord.com/developers/resources/guild
- Audit Logs Resource (raison de 1 à 512 caractères par `X-Audit-Log-Reason`) : https://docs.discord.com/developers/resources/audit-log
- Message Resource (Bulk Delete Messages, 2 à 100 identifiants, 400 au-delà de 14 jours, `MANAGE_MESSAGES`) : https://docs.discord.com/developers/resources/message
- Channels Resource (`rate_limit_per_user` de 0 à 21600 s ; Edit Channel Permissions) : https://docs.discord.com/developers/resources/channel
- Permissions (hiérarchie des rôles, un robot n’agit que sur un membre dont le rôle le plus haut est sous le sien ; « Timeout Members ») : https://docs.discord.com/developers/topics/permissions
- Application Commands (commandes utilisateur et message, sans description ni option, 15 par type ; « A user must have permission to send text messages in the channel they invoke a user command in ») : https://docs.discord.com/developers/interactions/application-commands
- Using Apps on Discord (clic droit › Applications sur un membre ou un message) : https://support.discord.com/hc/en-us/articles/21334461140375-Using-Apps-on-Discord
- Role Management 101 (rôle égal ou supérieur intouchable, pouvoirs du propriétaire) : https://support.discord.com/hc/en-us/articles/214836687-Role-Management-101
- Slowmode FAQ (de 5 s à 6 h) : https://support.discord.com/hc/en-us/articles/360016150952-Slowmode-FAQ
- Auto Moderation in Discord (effets d’une exclusion temporaire, « Remove Timeout ») : https://discord.com/safety/auto-moderation-in-discord
- MEE6, extension Moderator (`/warn`, `/infractions`, actions automatiques classées par gravité) : https://wiki.mee6.xyz/plugins/moderator
- FlaviBot, réglages de modération (journal, MP, expiration des avertissements de 1 à 365 jours, avertissements expirés gardés dans l’historique) : https://flavibot.xyz/docs/modules/moderation/03-settings
- Fiches du dépôt : `docs/parite/api-bots-v3.md` (J50a) et `docs/parite/sdk-0.3.md` (J50b).

## 1. Lancement, configuration et instance

- [x] Lancement par une commande, variables d’environnement pour le jeton et l’adresse. — **identique** aux robots auto-hébergés (`python -m nex_rcord`, `NEX_TOKEN`, `NEX_INSTANCE_URL`, `NEX_DATA_DIR`) ; `.env` du dossier de lancement lu sans dépendance, la variable d’environnement l’emporte.
- [x] Arrêt propre sur Ctrl+C et SIGTERM. — **identique**.
- [x] Synchronisation des commandes seulement quand elles changent. — **identique** à la recommandation de Discord ; empreinte stockée en base, journal « nothing to synchronise » sinon.
- [x] Un seul processus par jeton. — **adapté à rcord** : Discord limite les démarrages de session mais laisse deux processus coexister. Nex refuse le second lancement, par le verrou du dossier de données et par le nombre de sessions annoncé dans READY (ajout J51a-1 côté serveur). Le refus arrive avant tout traitement, avec le code de sortie 3. Le code 4014 est traité de même.
- [x] Python 3.10+ demandé. — **adapté à rcord** : Python 3.11 minimum, parce que le SDK `rcord_bot` 0.3 l’exige ; Raspberry Pi OS Bookworm le fournit.
- [x] `/config` réservé à « Gérer le serveur », réponses éphémères, valeurs validées. — **identique** aux tableaux de bord des robots, en commandes.
- [x] Rôles modérateurs qui ouvrent la modération mais jamais `/config`. — **identique** (rôles « Moderator » de MEE6 et Dyno).
- [x] `/config diagnostic` : intents et permissions du robot, module par module. — **adapté à rcord** (initiative) : remplace la page « permissions manquantes » des tableaux de bord web.
- [x] Effacement des données du serveur par le propriétaire, en deux étapes ; purge 30 jours après le départ. — **adapté à rcord** : vie privée d’une instance auto-hébergée, sans tableau de bord web.

## 2. Commandes et contexte

- [x] Toutes les commandes en slash. — **adapté à rcord** (J51a-ui) : les commandes à préfixe, leurs alias et leur réglage par serveur sont retirés ; la colonne du réglage est supprimée par la migration v2 de Nex, après copie de la base. Discord pousse les robots vers les commandes d’application et réserve le contenu des messages à un intent privilégié ; la seule syntaxe affichée est la syntaxe slash.
- [x] Plusieurs membres pour un avertissement. — **identique** à l’ergonomie des robots en slash : `/mod warn` prend `membre1` (obligatoire) à `membre5` ; les doublons sont ignorés, un échec sur un membre n’empêche pas les autres.
- [x] Durées courtes saisies en texte (`10m`, `2h`, `7d`, `1h30`, `2j`, `1sem`). — **identique** aux robots (MEE6, Carl-bot).
- [x] Délais entre deux utilisations (3 à 30 s), administrateurs exemptés ; une erreur d’usage ne déclenche pas le délai. — **identique**.
- [x] Messages d’erreur éphémères et compréhensibles dans la langue du membre. — **identique**.
- [x] Mentions de rôles et `@everyone` neutralisées par défaut. — **identique** à `allowed_mentions` de Discord ; rcord n’ayant pas `allowed_mentions` côté robot, Nex échappe les mentions avant l’envoi.
- [x] Réponse dans les délais : une réponse trop lente est différée automatiquement (éphémère pour une réponse, mise à jour différée pour un bouton ou une fenêtre ouverte depuis un message). — **identique** aux robots, qui appellent `defer` ; Nex le fait seul, 1,5 s avant l’échéance.
- [x] Limites de débit du serveur respectées (nouvel essai après un 429 selon `retry_after`). — **identique** (assuré par le SDK).
- [x] Rcord exige « Envoyer des messages » pour lancer une interaction dans un salon. — **identique** à la règle de Discord pour les commandes utilisateur. Conséquence : dans un salon verrouillé, `/mod unlock salon:#salon` se lance depuis un autre salon (README).

## 3. Menus contextuels

- [x] Cinq menus : *Infos membre*, *Casier*, *Warn rapide* (membre), *Signaler au staff*, *Infos / Traduire message* (message). — **identique** à « Applications » de Discord ; noms fixes, sans description.
- [x] *Warn rapide* : fenêtre de raison, puis le même moteur que `/mod warn` (paliers, journal, MP). — **identique**.
- [x] *Signaler au staff* : fenêtre de raison, puis un signalement dans le salon du journal (signaleur, salon, auteur, extrait, identifiant du message). — **adapté à rcord** : rcord a aussi des signalements natifs (`/guilds/{id}/reports`), mais le prompt demande le salon du staff ; sans salon du journal, Nex refuse et le dit.
- [x] *Infos / Traduire message* : informations seules sans fournisseur. — **identique**.
- [x] Sur mobile : appui long sur le membre ou le message. — **identique**, assuré par le client rcord (J50a).

## 4. Sanctions

- [x] Avertissement (plusieurs membres), retrait (`unwarn` avec autocomplétion), effacement (`clearwarns`, l’historique reste). — **identique** à MEE6 (`/warn`, `/infractions`, `/clear-all-infractions`).
- [x] Exclusion temporaire de 10 s à 28 jours, 1 h par défaut ; levée. — **identique** : 28 jours est le plafond de l’API, le client Discord propose jusqu’à 1 semaine.
- [x] Expulsion. — **identique**.
- [x] Bannissement définitif ou temporaire (`/mod ban membre:@x duree:7d`) ; levée automatique qui survit au redémarrage et ouvre un cas `unban`. — **identique** aux robots (Discord n’a pas de bannissement temporaire natif).
- [x] Choix de la purge des messages au bannissement (`delete_message_seconds`, de 0 à 7 jours). — **identique** : option `supprimer_messages` de `/mod ban`, livrée en J51a-2 (ligne corrigée en J51e, qui ajoute le MP à l’avertissement, les filtres de `/mod clear` jusqu’à 500 messages et la protection des messages épinglés, `docs/parite/j51e-mise-a-niveau-nex.md`, S1 à S3).
- [x] Softban (bannir puis débannir pour purger les messages récents). — **identique** (Dyno, Carl-bot).
- [x] Débannissement avec autocomplétion des bannis. — **identique**.
- [x] Note de modération, jamais envoyée au membre. — **identique** (Carl-bot `note`).
- [x] Raison inscrite au journal d’audit par `X-Audit-Log-Reason`. — **identique** ; 500 caractères au plus côté Nex, 512 côté Discord.
- [x] MP avant expulsion, bannissement, softban et exclusion temporaire, réglable, avec modèle ; un MP refusé n’empêche pas la sanction. — **identique** (FlaviBot, Dyno).
- [x] Hiérarchie : ni un supérieur de l’auteur, ni le propriétaire, ni le robot, ni un membre au-dessus du robot ; rôle égal refusé. — **identique** (Role Management 101). Un rôle en position 0 l’emporte sur l’absence de rôle, comme le serveur rcord.
- [x] Permission vérifiée pour l’auteur et pour le robot. — **identique**.

## 5. Casier, journal et paliers

- [x] Cas numérotés par serveur, attribués de façon atomique, jamais réutilisés, même après suppression. — **identique** (Dyno, Carl-bot).
- [x] `/mod case` : boutons *Modifier la raison* (fenêtre) et *Supprimer* (avec confirmation). — **identique**.
- [x] Historique 5 par page, du plus récent au plus ancien ; libre pour soi, permission pour un tiers. — **identique** ; les notes ne sont montrées qu’aux modérateurs.
- [x] Journal automatique dans un salon choisi (`/config logs`). — **identique**.
- [x] Paliers `3:timeout:1h, 5:kick, 7:ban` (`,` ou `;`), triés ; zéros, doublons et actions inconnues refusés. — **identique** aux actions automatiques de MEE6 ; syntaxe en une ligne (adaptée à une commande).
- [x] Le modérateur doit détenir la permission de la sanction déclenchée ; le cas automatique a le robot pour auteur. — **identique**.
- [x] Expiration des avertissements après X jours (`0` = jamais) ; expirés gardés dans l’historique. — **identique** à FlaviBot.

## 6. Salons

- [x] `clear` de 1 à 100 messages, filtre par membre. — **adapté à rcord** : rcord n’impose pas la limite de 14 jours de Discord. Suppression par lots de 100 au plus.
- [x] `lock` / `unlock` : refus de « Envoyer des messages » pour `@everyone`, puis restauration exacte du réglage précédent ; avis dans le salon. — **identique** aux robots ; rcord exige « Gérer les permissions » dans le salon, comme Discord.
- [x] `slowmode` de 0 à 6 h. — **identique** (21600 s).

## 7. Langues

- [x] Catalogues FR et EN, langue du serveur et langue personnelle (`/langue fr|en|reset`), repli sur le français. — **adapté à rcord** : Discord transmet la langue du client dans chaque interaction ; rcord ne la transmet pas, d’où le choix explicite du membre.
- [x] Libellés des permissions identiques à ceux du client rcord (« Gérer les permissions », « Exclure temporairement »). — **adapté à rcord** : les noms sont ceux que l’administrateur voit dans rcord, pas ceux de Discord.

## 8. Traduction

- [x] Désactivée par défaut, activée par `/config traduction`, avec un avertissement : le texte part au service choisi. — **identique** aux applications de traduction de Discord.
- [x] DeepL et LibreTranslate ; langue détectée et fournisseur affichés ; « Traduction momentanément indisponible » en cas d’échec. — **identique**.
- [ ] Fournisseur `google_web`. — **non fait** : ce point d’accès n’est pas une API publiée par Google. Il est sans contrat ni clé, peut changer à tout moment et son usage automatisé sort des conditions d’utilisation de Google. Reporté, en attendant de choisir entre l’API Cloud Translation payante et l’abandon.
- [x] Jamais de traduction d’une conversation secrète. — **adapté à rcord** : les conversations secrètes (chiffrées de bout en bout, J30) n’existent qu’en message privé, où les interactions ne passent pas. Nex refuse en plus tout message qui porte `encrypted`.

## 9. Moteur PNG

- [x] Rendu en Python pur (zlib et struct) : rectangles et formes arrondies, dégradés, barres de progression, cercles (avatar ou initiales), courbes et bruit, texte bitmap accentué avec anticrénelage léger. — **adapté à rcord** : les robots Discord utilisent Canvas ou Pillow ; Nex doit tourner sans dépendance sur un Pi.
- [x] Pillow utilisé s’il est installé, au pixel près. — **identique** au rendu pur (test pixel à pixel).
- [x] Carte 900×280 en moins d’une seconde. — **adapté à rcord** : mesurée sur le PC de développement (moteur pur : 30 ms au premier rendu, 13 ms ensuite en médiane de dix sous Python 3.13 ; 32 et 15 ms sous Python 3.11 ; Pillow : 72 ms au premier rendu, import compris, puis 14 ms) ; **non mesurée sur un Raspberry Pi 4**.
- [x] Envoi en pièce jointe. — **identique** (test réel : PNG reçu par rcord, mêmes pixels après le réencodage du serveur).

## 10. États et accessibilité

- [x] Permission manquante (membre ou robot), cible introuvable, hiérarchie, limites (durées, nombre, paliers, modèle), délai entre deux utilisations, service de traduction en panne : un message clair et éphémère pour chacun. — **identique**.
- [x] Erreur inattendue : référence courte montrée au membre, détail dans `logs/nex.log`. — **identique** aux robots (identifiant d’erreur).
- [x] Coupure réseau : Nex reprend sa session gateway au retour du réseau (SDK) ; une levée de bannissement manquée est rejouée au tick suivant. — **identique**.
- [x] Textes en « vous », pas d’information portée par la couleur seule dans les messages et les intégrations. — **identique**.
