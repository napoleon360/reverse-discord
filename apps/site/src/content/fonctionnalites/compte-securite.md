---
title: Sécurité du compte et chiffrement de bout en bout
nav: Sécurité du compte et E2EE
group: usage
order: 4
summary: Mot de passe, double authentification, passkeys, connexion par QR Code, sessions, et ce que protègent vraiment les conversations secrètes.
---

## Mot de passe

De 12 à 128 caractères, ni parmi les plus courants, ni répétitif, et pas votre nom d’utilisateur. Une jauge applique exactement les règles du serveur.

Après 5 échecs consécutifs, toute tentative est refusée pendant 30 secondes, puis 60, 120, jusqu’à 15 minutes. Vous recevez alors une alerte « Tentatives de connexion bloquées ». Un appareil que vous utilisez déjà garde son propre compteur : un inconnu qui s’acharne ne vous bloque pas.

## Double authentification

Paramètres utilisateur › Mon compte : scannez le QR code dans une application TOTP, saisissez le code à 6 chiffres, puis « Activer ». Le QR code est dessiné dans la page, sans service extérieur. Huit codes de secours s’affichent une seule fois ; chacun sert une fois.

Si vous perdez l’application et les codes, seul l’administrateur de l’instance peut vous rendre l’accès.

## Passkeys

Une passkey remplace le mot de passe par l’empreinte, le visage ou le code de votre appareil. Dans l’application Windows, c’est Windows Hello.

Elle exige une instance servie en `https://` sur un nom de domaine, ou `http://localhost` en développement : `127.0.0.1` et une adresse IP ne conviennent pas. Sans cela, les passkeys sont indisponibles. Détails et réglages : [Passkeys et QR Code](/guides/passkeys-qr).

## Connexion par QR Code

Sur un nouvel appareil, l’écran de connexion affiche un QR Code. Scannez-le depuis un appareil déjà connecté (Paramètres › Appareils), puis approuvez : le nouvel appareil ouvre sa session sans saisir de mot de passe.

## E-mail facultatif

rcord fonctionne sans adresse e-mail. Si l’administrateur a configuré un relais SMTP, vous pouvez en ajouter une, la vérifier, et recevoir un lien « Mot de passe oublié ? ». Sans relais, la réinitialisation passe par l’administrateur : voir [E-mail et SMTP](/guides/smtp).

## Sessions

Paramètres › Appareils liste chaque session : appareil, adresse approximative (réseau en `/24` ou `/48`, jamais l’adresse complète), date de connexion et dernière activité. « Révoquer » ferme une session aussitôt ; « Déconnecter toutes les autres sessions » les ferme toutes. Une session dure 14 jours par défaut.

## Conversations secrètes (E2EE)

Une conversation secrète est une conversation privée à deux dont le texte et les fichiers sont chiffrés sur votre appareil, avant l’envoi.

| Élément | Ce que fait rcord |
| --- | --- |
| Clé d’identité | Une clé d’échange et une clé de signature P-256, créées sur l’appareil, enveloppées par votre phrase de récupération puis gardées non extractibles |
| Appareils | Une clé par appareil, publiée dans une liste signée ; 5 appareils au plus, chacun avec son empreinte |
| Chiffrement | X3DH puis Double Ratchet entre chaque paire d’appareils, AES-256-GCM : chaque message a sa propre clé (confidentialité persistante) |
| Fichiers | Clé et IV propres à chaque fichier ; le serveur stocke un blob sans nom, sans type et sans miniature |
| Vérification | Un code de sécurité identique sur les deux appareils, à comparer hors de rcord |
| Clé qui change | Alerte persistante, et envoi bloqué jusqu’à votre confirmation |
| Appareil ajouté ou retiré | Alerte « Nouvel appareil pour … », gardée jusqu’à « J’ai pris connaissance » |
| Sauvegarde | Fichier chiffré par votre phrase de passe (PBKDF2-SHA256 à 600 000 itérations, AES-256-GCM), jamais envoyé au serveur |

Le serveur refuse tout texte clair dans une conversation secrète, et sa base ne contient ni le texte ni une entrée de recherche.

> [!WARNING] Ce que l’E2EE de rcord ne fait pas
> - Il ne couvre ni les salons de serveur, ni les groupes, ni la voix, ni la vidéo.
> - Un appareil ajouté ne lit pas les messages envoyés avant son ajout, sauf l’historique antérieur à la confidentialité persistante, lisible avec la clé restaurée.
> - Le texte déchiffré reste sur l’appareil pour réafficher l’historique, jusqu’à la suppression du message ou l’effacement des données du navigateur.
> - Une phrase de passe perdue rend la sauvegarde inutilisable.

## Ce que voit l’administrateur de l’instance

Tout ce qui n’est pas une conversation secrète est lisible par qui administre la machine : messages, fichiers, métadonnées. C’est le cas de tout service auto-hébergé. Choisissez une instance dont vous connaissez l’hébergeur.

## Vos données

- **Exporter** : « Exporter mes données (JSON) ».
- **Supprimer le compte** : votre profil est anonymisé, vos messages restent signés « Utilisateur supprimé », vos sessions, relations et préférences sont effacées. La suppression est refusée tant que vous possédez un serveur.

L’audit de sécurité complet et ses limites sont résumés dans [Sécurité et E2EE](/securite).
