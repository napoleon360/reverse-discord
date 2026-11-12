# Guide de l’utilisateur

Ce guide décrit l’interface web de rcord telle qu’elle existe dans le dépôt à la fin du jalon J8. Chaque libellé cité entre « » est celui de l’interface. L’interface n’existe qu’en français.

rcord s’utilise dans un navigateur récent (Chrome, Edge ou Firefox ; tous les essais automatisés ont été faits dans Chrome). **Il n’y a pas d’application de bureau** : le client Tauri est désactivé, si bien qu’il n’existe ni raccourci global d’appuyer-pour-parler, ni notification native du système, ni démarrage avec l’ordinateur. Les notifications passent par le navigateur.

## 1. Se connecter

### Adresse du serveur

L’écran de connexion demande d’abord le « Serveur », l’adresse de l’instance (par exemple `https://chat.exemple.org`). Quand l’interface est servie en HTTP, la valeur proposée est `http://127.0.0.1:8080` ; servie en HTTPS, elle prend l’adresse de la page. L’interface interroge l’instance dès que l’adresse change pour savoir si les inscriptions sont ouvertes.

### Créer un compte

Remplissez « Nom d’utilisateur » et « Mot de passe », puis « Inscription ».

- Nom d’utilisateur : de 2 à 32 caractères, lettres, chiffres, `_`, `-` et `.` ; il doit être unique sur l’instance.
- Mot de passe : de 8 à 128 caractères.

L’administrateur choisit le mode d’inscription :

| Mode | Ce que vous voyez |
| --- | --- |
| Ouvert | Le bouton « Inscription » suffit. |
| Sur invitation | Un champ « Code d’invitation (inscription) » apparaît et la mention « Inscription sur invitation uniquement. » ; demandez un code à l’administrateur. Un code d’inscription n’est pas un code d’invitation à un serveur. |
| Fermé | Le bouton « Inscription » disparaît : « Les inscriptions sont fermées sur ce serveur. » |

### Se connecter

« Connexion » ouvre une session. La session dure 14 jours par défaut (réglage de l’administrateur) ; elle survit à un rechargement de la page.

Si la double authentification est activée sur le compte, un champ « Code 2FA ou code de secours » apparaît après le mot de passe. Saisissez les 6 chiffres de votre application sans espace au milieu, ou l’un de vos codes de secours. Un code de l’application ne sert qu’une fois : juste après l’activation, attendez le code suivant.

Dix tentatives de connexion manquées en cinq minutes bloquent ce nom d’utilisateur pendant le reste de la fenêtre, y compris pour son titulaire ; le blocage se lève seul. Un compte désactivé par l’administrateur est refusé après un mot de passe juste.

### Déconnexion et statut

Le panneau du compte, en bas de la liste des salons, affiche « Connecté en tant que … », l’état du temps réel (« connecté », « connexion… », « hors ligne »), le sélecteur « Statut » et les boutons « Mon compte », « Administration » (administrateurs de l’instance seulement) et « Déconnexion ».

| Statut | Effet |
| --- | --- |
| En ligne | Visible des membres de vos serveurs et de vos amis. |
| Absent | Affiché tel quel aux autres. |
| Ne pas déranger | Coupe tous les sons et toutes les notifications ; les pastilles de non-lus restent. Le statut choisi est enregistré sur le serveur : il survit à un rechargement, à une reconnexion et à un redémarrage du serveur, comme « Absent » et « Invisible ». |
| Invisible | Vous apparaissez hors ligne aux autres tout en restant connecté. |

## 2. Profil

Cliquez sur votre nom dans la liste des membres pour ouvrir votre carte, puis « Modifier mon profil » : « Nom affiché » (32 caractères), « Statut personnalisé », « Bio », « Adresse de l’avatar », « Adresse de la bannière ». La bannière n’est qu’une adresse d’image saisie.

L’avatar peut aussi être envoyé comme fichier : « Mon compte », onglet « Mon compte », « Choisir une image ». PNG, JPEG, GIF ou WebP de 8 Mio au plus, recadré au carré et réduit à 256 × 256 pixels ; « Retirer l’avatar » le supprime.

## 3. Serveurs et invitations

La colonne de gauche liste vos serveurs. Le premier bouton (« Accueil : amis et messages privés ») ouvre l’accueil ; le bouton « Créer ou rejoindre un serveur » ouvre deux formulaires :

- « Nom du serveur » puis « Créer » : le serveur reçoit un salon texte et un salon vocal ; vous en êtes propriétaire ;
- « Code » puis « Rejoindre » : rejoindre un serveur avec un code d’invitation.

En tête de la liste des salons d’un serveur :

- « Serveur » ouvre les réglages du serveur ;
- « Rôles » ouvre l’éditeur de rôles ;
- « Inviter » crée aussitôt un code sans limite et l’affiche (« Code : … ») ;
- 🔔 règle les notifications du serveur (section 9).

Réglages du serveur, onglet « Général » :

- « Nom du serveur » et « Adresse de l’icône » (une adresse d’image, pas un fichier) demandent la permission « Gérer le serveur » ;
- « Invitations » : « Utilisations maximales » (vide = illimitées), « Expiration » (« Jamais », « 30 minutes », « 1 heure », « 1 jour », « 7 jours »), « Créer une invitation », liste des invitations encore utilisables avec « Révoquer ». Sans « Gérer le serveur », vous ne voyez et ne révoquez que les vôtres ;
- propriétaire : « Propriété » (« Transférer la propriété » à un membre, puis confirmation ; vous redevenez simple membre) et « Supprimer le serveur » (saisir le nom du serveur, puis « Supprimer définitivement » : salons, messages, fichiers, rôles et invitations disparaissent) ;
- autres membres : « Quitter le serveur ». Le propriétaire ne peut pas quitter son serveur : il le transfère ou le supprime.

Les onglets « Bannissements », « Journal d’audit » et « Signalements » n’apparaissent qu’aux membres qui en ont le droit (section 13).

## 4. Salons et catégories

Un serveur contient des salons textuels (#), des salons vocaux (🔊) et des catégories qui les regroupent. Avec la permission « Gérer les salons », le formulaire en bas de la liste crée un « Nouveau salon » : « Type » « Textuel », « Vocal » ou « Catégorie », et « Catégorie » de rattachement.

Le bouton ⚙ d’un salon ou d’une catégorie permet de le renommer, de le ranger dans une catégorie (« Aucune » pour l’en sortir), de le déplacer par « Monter » et « Descendre » (pas de glisser-déposer), et de le supprimer (« Supprimer » puis « Confirmer »). Supprimer un salon supprime définitivement ses messages et ses fichiers ; supprimer une catégorie garde ses salons, sans catégorie.

## 5. Rôles et permissions

L’éditeur de rôles (« Rôles ») liste les rôles, dont le rôle de base de tous les membres (badge « base »), dont seules les permissions se règlent. « + Nouveau rôle » : « Nom », « Couleur », « Position hiérarchique », « Afficher les membres de ce rôle séparément », puis les cases de « Permissions » et « Membres ayant ce rôle » pour l’attribuer. Il faut « Gérer le serveur ». On ne gère que les rôles et les membres placés sous son propre rôle le plus haut ; le propriétaire échappe à cette règle.

Permissions disponibles : « Administrateur », « Gérer le serveur », « Gérer les salons », « Gérer les messages », « Expulser des membres », « Bannir des membres », « Exclure temporairement », « Voir le journal d’audit », « Voir les salons », « Envoyer des messages », « Joindre des fichiers », « Ajouter des réactions », « Mentionner @everyone et @here », « Se connecter en vocal », « Parler », « Partager son écran », « Rendre muet », « Mettre en sourdine », « Déplacer des membres ».

« Mentionner @everyone et @here » et « Partager son écran » ne sont pas données au rôle de base : sans un rôle ou un réglage de salon qui les accorde, seuls le propriétaire et les administrateurs du serveur peuvent mentionner tout le monde ou diffuser de la vidéo.

Le bouton « Permissions » d’un salon ouvre ses réglages propres : pour chaque rôle ou membre, chaque permission de salon vaut « Hériter », « Autoriser » ou « Refuser ». Les salons d’une catégorie n’héritent pas des réglages de la catégorie.

## 6. Messages

### Écrire

Le composeur en bas du salon envoie avec Entrée ; Maj+Entrée va à la ligne. Un message fait 4 000 caractères au plus ; un compte peut envoyer 20 messages par 10 secondes.

| Mise en forme | Syntaxe |
| --- | --- |
| Gras | `**texte**` |
| Italique | `*texte*` ou `_texte_` |
| Souligné | `__texte__` |
| Barré | `~~texte~~` |
| Contenu masqué (cliquer pour l’afficher) | `\|\|texte\|\|` |
| Code en ligne | `` `code` `` |
| Bloc de code | trois accents graves, la langue facultative, le code, puis trois accents graves |
| Citation | `> ` en début de ligne |
| Lien | adresse `http://` ou `https://` |

Aucun HTML n’est interprété. Un lien affiche une carte avec l’hôte et le chemin, ou l’image elle-même quand l’adresse finit par une extension d’image : le serveur ne va pas chercher la page.

### Mentions

`@` propose les membres et les rôles (Flèches puis Entrée ou Tab), plus `@everyone` (« Notifier tous les membres du salon ») et `@here` (« Notifier les membres connectés »). `#` propose les salons. Le serveur résout les mentions : une mention devient une pastille au nom et à la couleur du rôle, et elle reste juste si la personne change de nom. `@everyone` et `@here` exigent la permission « Mentionner @everyone et @here ».

### Agir sur un message

Survolez un message pour afficher ses actions :

| Bouton | Action | Qui |
| --- | --- | --- |
| 😊 | Réagir avec un emoji ; « Voir qui a réagi » sur une réaction | « Ajouter des réactions » |
| ↩ | Répondre, avec l’aperçu du message cité | tout membre qui peut écrire |
| 📌 | Épingler ou désépingler | « Gérer les messages » ; dans un message privé, chaque participant |
| ✏️ | Modifier (Entrée pour enregistrer, Échap pour annuler) | l’auteur |
| 🗑️ | Supprimer, après un second clic sur « Confirmer ? » | l’auteur ou « Gérer les messages » |
| ⚑ | Signaler aux modérateurs | tout membre |

Le composeur vide, Flèche haut passe votre dernier message du salon en modification. « 📌 Épinglés », en tête du salon, liste les messages épinglés avec « Aller au message ».

Supprimer un message supprime aussi ses fichiers.

**Suppression groupée.** Avec la permission « Gérer les messages » dans un salon de serveur, le bouton « Sélectionner des messages » de la barre d’actions d’un message ouvre le mode sélection : chaque message reçoit une case à cocher, une barre indique « N messages sélectionnés », et « Supprimer la sélection » demande une confirmation avant de supprimer de 2 à 100 messages d’un coup (au-delà de 100, les cases restantes sont désactivées). « Annuler » ou `Échap` quitte le mode sans rien supprimer. La sélection n’existe pas dans les messages privés.

### Non-lus

Un point marque un salon non lu, un compteur rouge les mentions, sur les salons, les serveurs et les messages privés. Dans le salon, « Nouveaux messages » sépare ce que vous n’aviez pas lu. Le salon est acquitté quand vous arrivez en bas de la conversation, par « Marquer comme lu », ou par Échap quand aucune fenêtre n’est ouverte. « Charger les messages précédents » remonte l’historique. L’indicateur « … est en train d’écrire » s’affiche sous la conversation.

### Recherche

Le champ « Rechercher dans le serveur », en tête du salon, cherche dans les salons du serveur que vous pouvez voir. Chaque mot est cherché comme début de mot et tous les mots doivent être présents. Les résultats se trient par « Pertinence » ou « Plus récents » ; « Afficher plus de résultats » continue ; « Aller au message » ouvre le salon autour du message, le met en surbrillance et laisse charger la suite. Les messages privés ne sont pas cherchables. Un compte peut lancer 30 recherches par 10 secondes.

## 7. Pièces jointes

Joignez des fichiers par le bouton « Joindre un fichier », par glisser-déposer sur la conversation (« Déposez les fichiers pour les joindre au message ») ou par collage. Chaque envoi affiche sa progression et peut être retiré avant l’envoi du message.

- Taille : 10 Mio par fichier par défaut ; l’administrateur peut la régler de 1 Kio à 100 Mio, et fixer un quota d’espace par compte. « Mon compte » affiche l’espace utilisé et la taille maximale d’un fichier.
- 10 fichiers au plus par message, 20 envois au plus en attente d’un message ; un envoi jamais rattaché à un message est supprimé au bout de 24 heures par défaut.
- Le serveur reconnaît le type au contenu du fichier. Les images PNG, JPEG, WebP et GIF sont ré-encodées sans leurs métadonnées (orientation appliquée) et reçoivent une miniature cliquable ; un WebP animé perd son animation, un GIF la garde. Les fichiers audio et vidéo se lisent dans la conversation ; tout autre fichier, HEIC et AVIF compris, s’affiche comme une carte de téléchargement.
- Les liens de fichiers sont signés et expirent (une à deux heures par défaut) ; l’interface en redemande un quand il a expiré.

## 8. Amis et messages privés

L’accueil (premier bouton de la colonne de gauche) ouvre « Amis », avec les onglets « En ligne », « Tous », « En attente » et « Ajouter un ami » (nom d’utilisateur exact, puis « Envoyer une demande d’ami »). Une demande reçue s’« Accepter » ou se « Refuser » ; une demande envoyée s’« Annuler ». Un ami se « Retirer » ou se « Bloquer » ; « Débloquer » dans « Tous ». Un blocage masque ses messages et empêche tout contact. La carte d’un membre propose aussi « Ajouter en ami » et « Envoyer un message ».

Un message privé à deux s’ouvre avec un ami ou avec un membre d’un serveur commun (« Message » dans la liste d’amis, « Envoyer un message » sur sa carte). « Créer un groupe » réunit vos amis, dix personnes au plus, avec un nom facultatif. Les messages privés ont les mêmes fonctions qu’un salon : réponses, modification, suppression, réactions, épingles, fichiers, mentions, indicateur d’écriture et non-lus. Il n’y a ni appel vocal en message privé, ni gestion des membres d’un groupe après sa création.

## 9. Notifications

### Notifications du navigateur et son

Dans le panneau du compte, « Notifications » : « Activer les notifications » demande l’autorisation du navigateur, « Notifier les mentions et les messages privés » et « Jouer un son » s’activent séparément. Si le navigateur a bloqué les notifications, il faut les autoriser dans ses propres réglages.

### Niveaux et sourdine

Trois portées, de la plus précise à la plus générale :

- un salon textuel : 🔔 en tête du salon ouvert ;
- un serveur : 🔔 en tête de la liste des salons ;
- toute l’instance : « Mon compte », onglet « Notifications » (ce réglage global s’applique aussi aux messages privés, mais seuls « Rien » et la sourdine les concernent).

| Choix | Effet |
| --- | --- |
| « Tous les messages » | un son et une notification pour chaque message d’un autre membre |
| « Mentions seulement » | seulement quand on vous mentionne, mentionne l’un de vos rôles, `@everyone` ou `@here` (niveau par défaut) |
| « Rien » | aucun son ni notification ; les pastilles restent |
| « Par défaut (…) » | retire le réglage de cette portée : elle reprend celui de la portée supérieure |

« Mise en sourdine » : « 15 minutes », « 1 heure », « 8 heures », « 24 heures » ou « Jusqu’à réactivation » ; « Réactiver les notifications » l’annule. Un serveur ou un salon en sourdine porte l’icône 🔕. « Ignorer @everyone et @here » rend ces mentions muettes.

Les réglages sont enregistrés sur le serveur et suivent votre compte sur tous vos navigateurs. Il n’existe pas de réglage pour un salon vocal, une catégorie ou un message privé particulier. Le statut « Ne pas déranger » l’emporte sur tout.

## 10. Voix

Cliquez sur un salon vocal, puis « Rejoindre » dans le panneau « Vocal ». La voix passe par le relais média de l’instance (« relais SFU chiffré (DTLS-SRTP) »). Quand le relais est injoignable, le salon bascule en « pair-à-pair » pour tous ses participants et y reste jusqu’à ce qu’il soit vide ; la voix y reste chiffrée, mais la vidéo n’est pas transmise.

- « Couper le micro » / « Réactiver le micro », « Sourdine » / « Réactiver le son », « Quitter ».
- « Réseau bonne », « moyenne » ou « mauvaise », avec le ping, la perte et la gigue, relus toutes les deux secondes.
- « Réglages audio » : « Entrée », « Sortie » (désactivée si le navigateur ne permet pas de la choisir), « Tester le micro » avec une jauge, « M’entendre » pour le retour local (utilisez un casque : sans lui, il peut y avoir de l’écho). Les choix sont gardés dans le navigateur ; un changement d’entrée s’applique en plein appel.
- Volume par personne : sur la carte d’un participant, « Volume de l’utilisateur », de 0 à 200 %. Au-delà de 100 %, le réglage n’a jamais été vérifié à l’oreille.
- La suppression de bruit, l’annulation d’écho et le gain automatique sont ceux du navigateur.
- Après une coupure réseau, l’interface rejoint seule le salon (trois tentatives au plus par le relais).

Les participants affichent « micro coupé », « sourdine », « muet (serveur) », « sourdine (serveur) », « EN DIRECT » et « CAMÉRA ». Un modérateur voit « Rendre muet (serveur) », « Sourdine (serveur) », « Déplacer » vers un autre salon et « Déconnecter ».

### Appuyer pour parler

« Mon compte », onglet « Voix », « Mode d’entrée » : « Détection de la voix » (le micro émet en continu ; le « Seuil de détection » ne règle que l’indicateur de parole) ou « Appuyer pour parler ». « Changer la touche » puis appuyez sur la touche voulue (Échap annule) ; « Délai de relâchement » de 0 à 500 ms. La touche par défaut est celle à gauche de 1 sur un clavier AZERTY, affichée « ² ». Le micro n’émet que pendant l’appui, **seulement quand la fenêtre de rcord est au premier plan** : il n’y a pas de raccourci global. Une touche qui produit un caractère n’agit pas pendant la saisie dans un champ ; F9 ou Ctrl agissent partout. Le panneau « Vocal » indique « Appuyez sur … pour parler » ou « Micro ouvert : vous pouvez parler ».

## 11. Partage d’écran et caméra

Dans un salon vocal relayé, la section « Partage d’écran et caméra » propose :

- « Qualité d’envoi » : « 720p · 30 i/s » ou « 1080p · 30 i/s (jusqu’à 6 Mbit/s) » ; l’image est envoyée en plusieurs couches de qualité ;
- « Partager l’écran » (le navigateur demande quel écran ou quelle fenêtre), « Arrêter le partage » ;
- « Activer la caméra », « Couper la caméra ».

Il faut la permission « Partager son écran » ; sans elle : « Vous n’avez pas la permission de diffuser de la vidéo dans ce salon. » En pair-à-pair : « Salon en pair-à-pair : la vidéo n’est transmise que par le relais SFU. » Le son de l’ordinateur n’est pas partagé, et le 1080p à 60 i/s n’existe pas.

Pour regarder, cliquez « Regarder l’écran partagé » ou « Regarder la caméra » sous le participant qui diffuse : rien n’est reçu tant que vous ne regardez pas. La vue montre un flux en grand et les autres en vignettes (« Afficher en grand »), la « Qualité de réception » (« Auto », « 720p », « 1080p »), « Plein écran », « Arrêter de regarder », et la résolution, la cadence et le débit reçus.

## 12. Raccourcis clavier

`?` hors d’un champ, ou Ctrl+`/` partout, affiche cette liste dans l’interface. Sur macOS, Cmd remplace Ctrl pour Ctrl+K et Ctrl+`/`.

| Touches | Action |
| --- | --- |
| Ctrl+K | Palette : aller à un salon, un serveur ou un message privé (Flèches, Entrée, Échap) |
| `?` | Aide des raccourcis, hors d’un champ de saisie |
| Ctrl+`/` | Aide des raccourcis, même depuis un champ |
| Échap | Fermer la fenêtre ouverte ; sinon marquer le salon ou la conversation comme lu |
| Tab, Maj+Tab | Élément suivant, précédent |
| Entrée | Envoyer le message ; enregistrer une modification |
| Maj+Entrée | Aller à la ligne |
| Flèche haut | Composeur vide : modifier votre dernier message du salon |
| `@`, `#` | Mentionner un membre ou un rôle, citer un salon |
| Touche d’appuyer-pour-parler | Maintenir pour parler, en mode « Appuyer pour parler » |

Seule la touche d’appuyer-pour-parler se règle ; les autres raccourcis sont fixes.

## 13. Modération

Les actions s’affichent selon vos permissions et la hiérarchie des rôles ; le propriétaire ne peut être visé par personne et l’on ne peut pas se viser soi-même.

- Carte d’un membre, « Modération » : « Exclure temporairement » (« 60 secondes » à « 1 semaine » : le membre ne peut plus écrire, réagir, envoyer de fichier ni rejoindre la voix, il est retiré du salon vocal), « Lever l’exclusion », « Expulser », « Bannir » (avec « Supprimer ses messages envoyés » de « Ne rien supprimer » à « Les 7 derniers jours » ; les invitations sont ensuite refusées au banni), « Signaler ». Chaque action accepte une « Raison (facultative) ».
- Réglages du serveur : « Bannissements » (liste et levée), « Journal d’audit » (qui a fait quoi, filtrable par action et par auteur, mis à jour en direct), « Signalements » (statut des signalements reçus ; aucun avertissement en direct, l’onglet se relit).

## 14. Apparence et accessibilité

« Mon compte », onglet « Apparence » : thème « Sombre » ou « Clair », « Taille du texte » 90, 100, 110 ou 125 %. Le choix s’applique aussitôt et suit le compte sur toutes ses sessions. Les deux thèmes visent un contraste d’au moins 4,5:1 ; toutes les fenêtres se ferment par Échap et gardent le focus au clavier ; les nouveaux messages sont annoncés aux lecteurs d’écran. L’interface a été mesurée dans Chrome sans interface, jamais avec un vrai lecteur d’écran.

## 15. Sur un téléphone

Sous 768 pixels de large, la navigation (serveurs et salons) s’ouvre par ☰ (« Ouvrir la navigation ») et les membres par 👥 ; un voile ou Échap ferme le tiroir. Toutes les cibles font au moins 44 × 44 pixels. Il n’y a pas d’application mobile, et l’interface n’a jamais été essayée sur un vrai téléphone.

## 16. Connexion perdue et messages en attente

Quand la connexion au serveur se perd, une bannière l’annonce (« Connexion au serveur perdue : reconnexion en cours… ») et les messages envoyés entre-temps restent sous la conversation, « En attente de réseau… », avec « Réessayer » et « Annuler ». Ils partent dans l’ordre au retour de la connexion, même après un rechargement de la page dans le même navigateur. Avant de renvoyer un message resté sans réponse, l’interface vérifie dans l’historique qu’il n’est pas déjà arrivé. Un message refusé par le serveur affiche « Envoi refusé : … » ; une erreur du serveur s’affiche en clair et le texte reste dans le composeur. Les pièces jointes d’un message annulé restent en attente jusqu’à leur purge.

## 17. Sécurité et confidentialité

« Mon compte », onglet « Sécurité & Confidentialité » :

- **Sessions actives** : appareil, « Adresse approximative » (réseau en `/24` ou `/48`, jamais l’adresse complète), date de connexion et dernière activité ; « Révoquer » une session, ou « Déconnecter toutes les autres sessions ». Le navigateur révoqué revient aussitôt à l’écran de connexion.
- **Double authentification** : « Mot de passe actuel » puis « Configurer », scannez le QR code (dessiné dans la page, sans service extérieur) ou saisissez la « Clé de configuration » dans une application d’authentification TOTP, puis le « Code à 6 chiffres » et « Activer ». Les autres sessions sont fermées. Huit codes de secours s’affichent une seule fois : « Télécharger les codes ». Chacun sert une fois ; il n’existe pas de commande pour en régénérer : désactivez puis réactivez. « Désactiver » demande le mot de passe et un code. Si vous perdez à la fois l’application et les codes, l’administrateur peut réinitialiser votre mot de passe, ce qui désactive aussi la double authentification.
- **Confidentialité** : « Exporter mes données (JSON) » télécharge `rcord-export-<identifiant>.json` : profil, compte, serveurs, relations, messages écrits non supprimés, liste des fichiers envoyés (sans les fichiers eux-mêmes), sessions et préférences. Aucun mot de passe, jeton ni secret n’y figure. Le bouton « Confidentialité & Données » du même encadré ouvre la page de confidentialité de l’instance : le texte écrit par son administrateur (ou, s’il n’en a pas écrit, un texte par défaut qui décrit ce que le serveur enregistre), les durées de conservation des messages, des fichiers et du journal d’audit (« illimitée » ou un nombre de jours), et des renvois vers l’export et la suppression du compte. La même page s’ouvre sans compte par le lien « Confidentialité & Données » de l’écran de connexion. Quand une durée de conservation est réglée, les messages ou fichiers plus anciens sont supprimés définitivement par le serveur, sans avertissement dans l’interface : ils ne sont plus là au prochain chargement.

Onglet « Mon compte » :

- **Mot de passe** : « Mot de passe actuel », « Nouveau mot de passe (8 à 128 caractères) », « Changer le mot de passe » ; vos autres sessions sont déconnectées.
- **Supprimer le compte** : mot de passe, « Supprimer mon compte », puis « Oui, supprimer mon compte ». Votre profil est anonymisé, vos messages restent signés « Utilisateur supprimé », vos sessions, relations, appartenances aux serveurs, préférences, envois en attente et avatar sont effacés, vous quittez vos groupes privés (les conversations à deux restent), et votre nom est libéré. La suppression est refusée tant que vous possédez un serveur : transférez-le ou supprimez-le d’abord.

Aucune donnée n’est envoyée à un service tiers par défaut. Les icônes de serveur et les images de liens saisies par les membres sont chargées depuis leur site d’origine.

## 18. Ce qui n’existe pas

- Application de bureau (Windows, Linux, macOS) : Tauri est désactivé, donc ni notifications natives, ni raccourci global d’appuyer-pour-parler.
- Choix de la langue : l’interface est en français seulement.
- Sélection multiple de messages pour une suppression en masse.
- Recherche dans les messages privés, filtres de recherche autres que le salon (et ce filtre n’existe que dans l’API).
- Surnom propre à un serveur, sujet de salon, mode lent, limite de participants d’un salon vocal, fils de discussion, emojis personnalisés.
- Relais TURN : si votre réseau bloque l’UDP, la voix et la vidéo ne passent pas.
- Vidéo en pair-à-pair, son de l’ordinateur dans un partage, 1080p à 60 i/s.
- Appel vocal en message privé.
