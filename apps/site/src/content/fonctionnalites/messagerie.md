---
title: Messagerie et organisation
nav: Messagerie et organisation
group: usage
order: 1
summary: Serveurs, salons, rôles, messages, fils, recherche, pièces jointes et notifications, avec leurs limites exactes.
---

L’écran se lit de gauche à droite : le rail des serveurs, la colonne des salons, la conversation, la colonne des membres. Tout ce qui suit fonctionne à l’identique dans un navigateur et dans l’application Windows.

## Serveurs, salons et catégories

- Un serveur contient des salons textuels, des salons vocaux, des forums, des salons d’annonces, des salons Conférence et des catégories qui les regroupent.
- Les salons d’une catégorie héritent de ses permissions : rendre une catégorie privée rend privés tous ses salons, sauf ceux qui ont un réglage propre.
- Un salon textuel a un sujet (1 024 caractères) et un mode lent de 5 secondes à 6 heures, tenu par le serveur. Un salon vocal a une limite de 0 à 99 personnes.
- Les serveurs se rangent en dossiers par glisser-déposer. Un serveur s’exporte en modèle, puis se clone.
- « Rejoindre pour créer » fabrique un salon vocal temporaire à l’entrée et le supprime quand il est vide.

### Inviter

Un lien d’invitation expire par défaut au bout de 7 jours, sans limite d’utilisations. Vous réglez sa durée (de 30 minutes à jamais) et son nombre d’utilisations (de 1 à 100, ou illimité). Qui détient le lien voit le nom du serveur, ses images et ses compteurs sans avoir de compte : ne le publiez pas.

## Rôles et permissions

Chaque rôle a un nom, une couleur, une position et ses permissions. Dans un salon, chaque permission vaut « Hériter », « Autoriser » ou « Refuser », pour un rôle ou pour un membre. Deux permissions ne sont pas données au rôle de base : « Mentionner @everyone et @here » et « Partager son écran ».

## Écrire

Entrée envoie, Maj+Entrée va à la ligne. Un message fait 4 000 caractères au plus ; un compte envoie 20 messages par 10 secondes.

| Mise en forme | Syntaxe |
| --- | --- |
| Gras | `**texte**` |
| Italique | `*texte*` ou `_texte_` |
| Souligné | `__texte__` |
| Barré | `~~texte~~` |
| Contenu masqué | deux barres verticales de chaque côté |
| Code en ligne | un accent grave de chaque côté |
| Bloc de code coloré | trois accents graves, puis la langue |
| Citation | `> ` en début de ligne |

Aucun HTML n’est interprété. `@` propose les membres et les rôles, `#` les salons. Les horodatages dynamiques s’affichent dans la langue et le fuseau de chaque lecteur.

### Agir sur un message

Répondre, réagir, modifier, épingler, enregistrer, transférer, signaler, supprimer. Avec « Gérer les messages », la sélection multiple supprime de 2 à 100 messages d’un coup. « Copier le lien du message » donne une adresse qui rouvre le bon salon autour du message.

### Messages silencieux, éphémères et rappels

- Un message **silencieux** arrive sans son ni notification : activez la cloche barrée, ou commencez par `@silent`.
- Un message **éphémère** disparaît chez tout le monde après 5 minutes, 1 heure ou 24 heures, avec ses pièces jointes.
- « Me rappeler » programme un rappel sur un message : dans 15 minutes, 1 heure, 3 heures, demain à 9 h, ou à la date de votre choix.

## Fils, forums et sondages

Un fil regroupe les réponses à un message sans encombrer le salon ; son panneau a le composeur complet. Un forum range les discussions en posts, avec tags, tri, épinglage, verrou et archivage automatique. rcord a aussi des sondages.

## Recherche

Le champ « Rechercher dans le serveur » (Ctrl+F) cherche dans les salons que vous voyez. Cinq filtres : `de:`, `dans:`, `contient:` (lien, fichier, image ou intégration), `avant:` et `après:`. Tri par pertinence ou par date. Un compte lance 30 recherches par 10 secondes.

## Pièces jointes

| Limite | Valeur |
| --- | --- |
| Taille d’un fichier | 10 Mio par défaut, réglable par l’administrateur de 1 Kio à 500 Mio |
| Fichiers par message | 10 |
| Envoi jamais rattaché à un message | supprimé au bout de 24 heures par défaut |

Les images PNG, JPEG, WebP et GIF sont ré-encodées sans leurs métadonnées. Les liens de fichiers sont signés et expirent. Un fichier peut être marqué « Spoiler » avant l’envoi.

### Aperçus de liens

C’est le serveur rcord qui va chercher le titre et la miniature d’un lien : afficher un salon ne contacte aucun autre site. Pour YouTube, rien n’est demandé à YouTube tant que vous n’avez pas cliqué sur « Lecture » ; le lecteur vient ensuite de `youtube-nocookie.com`.

## Amis et messages privés

Demandes d’amis, blocage, messages privés à deux et groupes de dix personnes au plus. « Messages enregistrés » est un bloc-notes privé qui suit votre compte sur tous vos appareils. Vous choisissez qui peut vous écrire et qui peut vous demander en ami.

## Notifications

Trois portées, de la plus précise à la plus générale : le salon, le serveur, toute l’instance. Chacune vaut « Tous les messages », « Mentions seulement » (par défaut) ou « Rien », avec une sourdine de 15 minutes à « Jusqu’à réactivation ». « Ne pas déranger » l’emporte sur tout, sauf pour vos amis proches (50 au plus). La boîte de réception (Ctrl+I) réunit non-lus, mentions et rappels.

## Modération

Exclusion temporaire de 60 secondes à 1 semaine, expulsion, bannissement avec suppression des messages récents, signalements, journal d’audit filtrable. AutoMod bloque selon quatre déclencheurs, avec exemptions et alerte. Le propriétaire ne peut être visé par personne.

## Exporter

Clic droit sur un salon, un fil ou une conversation privée, « Exporter l’archive » : HTML autonome lisible hors ligne, ou Markdown.

## Hors ligne

Quand la connexion se perd, une bannière l’annonce et vos messages restent « En attente de réseau… ». Ils partent dans l’ordre au retour, même après un rechargement de la page.

> [!NOTE] Limites connues
> L’interface n’existe qu’en français. Elle n’a jamais été essayée sur un vrai téléphone, ni dans Firefox ou Safari : tous les essais automatisés ont été faits dans Chrome.
