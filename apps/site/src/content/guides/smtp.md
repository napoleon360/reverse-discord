---
title: E-mail et relais SMTP
nav: E-mail et SMTP
group: compte
order: 1
summary: Pourquoi le port 25 échoue chez vous, quel relais brancher en 587 ou 465, et les enregistrements SPF, DKIM et DMARC.
---

L’e-mail est facultatif. Sans `RCORD_SMTP_HOST`, l’instance ne demande ni ne garde aucune adresse, et un mot de passe oublié se réinitialise depuis le Panneau Admin. Avec un relais, les membres peuvent ajouter une adresse à leur compte et utiliser « Mot de passe oublié ? ».

## Pourquoi pas le port 25

Envoyer directement depuis une box ou un Raspberry Pi ne fonctionne pas, pour trois raisons qui se cumulent :

- la plupart des fournisseurs d’accès ferment le port 25 en sortie sur les lignes résidentielles ;
- les plages d’adresses résidentielles figurent sur les listes de blocage des grands services de messagerie ;
- sans enregistrement inverse (PTR) à votre nom, vos messages partent en indésirables.

rcord tranche : `RCORD_SMTP_PORT=25` est refusé au démarrage. Passez par un relais d’envoi authentifié, celui de votre fournisseur de messagerie ou un service d’envoi transactionnel.

## Prérequis

- `RCORD_PUBLIC_URL` posé : c’est la seule source des liens des e-mails.
- Un compte chez un relais SMTP qui accepte la soumission authentifiée sur le port 587 (STARTTLS) ou 465 (TLS direct).
- La main sur la zone DNS du domaine de l’expéditeur.

## Étapes

1. Créez un identifiant d’envoi chez votre relais et notez l’hôte, le port, l’identifiant et le mot de passe.
2. Ajoutez les variables à l’environnement de `rcord-server`.

```env
RCORD_PUBLIC_URL={{origin}}
RCORD_SMTP_HOST=smtp.fournisseur.fr
RCORD_SMTP_PORT=587
RCORD_SMTP_TLS=starttls
RCORD_SMTP_USER=<identifiant du relais>
RCORD_SMTP_PASS=<mot de passe du relais>
RCORD_SMTP_FROM=rcord <rcord@{{host}}>
```

Pour un relais en TLS direct, remplacez les deux lignes du milieu :

```env
RCORD_SMTP_PORT=465
RCORD_SMTP_TLS=tls
```

3. Publiez les trois enregistrements DNS sur le domaine de `RCORD_SMTP_FROM`.

| Type | Nom | Valeur |
| --- | --- | --- |
| TXT (SPF) | `{{host}}` | `v=spf1 include:<domaine du relais> -all` |
| TXT ou CNAME (DKIM) | celui que donne le relais | la clé publique fournie par le relais |
| TXT (DMARC) | `_dmarc.{{host}}` | `v=DMARC1; p=quarantine; rua=mailto:postmaster@{{host}}` |

Durcissez DMARC en `p=reject` une fois les rapports propres.

4. Redémarrez `rcord-server`.

```bash
sudo systemctl restart rcord-server
```

## Variables .env exactes

::env RCORD_SMTP_HOST RCORD_SMTP_PORT RCORD_SMTP_TLS RCORD_SMTP_USER RCORD_SMTP_PASS RCORD_SMTP_FROM RCORD_PUBLIC_URL

## Vérification

1. Ouvrez Paramètres → Mon compte → E-mail, saisissez une adresse et confirmez par mot de passe, code 2FA ou passkey.
2. Un lien de vérification, valable 30 minutes et à usage unique, doit arriver. La page n’agit qu’après un clic : un scanner de liens qui l’ouvre ne consomme rien.
3. Sur l’écran de connexion, « Mot de passe oublié ? » est maintenant visible. Le lien de réinitialisation vaut 20 minutes.

Contrôlez ensuite les enregistrements depuis un autre poste :

```bash
dig +short TXT {{host}}
dig +short TXT _dmarc.{{host}}
```

## Ce que fait rcord, et ne fait pas

- Les liens sont construits depuis `RCORD_PUBLIC_URL`, jamais depuis l’en-tête `Host` d’une requête.
- Le jeton voyage dans le fragment de l’adresse (`#token=…`) : il n’atteint ni le serveur ni ses journaux.
- La réponse à « Mot de passe oublié ? » est identique, que l’adresse existe ou non.
- Une réinitialisation ferme toutes les sessions, mais ne retire ni la double authentification ni les passkeys.
- L’adresse n’est jamais montrée aux autres membres ; elle figure seulement dans votre compte et votre export de données.
- Un échange SMTP est borné à 15 s, une livraison à 30 s.

> [!NOTE] Non essayé contre un vrai relais
> D’après la fiche de parité du jalon J55, l’envoi réel par un relais SMTP n’a pas encore été essayé en conditions réelles : seuls les tests automatiques l’exercent. Faites l’essai de la section « Vérification » avant d’annoncer la fonction à vos membres.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Le serveur refuse de démarrer | `RCORD_SMTP_PORT=25`, `RCORD_SMTP_TLS=none`, `RCORD_SMTP_FROM` vide, `RCORD_PUBLIC_URL` vide, ou un seul de `RCORD_SMTP_USER` et `RCORD_SMTP_PASS` posé. |
| Journal `an e-mail could not be delivered` | Le relais a refusé : la catégorie de l’erreur suit le message. Vérifiez l’identifiant, le port et le mode TLS. |
| Les messages arrivent en indésirables | SPF, DKIM ou DMARC manquent ou ne correspondent pas au domaine de l’expéditeur. |
| « Mot de passe oublié ? » n’apparaît pas | L’instance n’a pas de SMTP configuré : le lien n’est affiché que si l’e-mail est actif. |
