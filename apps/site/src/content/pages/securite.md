---
title: Sécurité et chiffrement
nav: Sécurité & E2EE
group: pages
order: 1
summary: Ce que rcord protège, ce qu’il ne protège pas, et le résultat de l’audit offensif du dépôt, corrections et points ouverts compris.
---

rcord est un logiciel auto-hébergé : la personne qui administre la machine est dans le périmètre de confiance. Cette page dit ce que le code garantit contre tous les autres, et ce qu’il ne garantit pas.

## Modèle de menace

| Attaquant | Dans le périmètre |
| --- | --- |
| Inconnu anonyme sur Internet | Oui |
| Membre, modérateur, propriétaire de robot | Oui |
| Site tiers (CSRF, XSS) | Oui |
| Voleur de jeton de session | Oui |
| Personne qui contrôle la machine, le compte système ou le proxy TLS | Non |

## Ce qui protège le transport

- Le serveur ne répond en HTTP clair qu’à sa propre machine. Toute autre requête doit passer par un proxy de confiance en `https://`, qui prouve son identité par `RCORD_PROXY_SECRET` ; sinon elle reçoit 403 (code `40030`).
- La voix et la vidéo passent en DTLS-SRTP jusqu’au relais média ou jusqu’à l’autre navigateur.
- Les liens de fichiers sont signés et expirent.
- Les fichiers envoyés sont servis en `text/plain` ou sous une CSP `sandbox`. Les images sont ré-encodées sans leurs métadonnées.

## Ce qui protège les comptes

| Mécanisme | Détail |
| --- | --- |
| Mots de passe | Argon2id, 12 à 128 caractères, refus des plus courants |
| Verrouillage progressif | Après 5 échecs consécutifs, refus pendant 30 secondes, puis 60, 120, jusqu’à 15 minutes (429, code `40064`) ; un appareil déjà connu du titulaire a son propre compteur |
| Double authentification | TOTP, huit codes de secours ; secrets chiffrés en AES-256-GCM |
| Passkeys | WebAuthn, Windows Hello dans l’application de bureau |
| Sessions | Jeton d’accès court et jeton de rafraîchissement rotatif, avec détection de vol |
| Origine | Contrôle de l’en-tête `Origin` pour l’API et les WebSocket |

## Ce qui protège l’administration

- Aucun compte ne devient administrateur par l’interface : la promotion se fait par `rcord-cli`, sur la machine.
- Le Panneau Admin exige la double authentification, et ses actions destructrices un mode sudo de 10 minutes.
- Avec `RCORD_ENV=production`, le serveur refuse de démarrer sans secrets forts.
- Chaque action sensible est écrite dans un journal de sécurité.

Détails : [Premier administrateur](/guides/premier-admin).

## Ce qui protège des contenus hostiles

- Aucun HTML n’est interprété dans les messages.
- Les aperçus de liens sont récupérés par le serveur, derrière une garde anti-SSRF avec épinglage DNS : les adresses privées, locales et de métadonnées sont refusées.
- Le CSS personnalisé reste sur l’appareil et passe par un assainisseur ; aucun JavaScript n’est exécuté.
- Les jetons OAuth des connexions de comptes sont chiffrés en base (AES-256-GCM).

## Chiffrement de bout en bout

Il couvre les **conversations secrètes**, à deux : texte et fichiers sont chiffrés sur l’appareil (X3DH et Double Ratchet sur P-256, puis AES-256-GCM, une clé par appareil). Le serveur refuse tout texte clair dans une telle conversation et sa base n’en contient aucun.

> [!WARNING] Limites du chiffrement de bout en bout
> - Il ne couvre ni les salons de serveur, ni les groupes, ni la voix, ni la vidéo.
> - Les messages écrits avant la confidentialité persistante (constat SEC-044, corrigé depuis J59b) restent lisibles par la clé d’identité.
> - Le texte déchiffré ne déclenche plus d’aperçu, de carte d’invitation ni d’image d’emoji, mais le premier bloc de code affiché charge encore un module commun du client web (SEC-048, atténué, ouvert).

Usage et sauvegarde des clés : [Sécurité du compte et E2EE](/fonctionnalites/compte-securite).

## L’audit offensif du dépôt {#audit}

Un audit en boîte blanche a couvert tout le dépôt : serveur, base, protocole, relais média, CLI, interface, application de bureau, SDK et scripts de déploiement. Pour chaque route, le chemin a été tracé de l’enregistrement au point d’arrivée. Le rapport complet est `docs/audit-securite.md`.

Aucune faille critique : pas de prise de contrôle de compte sans prérequis, pas d’injection SQL ni de XSS stockée, pas de SSRF vers le réseau interne, pas de contournement de l’administration.

| Sévérité | Constats | Corrigés depuis |
| --- | --- | --- |
| Critique | 0 | sans objet |
| Haute | 2 | 2 |
| Moyenne | 16 | 16 |
| Faible | 29 | voir ci-dessous |
| Informationnelle | 19 | voir ci-dessous |
| **Total** | **66** | **49** |

Les deux constats de sévérité haute, corrigés et verrouillés par des tests :

- **SEC-001** : un membre qui avait « Gérer les salons » pouvait s’ouvrir un salon qui lui était caché.
- **SEC-002** : les places des WebSocket étaient prises avant toute authentification, ce qui permettait de saturer l’instance.

### Constats encore ouverts

SEC-024 (lien de départ de connexion transmissible) et SEC-055 (jetons OAuth non liés à leur colonne) sont corrigés depuis J57. SEC-044 (clé E2EE extractible, sans confidentialité persistante) est corrigé depuis J59b. Dix-sept constats faibles ou informationnels restent ouverts : SEC-032, 036, 040, 048, 050, 051, 053, 054, 056 à 062, 064 et 065. Les plus utiles à connaître :

| Constat | Ce que cela veut dire pour vous |
| --- | --- |
| SEC-048 | Le texte déchiffré d’une conversation secrète peut déclencher des requêtes vers le serveur. |
| SEC-050 | Un thème CSS importé peut dessiner une fausse invite. N’importez que des thèmes que vous avez lus. |

> [!NOTE] Limite de la méthode
> L’audit est une analyse statique : aucune instance n’a été attaquée en conditions réelles, et les débits cités pour les dénis de service sont calculés à partir des constantes du code. Il ne remplace pas un audit externe indépendant, que rcord n’a pas eu.

## Durcissement d’une instance

1. Servez l’instance en `https://`, derrière Caddy, avec `RCORD_PROXY_SECRET`.
2. Gardez `RCORD_REGISTRATION_MODE=invite_only`.
3. N’ouvrez que 443 et 50000/udp : voir [Vocal, TURN et pare-feu](/guides/vocal-turn-pare-feu).
4. Gardez une copie hors machine de `RCORD_TOTP_SECRET` et de `RCORD_OAUTH_ENC_KEY`.
5. Sauvegardez : voir [Sauvegardes](/guides/sauvegardes).

## Signaler une vulnérabilité

Signalez-la en privé par l’onglet Security › Report a vulnerability du dépôt GitHub, jamais par un ticket public. `SECURITY.md`, à la racine du dépôt, décrit le modèle de sécurité codé et les délais de réponse visés.
