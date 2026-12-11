# Connexions vérifiées étendues (J57) : fiche de parité Discord

Fiche établie le 11 décembre 2026 avant le code de J57. Elle complète la fiche de J46b et J49 (GitHub, Spotify, Twitch, Steam, Riot Games, domaine) pour les plateformes communautaires et de jeu ouvertes : YouTube, Bluesky, Reddit, Epic Games, Battle.net, Roblox, X, TikTok et AniList.

Marques en fin de jalon : « identique », « adapté à rcord » (avec la raison) ou « non fait » (avec la raison, reporté en section 11 d'`ETAT_PROJET.md`).

## Sources consultées

Provenance : [L] page officielle lue, [E] extrait d'une page officielle par moteur de recherche (les articles de `support.discord.com` refusent la lecture automatisée), [NC] non confirmé par une source officielle.

- S1 [L] https://docs.discord.com/developers/resources/user : objet Connection, table « Services », `visibility`.
- S2 [L] https://docs.discord.com/developers/topics/oauth2 : scope `connections`.
- S3 [L] https://docs.discord.com/developers/resources/application-role-connection-metadata
- S4 [L] https://docs.discord.com/developers/change-log : retrait de Riot (7 et 10 juillet 2026) et de Battle.net (14 août et 22 septembre 2026) de l'API.
- S6 [L] https://discord.com/blog/connected-accounts-functionality-boost-linked-roles (12 décembre 2022).
- S7 [L] https://discord.com/blog/making-it-easier-than-ever-to-connect-with-friends-in-league-val (21 mai 2026).
- S8 [L] https://discord.com/blog/link-world-of-warcraft-with-discord (11 août 2026).
- S9 [L] https://discord.com/blog/discord-update-august-11-2026-changelog
- S12 [E] https://support.discord.com/hc/en-us/articles/32330173689623-Account-Connections-on-Discord-FAQ
- S13 [E] https://support.discord.com/hc/en-us/articles/8063233404823-Connections-Linked-Roles-Community-Members
- S19 [E] https://support.discord.com/hc/en-us/articles/29228192262551-How-to-Connect-your-Bluesky-account-to-Discord
- S20 [E] https://support.discord.com/hc/en-us/articles/32137739104663 (Roblox)
- S22 [E] https://support.discord.com/hc/en-us/articles/215162978 (YouTube)
- S23 [E] https://support.discord.com/hc/en-us/articles/218485407-Streamer-Mode-101
- S24 [E] https://support.discord.com/hc/en-us/articles/38859942749463-Profile-Privacy-Setting-on-Discord

## 1. Points d'entrée

- 1.1 Paramètres utilisateur → Connexions : grille d'icônes « Ajouter des comptes à votre profil » ; un clic ouvre la connexion chez le fournisseur [E S12].
- 1.2 Certains services n'apparaissent qu'après « Voir plus » [L S7, L S8].
- 1.3 Août 2026 : Connexions et Applications autorisées regroupées (« Connected Apps ») [L S9, partiellement confirmé].
- 1.4 Mobile : Connexions → « Ajouter » en haut à droite → icône [E S12].
- 1.5 Bluesky : pas de redirection d'emblée, une fenêtre demande d'abord le handle ; Entrée sur un champ vide ne soumet pas (correctif du 4 juin 2026) [E S19].
- 1.6 Liaison lancée depuis le partenaire (Riot en jeu, WoW, Crunchyroll) [L S7, L S8].
- 1.7 Depuis un serveur : Linked Roles, avec proposition de connecter les comptes manquants [L S6].
- 1.8 Affichage des connexions sur le profil (popout et profil complet : mise en page exacte [NC]).
- 1.9 Bouton « Ajouter une connexion » sur son propre profil [NC] ; aucun menu contextuel documenté [NC].

## 2. Fournisseurs

- 2.1 Table officielle (S1, 23 types) : Amazon Music, Bungie.net, Bluesky, Crunchyroll, Domain, eBay, Epic Games, Facebook, GitHub, Instagram (plus ajoutable), Mastodon, PayPal, PlayStation Network, Reddit, Roblox, Spotify, Skype (plus ajoutable), Steam, TikTok, Twitch, X, Xbox, YouTube.
- 2.2 Battle.net et Riot Games restent proposés dans le client mais sont retirés de l'API depuis juillet et septembre 2026 [L S4].
- 2.3 YouTube [L S1].
- 2.4 Bluesky : handle ou DID, PDS tiers ou auto-hébergé, domaines personnalisés et `did:web` acceptés, DID résolu à la connexion puis de façon continue [E S19].
- 2.5 Reddit [L S1].
- 2.6 Epic Games [L S1].
- 2.7 Battle.net (BattleTag) [L S8].
- 2.8 Roblox, un seul compte Roblox par compte [E S20].
- 2.9 X (« X (Twitter) ») [L S1].
- 2.10 TikTok [L S1].
- 2.11 AniList : n'existe pas chez Discord (Crunchyroll y tient la place « anime »).
- 2.12 Instagram : retiré faute d'API (« lack of API support ») [E S12, S13].
- 2.13 Crunchyroll : connexion Discord fondée sur un partenariat, sans API ouverte aux tiers.

## 3. Options par connexion

- 3.1 « Afficher sur le profil » : la connexion disparaît entièrement du profil quand elle est coupée [E S12, S13].
- 3.2 « Afficher les détails sur le profil » : détails publics (abonnés, ancienneté, statut) ; coupé, les autres voient encore que le compte est vérifié [E S13].
- 3.3 « Afficher comme statut » (Spotify, Xbox, PlayStation, Crunchyroll, Riot) [E S17, S15, S16, S18, L S7].
- 3.4 Synchronisation d'amis (Riot ; Battle.net seulement pour le chat de guilde WoW) [L S7, L S8].
- 3.5 Rafraîchissement automatique et bouton « Actualiser » dans l'onglet Connexions [E S13].
- 3.6 Bluesky : DID résolu en continu, le changement de handle est suivi [E S19].
- 3.7 Intégrations de serveur YouTube (rôles de membres de chaîne) [E S22].

## 4. Affichage

- 4.1 Icône par service et marque « vérifié » [L S1, E S13].
- 4.2 Lien vers le profil externe [NC].
- 4.3 BattleTag avec bouton de copie [NC].
- 4.4 Avertissement « Vous quittez Discord » sur les liens [NC pour les connexions].

## 5. Confidentialité, permissions, qui voit quoi

- 5.1 Confidentialité du profil « Amis seulement » : les non-amis ne voient pas les comptes connectés [E S24].
- 5.2 Mode streamer : masque les informations personnelles (« stream connections ») [E S23] ; masquage des connexions du profil [NC].
- 5.3 Les administrateurs ne voient jamais les données des connexions ; Linked Roles activés par le membre [L S6].
- 5.4 Scope OAuth `connections` pour les applications tierces [L S2].
- 5.5 Discord ne vend pas les données des connexions [E S13].

## 6. Limites et états

- 6.1 Nombre maximal de connexions [NC].
- 6.2 Un compte par service pour Xbox, Roblox, Amazon [E S15, S20, S21].
- 6.3 Délai anti-abus avant de lier un même compte externe à un autre compte Discord (durée non donnée) [E S13].
- 6.4 Erreur Bluesky : « An Unknown Error Occurred. Maybe check your handle? » [E S19].
- 6.5 Connexion révoquée (`revoked`) [L S1] ; rendu dans l'interface [NC].
- 6.6 Déconnexion par la croix, fenêtre de confirmation, bouton « Déconnecter » [E S12].
- 6.7 La déconnexion révoque l'accès de Discord et efface les données collectées [E S13] ; révocation chez le fournisseur [NC].

## 7. Mobile et accessibilité

- 7.1 Ajout sur mobile par « Ajouter » [E S12].
- 7.2 Accessibilité : rien de documenté [NC].

## 8. Interactions

- 8.1 Linked Roles (critères sur l'ancienneté ou les métadonnées) [L S3, L S6].
- 8.2 Statut d'activité soumis aux réglages globaux de partage [E S25].
- 8.3 Mode streamer (voir 5.2).
- 8.4 Export des données personnelles : non documenté pour les connexions [NC].

## 9. Marques de fin de jalon (J57)

| Ligne | Marque | Ce que fait rcord |
| --- | --- | --- |
| 1.1 | identique | Paramètres → Connexions & Applications autorisées : grille « Ajouter une connexion » ; un clic ouvre la page d’autorisation du fournisseur. |
| 1.2 | adapté à rcord | Pas de « Voir plus » : filtres *Tous*, *Gaming*, *Réseaux & Création*, *Ouvert / Anime* avec leur compte, demandés par la consigne ; seuls les fournisseurs actifs sur l’instance sont montrés, la grille reste courte. |
| 1.3 | identique | Connexions et applications autorisées sont dans la même section des paramètres. |
| 1.4 | adapté à rcord | Sur téléphone, la même page responsive : la grille est en tête de page, sans bouton « Ajouter » séparé (cibles de 44 px). |
| 1.5 | identique | Bluesky ouvre d’abord une fenêtre qui demande le pseudo ; Entrée sur un champ vide ou mal formé n’envoie rien au serveur et affiche l’aide de format (`40131`). |
| 1.6 | adapté à rcord | Aucune liaison lancée depuis un partenaire : une instance auto-hébergée n’a pas de partenariat avec Riot, Blizzard ou Crunchyroll ; la liaison part toujours de rcord. |
| 1.7 | non fait | Rôles liés (Linked Roles) : hors consigne J57 ; inscrit en section 11 d’`ETAT_PROJET.md`. |
| 1.8 | adapté à rcord | Mise en page de Discord non confirmée ([NC]) : connexions sur le popover (5 premières et « Voir les N autres connexions ») et sur le profil complet (toutes), avec un tiroir « Afficher les détails » par connexion. |
| 1.9 | adapté à rcord | Comportement de Discord non confirmé ([NC]) : rcord met « + Ajouter une connexion » sur son propre profil complet, sans menu contextuel. |
| 2.1 | non fait | Amazon Music, Bungie.net, eBay, Facebook, Mastodon, PayPal, PlayStation Network et Xbox : hors consigne J57 ; inscrits en section 11. Instagram, Crunchyroll et Skype : voir 2.12 et 2.13 (Skype n’existe plus). |
| 2.2 | identique | Riot Games (J49) et Battle.net (J57) restent proposés. |
| 2.3 | identique | YouTube : chaîne vérifiée, lien `https://www.youtube.com/channel/<id>` ; un compte sans chaîne est refusé avec un message clair. |
| 2.4 | adapté à rcord | Pseudo, DID `did:plc` et `did:web`, PDS tiers et domaines personnels acceptés ; le DID est revérifié à chaque « Actualiser » et non en continu : pas de tâche de fond par connexion sur un Raspberry Pi. |
| 2.5 | identique | Reddit, `u/<nom>`. |
| 2.6 | identique | Epic Games, `displayName`. |
| 2.7 | identique | Battle.net, BattleTag complet `Nom#1234`. |
| 2.8 | adapté à rcord | Plusieurs comptes Roblox possibles, comme pour tous les fournisseurs (20 connexions par compte) : la limite de Discord tient à ses intégrations de jeu, absentes ici. |
| 2.9 | identique | X, `@<nom>`. |
| 2.10 | identique | TikTok, nom affiché. |
| 2.11 | adapté à rcord | AniList ajouté à la place de Crunchyroll : API OAuth ouverte et sans revue. |
| 2.12 | identique | Instagram n’est pas proposé (API Basic Display fermée le 4 décembre 2024) ; documenté dans `docs/guide-admin.md`. |
| 2.13 | adapté à rcord | Crunchyroll non proposé faute d’API ouverte ; AniList le remplace. |
| 3.1 | identique | « Afficher sur mon profil » : coupé, la connexion disparaît du profil vu par les autres. |
| 3.2 | identique | « Afficher les détails sur mon profil » : coupé, abonnés et ancienneté disparaissent, la marque vérifiée reste. |
| 3.3 | adapté à rcord | Statut seulement pour Spotify (J46b) : aucun fournisseur de J57 n’expose d’activité en cours par OAuth. |
| 3.4 | non fait | Synchronisation d’amis : API de partenariat fermées (Riot, Blizzard) ; inscrite en section 11. |
| 3.5 | adapté à rcord | « Actualiser » identique ; pas de relecture automatique en arrière-plan (ressources du Pi, débit des API) : les données sont relues à la liaison et à la demande. |
| 3.6 | adapté à rcord | Changement de pseudo Bluesky suivi à « Actualiser » (DID gardé comme identifiant), pas en continu (voir 2.4). |
| 3.7 | non fait | Intégrations de serveur YouTube (rôles de membres de chaîne) : hors consigne ; inscrites en section 11. |
| 4.1 | adapté à rcord | Pictogrammes dessinés pour rcord, monochromes ou adaptatifs au thème (X, Epic, Roblox, TikTok), sans logo officiel ni ressource externe (CSP stricte) ; marque « vérifié » sur chaque connexion. |
| 4.2 | adapté à rcord | Comportement de Discord non confirmé ([NC]) : lien vers le profil externe quand le service en a un (pas Epic, Battle.net, TikTok ni Riot), construit par le serveur depuis un identifiant validé. |
| 4.3 | adapté à rcord | Comportement de Discord non confirmé ([NC]) : rcord ajoute un bouton « Copier le BattleTag » (comme « Copier le Riot ID » de J49), avec annonce polie au lecteur d’écran ; initiative du jalon, Battle.net n’ayant pas de profil public à ouvrir. |
| 4.4 | adapté à rcord | Avertissement de Discord non confirmé pour les connexions ([NC]) : rcord fait passer tout lien de connexion par la fenêtre « Vous quittez rcord » (`guardMaskedLink`), au-dessus du profil complet et des paramètres, comme les liens masqués des messages. |
| 5.1 | adapté à rcord | Pas de réglage « amis seulement » dédié : les connexions ne sont visibles que de soi, des amis et des membres d’un serveur commun (règle du profil complet de rcord). |
| 5.2 | non fait | Le mode streamer de rcord ne masque pas les connexions du profil (hors consigne J57 ; masquage chez Discord non confirmé) ; inscrit en section 11. Aucun jeton ni identifiant externe n’est jamais affiché aux autres. |
| 5.3 | identique | Aucune route d’administration ne montre les connexions ni leurs jetons. |
| 5.4 | adapté à rcord | Aucune application tierce ne lit les connexions (pas de portée `connections`) : choix de confidentialité d’une instance auto-hébergée. |
| 5.5 | identique | Aucune donnée n’est transmise à un tiers. |
| 6.1 | adapté à rcord | 20 connexions par compte, dont 5 domaines (`40091`). |
| 6.2 | adapté à rcord | Voir 2.8. |
| 6.3 | adapté à rcord | Pas de délai : deux comptes rcord peuvent relier le même compte externe (choix de J46b pour une instance de confiance). |
| 6.4 | adapté à rcord | Messages précis en français : pseudo mal formé (`40131`) ou compte introuvable ou serveur non public (`40132`), dans la fenêtre Bluesky. |
| 6.5 | adapté à rcord | Pas d’état `revoked` gardé : « Actualiser » signale l’autorisation retirée (`40095`) et invite à relier de nouveau. |
| 6.6 | identique | Croix « Déconnecter », fenêtre de confirmation, bouton « Déconnecter ». |
| 6.7 | identique | Déconnecter révoque le jeton chez le fournisseur quand c’est possible, puis efface la connexion et ses jetons. |
| 7.1 | adapté à rcord | Voir 1.4. |
| 7.2 | adapté à rcord | Rien chez Discord ; rcord : boutons nommés, `aria-expanded` et `aria-controls` des tiroirs, filtres `aria-pressed`, focus piégé dans les fenêtres, Échap, mouvement réduit, 0 défaut axe critique ou grave sur 6 thèmes × 3 tailles. |
| 8.1 | non fait | Voir 1.7. |
| 8.2 | non fait | Pour Spotify seulement : le statut ignore encore « Partager l’activité sur les serveurs » (SEC-053, ouvert, section 11). Sans objet pour les fournisseurs de J57, qui n’ont pas d’activité. |
| 8.3 | non fait | Voir 5.2. |
| 8.4 | adapté à rcord | L’export des données personnelles contient les connexions, sans jeton ni clé DPoP. |
