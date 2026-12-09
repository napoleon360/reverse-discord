---
title: Passkeys, domaine HTTPS et QR Code
nav: Passkeys et QR Code
group: compte
order: 2
summary: RCORD_PUBLIC_URL, l’identifiant de partie de confiance, localhost contre 127.0.0.1 et Windows Hello dans rcord.exe.
---

Une passkey est liée à un nom d’hôte, pas à un serveur. Le choix de `RCORD_PUBLIC_URL` décide donc de tout : il se fait une fois, avant d’inviter vos membres.

## Ce que votre adresse donne

Avec l’adresse saisie dans la barre de domaine, rcord dérive :

| Élément | Valeur |
| --- | --- |
| `RCORD_PUBLIC_URL` | `{{origin}}` |
| Identifiant de la partie de confiance (RP ID) | `{{host}}` |
| Origines admises | `{{origin}}` et `https://<RCORD_PUBLIC_HOST>` |

> [!WARNING] Changer d’hôte invalide toutes les passkeys
> Le RP ID est l’hôte de `RCORD_PUBLIC_URL`. Si vous changez de nom de domaine plus tard, toutes les passkeys déjà enregistrées deviennent inutilisables.

## Prérequis

- Un nom d’hôte fixe servi en HTTPS : voir [Caddy et HTTPS](/guides/caddy-https).
- Un navigateur ou un appareil qui prend en charge WebAuthn avec vérification de l’utilisateur (Windows Hello, Touch ID, clé de sécurité avec code).

## Étapes

1. Posez l’origine publique, sans chemin.

```env
RCORD_PUBLIC_URL={{origin}}
RCORD_PUBLIC_HOST={{host}}
```

2. Redémarrez `rcord-server`.
3. Dans Paramètres → Mon compte → Passkeys, choisissez « Ajouter une passkey », donnez-lui un nom (« Windows Hello », « YubiKey »…) et confirmez par mot de passe ou code 2FA.
4. Déconnectez-vous, puis choisissez « Se connecter avec une passkey » sur l’écran de connexion : aucun nom d’utilisateur n’est demandé.

### En développement local : `localhost`, pas `127.0.0.1`

WebAuthn refuse les adresses IP comme RP ID. Une adresse IP dans `RCORD_PUBLIC_URL` désactive donc les passkeys, y compris `http://127.0.0.1:8080`, que pose `run-local.ps1` par défaut.

```powershell
$env:RCORD_PUBLIC_URL = "http://localhost:8080"
.\tools\scripts\run-local.ps1
```

Ouvrez ensuite la page sur `http://localhost:8080`, pas sur `127.0.0.1`. Sans `RCORD_PUBLIC_URL`, hors production, l’instance accepte `localhost` sur tout port, pour le développement seulement.

### Navigateur ou `rcord.exe`

| | Client web | `rcord.exe` |
| --- | --- | --- |
| Mécanisme | API WebAuthn du navigateur | Windows Hello par `webauthn.dll` |
| Authentificateurs | Ceux du navigateur et du système | Windows Hello, clés USB, téléphone |
| Garde-fou | Le navigateur vérifie l’origine | L’application refuse toute demande dont le RP ID ne couvre pas l’hôte du serveur connecté |

> [!NOTE] Non essayé avec un vrai Windows Hello
> Le chemin `webauthn.dll` de `rcord.exe` est compilé et testé unitairement, mais la fiche de parité du jalon J55 le marque « non essayé avec un vrai Windows Hello ». Le client web, lui, est vérifié avec l’authentificateur virtuel de Chrome.

## Règles du serveur

- Passkeys découvrables, vérification de l’utilisateur obligatoire : une passkey vérifiée connecte seule, sans mot de passe ni code TOTP.
- Dix passkeys au plus par compte.
- Une passkey sert aussi à confirmer une action sensible (mode sudo).
- Le compteur de signature est contrôlé : une valeur qui recule est rejetée et déclenche une alerte de sécurité.
- Supprimer une passkey demande une confirmation récente et laisse une alerte dans le compte système.

## Connexion par QR Code

Le QR Code sert à connecter un nouvel appareil depuis un appareil déjà connecté, sans retaper le mot de passe.

1. Sur le nouvel appareil, choisissez « Se connecter avec un QR Code » sur l’écran de connexion. Le code vaut 2 minutes ; « Nouveau code » en tire un autre.
2. Sur l’appareil déjà connecté, ouvrez Paramètres → Appareils → « Connecter un appareil par QR Code ».
3. Scannez avec la caméra si le navigateur sait lire un QR Code, sinon collez le contenu du code.
4. Vérifiez l’adresse, l’appareil et le navigateur affichés, puis validez.

Le QR Code ne contient qu’un jeton de 256 bits. Le secret qui récupère la session reste dans la page qui a affiché le code : scanner le code ne suffit pas à voler la session. Seules des empreintes SHA-256 sont en base, et chaque approbation laisse une alerte de sécurité.

> [!WARNING] Ne validez jamais un QR Code reçu d’un tiers
> Un QR Code envoyé par quelqu’un d’autre connecterait son appareil à votre compte. rcord l’affiche à chaque approbation.

Le lien `rcord://qr-login/…` n’est pas pris en charge par `rcord.exe` : l’application photo d’un téléphone ne peut pas lancer l’approbation.

## Variables .env exactes

::env RCORD_PUBLIC_URL RCORD_PUBLIC_HOST

## Vérification

- Dans Mon compte → Passkeys, la passkey ajoutée apparaît avec son nom.
- Une connexion par passkey crée une session visible dans Paramètres → Appareils.
- Dans `rcord.exe`, l’ajout d’une passkey ouvre la fenêtre Windows Hello.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Le bouton « Ajouter une passkey » est absent | Le navigateur n’a pas WebAuthn, ou `RCORD_PUBLIC_URL` contient une adresse IP. |
| Pas de passkey en local | La page est ouverte sur `127.0.0.1` : utilisez `http://localhost:<port>` et la même valeur dans `RCORD_PUBLIC_URL`. |
| Les passkeys ne marchent plus après un changement de domaine | Le RP ID a changé : chaque membre doit en enregistrer une nouvelle. |
| `rcord.exe` refuse la demande | Le RP ID de l’instance ne couvre pas l’hôte auquel l’application est connectée. |
| Trop de QR Codes | La création est limitée en débit : attendez quelques minutes. |
