# Parité — Marketplace communautaire modéré et coupure d'urgence (J59-HS-c)

Fiche écrite avant l'intégration puis relue ligne à ligne. Discord n'a pas de catalogue de mods : modifier son client est contraire à ses conditions d'utilisation. Ce qui s'en rapproche le plus est l'**annuaire d'applications** (App Directory). On y trouve une recherche, des catégories et collections, une fiche produit avec description et captures, une fenêtre d'autorisation qui liste les accès avant l'ajout, une vérification préalable des développeurs et un signalement depuis la fiche. Discord peut aussi retirer une application de l'annuaire. C'est la référence fonctionnelle de cette fiche.

Chaque ligne porte une marque :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison, reporté en section 11 d'`ETAT_PROJET.md`.

## Sources consultées

- [Découvrir et ajouter des applications](https://support-apps.discord.com/hc/en-us/articles/26592957841303-How-to-Discover-and-Add-Apps) et [Bienvenue dans l'annuaire](https://support-apps.discord.com/hc/en-us/articles/26501737399575-Welcome-to-the-App-Directory) : recherche par nom, navigation par catégorie ou collection, bouton d'ajout.
- [Découverte des applications](https://docs.discord.com/developers/platform/discovery) et [Activer la découverte](https://docs.discord.com/developers/discovery/enabling-discovery) :
  - vérification de l'équipe avant l'inscription à l'annuaire ;
  - de 1 à 5 étiquettes ;
  - fiche produit avec description, images et liens ;
  - apparition jusqu'à 24 h après l'activation ;
  - retrait pour contenu interdit ou violation des règles développeurs.
- [Fiches d'application de l'annuaire](https://support-dev.discord.com/hc/en-us/articles/6378525413143-App-Directory-App-profile-pages) : contenu de la fiche produit.
- [Utiliser les applications](https://support.discord.com/hc/en-us/articles/21334461140375-Using-Apps-on-Discord) : écran d'autorisation qui liste les accès, retrait par Paramètres › Applications autorisées › Retirer l'autorisation.
- [OAuth2](https://docs.discord.com/developers/topics/oauth2) : l'écran d'autorisation ne peut être sauté que si la personne a déjà accordé « the requested scopes » ; une portée nouvelle le ramène donc.
- [Signaler une application à Discord](https://discord.com/safety/reporting-applications-to-discord) : « Report App » depuis le menu ⋯ de la fiche ou depuis Applications autorisées ; motif de violation des règles.

## 1. Catalogue

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Annuaire accessible depuis le client | Paramètres › Personnalisation CSS & Modding local › onglet « Marketplace » ; recherche des paramètres « Marketplace des mods » | adapté à rcord : le catalogue vit avec le modding local |
| 1.2 | Recherche par nom | recherche sur le nom, le résumé et l'auteur (64 caractères, délai de frappe 300 ms) | identique, élargi à l'auteur |
| 1.3 | Catégories et étiquettes | filtre de type : thèmes, packs de sons, plugins JavaScript | adapté à rcord : trois classes de mods au lieu d'étiquettes libres |
| 1.4 | Collections mises en avant | « Sélection de l'instance » : 8 mods choisis par l'administration, en tête du catalogue | identique (initiative, section 8) |
| 1.5 | Tri | « Les plus installés », « Les plus récents », « Les mieux notés » | adapté à rcord : Discord ne propose pas de tri explicite |
| 1.6 | Badge des applications vérifiées | badge « Vérifié » quand la dernière version a été relue par l'administration ; badges « Déclaratif » et « JavaScript isolé » | adapté à rcord : la vérification porte sur le code du mod, pas sur l'identité du développeur |
| 1.7 | Filtre des applications vérifiées | interrupteur « Vérifiés seulement » | adapté à rcord : absent de l'annuaire |
| 1.8 | Pagination | 24 mods par page et bouton « Afficher plus de mods » (48 par requête et décalage de 10 000 au plus) | identique |
| 1.9 | États vide, chargement et erreur | chargement, catalogue vide, recherche sans résultat avec « Effacer les filtres », erreur avec « Réessayer », bandeau hors ligne, Marketplace désactivé par l'instance | identique |

## 2. Fiche d'un mod

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Fiche : description, images, liens | fiche : nom, auteur encadré, résumé, aperçu fourni par l'auteur, « Description fournie par l'auteur », versions ; aucun lien externe | adapté à rcord : la fiche n'ouvre aucun site choisi par l'auteur, pour qu'un mod ne serve pas de relais vers une page d'hameçonnage ni de pisteur hors de l'instance |
| 2.2 | Écran d'autorisation listant les accès | permissions en français avec leur niveau ; un thème ou un pack déclare « Aucune » | identique |
| 2.3 | Aucun code visible | plugin : « Inspecter le code » affiche le script en texte brut avant l'installation | adapté à rcord : le code tiers tourne sur l'appareil, il doit être lisible |
| 2.4 | Aucun aperçu sonore | pack de sons : « Écouter » chaque son, lu par le limiteur de rcord au volume des réglages | adapté à rcord : propre aux packs de sons |
| 2.5 | Aucune empreinte | chaque version affiche sa taille et son empreinte SHA-256 complète | adapté à rcord : intégrité vérifiable sur une instance auto-hébergée |
| 2.6 | Aucun essai avant l'ajout | thème : « Essayer sur l'interface », puis « Garder ce thème » ou « Annuler l'essai (Échap) ». Rien n'est enregistré, F5 annule ; l'essai finit aussi quand on quitte la fiche ou que le thème est révoqué. Le bandeau de l'essai garde les couleurs de rcord et reste au-dessus de tout : le thème essayé ne le touche pas. | adapté à rcord (initiative, section 8) |

## 3. Installer, mettre à jour, désinstaller

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | « Ajouter l'application » puis autorisation | « Installer » enchaîne plusieurs étapes : téléchargement, double contrôle SHA-256 (en-tête et octets), revalidation complète par rcord, comparaison de l'identifiant et de la classe avec la fiche, puis la fenêtre de consentement de J59-HS-a ou de J59-HS-b | identique, durci |
| 3.2 | Nouvelle portée = nouvelle autorisation | une mise à jour de plugin qui ajoute une permission met le plugin en pause jusqu'à l'accord | adapté à rcord : accord demandé pour toute permission nouvelle, comme pour une portée nouvelle ; en plus, le plugin est en pause jusqu'à la réponse |
| 3.3 | Mise à jour automatique côté développeur | « Mettre à jour en x.y.z » sur la fiche et « Mise à jour disponible » dans « Vos mods installés » | adapté à rcord : l'utilisateur décide, rien n'est mis à jour sans lui |
| 3.4 | Retirer l'autorisation | « Désinstaller » en deux temps ; la suppression locale d'un thème, d'un pack ou d'un plugin libère aussi l'installation côté serveur | identique |
| 3.5 | Applications liées au compte | « Installés sur vos autres appareils » : mods de votre compte absents de cet appareil | adapté à rcord : un mod vit sur chaque appareil et non sur le compte, la liste montre donc seulement ce qui manque à cet appareil-ci |
| 3.6 | Mode sans échec | aucune installation tant que le mode sans échec est actif | adapté à rcord : propre au modding |

## 4. Avis et signalement

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Pas de notes dans l'annuaire | note de 1 à 5 étoiles et commentaire de 500 caractères ; « Modifier » et « Retirer mon avis » ; avis réservés aux comptes qui ont installé le mod et interdits à l'auteur | adapté à rcord : aide au choix entre membres d'une instance |
| 4.2 | « Report App » depuis la fiche | « Signaler » : fenêtre avec motif obligatoire (500 caractères), un signalement ouvert par compte et par mod, 10 par heure ; « Déjà signalé » tant qu’il est ouvert, puis « Signaler » de nouveau une fois traité, ce qui le rouvre avec le nouveau motif | identique |
| 4.3 | Traitement par Discord | Administration › Marketplace des mods › Signalements : « Marquer comme traité » ou « Classer sans suite » | adapté à rcord : traité par l'administration de l'instance |

## 5. Publication

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Portail développeur et vérification de l'équipe | onglet « Mes créations » : choix d'un thème ou d'un pack de l'appareil avec sa version, ou envoi d'un `.rcordmod` ; bouton « Publier sur le Marketplace » sur chaque thème et dans le créateur de packs | adapté à rcord : publication par les membres de l'instance |
| 5.2 | Revue par Discord avant l'annuaire | thèmes et packs publiés après la validation automatique du serveur, ou mis en file si `RCORD_MARKETPLACE_REQUIRE_APPROVAL=true` ; plugin toujours relu | identique pour les plugins |
| 5.3 | État de la découverte et messages d'erreur | statuts « En attente de revue », « Publié », « Refusé » avec le motif, « Révoqué » avec le motif ; signalements en cours | identique |
| 5.4 | Retrait par le développeur | « Retirer du Marketplace » en deux temps ; impossible pour un mod révoqué, qui reste listé pour que la révocation atteigne tous les appareils ; un mod qui a été public quitte le catalogue et la liste de son auteur, ses archives sont effacées, mais il reste dans Administration › Mods publiés (« Retiré par son auteur ») et peut encore être révoqué, comme celui d'un compte supprimé ; la confirmation le dit avant le clic | adapté à rcord : le mod reste installé sur des appareils, l'administration doit garder la main pour le couper |
| 5.5 | Quotas | 20 mods par compte et 10 envois par jour par défaut ; 5 envois par heure ; un mod retiré qui a été public reste compté, et le refus de quota le dit | adapté à rcord : réglable par variable d'environnement |

## 6. Coupure d'urgence

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Discord retire une application de l'annuaire | « Révoquer » (sudo, motif obligatoire) : statut « revoked », téléchargements coupés, événement `MOD_REVOKED` à tous les clients connectés | identique, plus étendu |
| 6.2 | Une application retirée garde ses autorisations existantes | les clients désactivent le mod et le mettent en quarantaine, avec une notification qui cite le motif. Un plugin révoqué ne peut plus sortir de quarantaine, et un thème ou un pack révoqué ne peut plus être réactivé. Le mod s'arrête dès que l'appareil connaît sa révocation, même si rien ne peut y être enregistré. Le contrôle de démarrage rattrape les appareils hors ligne. S'il échoue, rcord le dit, réessaie seul et par « Réessayer », et ne démarre aucun plugin JavaScript avant qu'il ait abouti ; thèmes et packs de sons restent actifs. | adapté à rcord : le code tiers tourne sur l'appareil, la coupure doit l'atteindre |
| 6.3 | Aucun équivalent | réimport par fichier d'une archive révoquée refusé, et copie déjà importée par fichier arrêtée, quel que soit l'âge de la révocation (l'appareil relit la liste entière des empreintes, sans dire quels fichiers il possède) | adapté à rcord : un mod est un fichier local que l'on peut réimporter, alors qu'une application Discord vit sur les serveurs de Discord ; l'empreinte gardée sur l'appareil est le seul moyen de refuser la copie révoquée |
| 6.3 bis | Aucun équivalent | révocation reçue pendant une fermeture, en mode sans échec ou pendant l'essai d'un thème : le blocage est écrit sur l'appareil dès la réception, avant l'arrêt du mod, et relu à chaque démarrage ; un mod bloqué ne repart d'aucun de ces chemins | adapté à rcord (même raison qu'en 6.3) |

## 7. Accessibilité, mobile et autres fonctions

| # | Référence Discord | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Annuaire utilisable au clavier | onglets aux flèches, cartes et boutons focalisables, fenêtres modales avec piège du focus, Échap et retour du focus | identique |
| 7.2 | Mobile | une colonne sous 768 px, filtres empilés, actions pleine largeur | identique |
| 7.3 | Notifications | toast « Mod révoqué par l'administration » avec le nom encadré | adapté à rcord : le mod tournait sur l'appareil, la personne doit savoir pourquoi il s'est arrêté ; Discord ne prévient pas quand une application quitte l'annuaire |
| 7.4 | Recherche globale | entrées « Marketplace des mods » et « Publier sur le Marketplace » dans la recherche des paramètres | identique |
| 7.5 | Export RGPD | l'export de données contient vos mods, avis, signalements et installations | adapté à rcord : obligation d'auto-hébergeur |
| 7.6 | Robots | aucun accès au Marketplace par jeton de robot ; `MOD_REVOKED` n'est jamais remis aux robots | adapté à rcord : fonction d'utilisateur |
| 7.7 | Mods recommandés par un serveur | non fait : piste d'initiative non retenue, le catalogue est propre à l'instance | non fait |
