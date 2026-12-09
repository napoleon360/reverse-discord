---
title: Vérification de domaine
nav: Domaine
group: oauth
order: 7
summary: Prouver la possession d’un nom de domaine par un enregistrement TXT ou un fichier .well-known, sans aucune clé.
---

Un membre peut afficher sur son profil un nom de domaine qu’il contrôle. rcord le vérifie lui-même, par DNS ou par un fichier servi en HTTPS. Aucune clé n’est à créer : il faut seulement que le serveur sache résoudre des noms.

## Prérequis

- Sous Linux : rien. Le serveur prend le premier `nameserver` de `/etc/resolv.conf`.
- Ailleurs (Windows) : `RCORD_DNS_RESOLVER`, sinon la vérification de domaine est indisponible. `run-local.ps1` le pose d’après la configuration DNS du système.

## Étapes

### Côté administrateur

1. Hors Linux, indiquez un résolveur.

```env
RCORD_DNS_RESOLVER=<ip du résolveur>
```

2. Redémarrez `rcord-server` : le journal doit lister `domain` dans `available=`.

### Côté membre

1. Dans Paramètres → Connexions, choisissez le domaine et saisissez son nom. rcord affiche un jeton de vérification.
2. Publiez ce jeton de l’une des deux façons.

| Méthode | Où | Contenu |
| --- | --- | --- |
| DNS | Enregistrement TXT sur `_rcord.<domaine>` | `rcord-verification=<jeton>` |
| Fichier | `https://<domaine>/.well-known/rcord-verification.txt` | `rcord-verification=<jeton>` |

3. Lancez la vérification. Le domaine vérifié rejoint vos connexions.

## Variables .env exactes

::env RCORD_DNS_RESOLVER

## Vérification

Contrôlez l’enregistrement avant de lancer la vérification :

```bash
dig +short TXT _rcord.exemple.fr
curl -s https://exemple.fr/.well-known/rcord-verification.txt
```

## Garde-fous du serveur

- Le serveur n’ouvre de connexion que vers des adresses publiques qu’il a résolues lui-même : jamais la boucle locale, un réseau privé ni l’adresse de métadonnées d’un hébergeur.
- Le fichier est lu en HTTPS sur le port 443 seulement, en 5 secondes et 4 Kio au plus, avec trois redirections au plus, chacune revérifiée.
- Dix vérifications de domaine par 10 minutes ; cinq domaines au plus par compte.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| La tuile du domaine est « Non configuré » | Aucun résolveur : posez `RCORD_DNS_RESOLVER`. |
| La vérification échoue alors que l’enregistrement existe | La propagation DNS n’est pas terminée, ou le TXT est posé sur le domaine nu au lieu de `_rcord.<domaine>`. |
| Le fichier `.well-known` est refusé | Il est servi en HTTP, sur un autre port que 443, dépasse 4 Kio ou contient autre chose que la ligne attendue. |
