---
title: Premier administrateur et réglages de l’instance
nav: Premier administrateur
group: installer
order: 6
summary: Inscription sur invitation, promotion par l’hôte, liste d’administrateurs et réglages du Panneau Admin.
---

Seul l’hôte nomme un administrateur : aucune route HTTP ne donne ce droit, et le premier compte inscrit n’a aucun privilège particulier.

## Prérequis

- Une instance qui répond en HTTPS.
- Un accès shell à la machine, avec l’environnement de rcord (`/etc/rcord/rcord.env`).

## Étapes

1. Si l’instance est en `invite_only`, créez un code d’invitation à usage unique.

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin invite --max-uses 1 --ttl-secs 3600'
```

2. Inscrivez-vous par l’interface sur `{{origin}}` avec ce code.
3. Activez la double authentification dans Paramètres → Mon compte. Sans elle, le Panneau Admin reste fermé (403 `40057`).
4. Promouvez votre compte depuis la machine.

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin promote <nom> --yes'
```

La commande ouvre directement la base (le serveur peut tourner), affiche `<identifiant> admin` et laisse une entrée `host` dans le journal de sécurité.

5. Posez l’identifiant affiché dans `RCORD_ADMIN_ALLOWLIST`, puis redémarrez `rcord-server`. Un drapeau d’administrateur posé par erreur en base ne suffira plus.

```env
RCORD_ADMIN_ALLOWLIST=<identifiant numérique>
RCORD_REGISTRATION_MODE=invite_only
```

6. Rechargez la page : le bouton « Administration » apparaît dans le panneau de votre compte.

> [!NOTE] `set -a` n’est pas un détail
> `set -a; . /etc/rcord/rcord.env` charge `DATABASE_URL` avant d’appeler le CLI. Sans elle, `rcord-cli` ouvrirait et migrerait une autre base, dans le dossier courant.

## Variables .env exactes

::env RCORD_ADMIN_ALLOWLIST RCORD_REGISTRATION_MODE RCORD_ENV RCORD_SESSION_TTL_SECS RCORD_ACCESS_TOKEN_TTL_SECS

## Réglages de l’instance

Panneau « Administration », section « Réglages », ou `rcord-cli admin settings` (sans option, la commande affiche les réglages en JSON). Un changement prend effet sans redémarrage.

| Réglage | Option du CLI | Défaut | Bornes |
| --- | --- | --- | --- |
| Mode d’inscription | `--registration-mode open\|invite-only\|closed` | ouvert | — |
| Quota par défaut d’un compte | `--default-quota-bytes <n>\|none` | illimité | positif ou vide |
| Taille maximale d’un fichier | `--max-file-bytes <n>` | 10 Mio | 1 024 octets à 500 Mio |
| Serveurs créés par compte | `--max-guilds-per-user <n>\|none` | illimité | 0 à 10 000 |
| Conservation des envois non rattachés | `--upload-retention-hours <n>` | 24 h | 1 à 720 |
| Conservation des messages | `--message-retention-days <n>\|none` | illimitée | 1 à 3 650 |
| Conservation des fichiers | `--attachment-retention-days <n>\|none` | illimitée | 1 à 3 650 |
| Conservation du journal d’audit | `--audit-retention-days <n>\|none` | illimitée | 1 à 3 650 |
| Quota de toute l’instance | `--instance-quota-bytes <n>\|none` | illimité | positif ou vide |
| Aperçus de liens | `--link-previews true\|false` | activés | — |

> [!WARNING] Les durées de conservation suppriment pour de bon
> Une fois réglées, la purge supprime définitivement les messages plus vieux que la durée, épinglés compris, avec leurs fichiers. Faites une sauvegarde avant de régler une durée pour la première fois.

### Aperçus de liens : la contrepartie

Quand un membre publie un lien, c’est le serveur qui va chercher le titre et la miniature, jamais le navigateur des membres. Les sites liés voient donc l’adresse IP publique de votre serveur, et n’importe quel membre peut lui faire visiter une adresse publique de son choix. Décochez « Aperçus de liens » pour que le serveur ne sorte jamais.

## Autres commandes d’administration

| Commande | Effet |
| --- | --- |
| `rcord-cli admin demote <nom> --yes` | Retire le droit d’administration. |
| `rcord-cli admin security-log` | Affiche le journal de sécurité (50 entrées par défaut). |
| `rcord-cli admin health-report` | Produit le rapport de santé de l’instance. |
| `rcord-cli admin announce` | Publie une annonce d’instance (niveaux `info`, `maintenance`, `security`). |
| `rcord-cli admin purge` | Lance la purge des données expirées. |

Les actions destructrices du Panneau Admin demandent de confirmer le mot de passe ou un code TOTP, valable 10 minutes : c’est le mode sudo.

## Vérification

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin security-log'
```

L’entrée `host` de la promotion apparaît en tête.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| 403 `40057` à l’ouverture du Panneau Admin | La double authentification n’est pas activée sur le compte. |
| 403 `40059` sur `/admin/…` | Le compte est administrateur en base mais absent de `RCORD_ADMIN_ALLOWLIST`. |
| 403 `40065` en changeant le mode d’inscription | `RCORD_REGISTRATION_MODE` est posé dans l’environnement : il prime sur le panneau. |
| `RCORD_INITIAL_ADMIN` ne fait rien | Cette variable n’existe plus : le serveur l’ignore et l’annonce dans son journal. |
