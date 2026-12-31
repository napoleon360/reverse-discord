# « Se connecter avec rcord » (OAuth 2.0) : fiche de référence Discord (J66a)

Relevée le 30 décembre 2026, avant le code, d'après la documentation officielle :

- https://docs.discord.com/developers/topics/oauth2.md (adresses, portées, flux, PKCE, `state`, `prompt`, robots, révocation) ;
- https://docs.discord.com/developers/resources/user.md (`/users/@me`, `/users/@me/guilds`, `/users/@me/guilds/{id}/member`) ;
- https://docs.discord.com/developers/discord-social-sdk/development-guides/unlinking-accounts.md (page « Authorized Apps », retrait d'un accès) ;
- https://www.digitalcitizen.life/how-to-see-and-deauthorize-apps-connected-to-your-discord-account/ (chemin dans les paramètres ; source non officielle).

Les documents officiels consultés ne décrivent pas mot à mot l'écran de consentement : les lignes qui le concernent partent de ce que la documentation dit des droits demandés, pas d'une capture.

Marques : **identique**, **adapté à rcord** (avec la raison), **non fait** (avec la raison).

## Site et protocole

| Discord | rcord | Marque |
|---|---|---|
| Page `/oauth2/authorize` avec `client_id`, `redirect_uri`, `response_type`, `scope`, `state` | Même adresse, mêmes paramètres | identique |
| `POST /oauth2/token` en formulaire seulement (`authorization_code`, `refresh_token`) | `POST /api/v1/oauth2/token`, en formulaire seulement | identique |
| `POST /oauth2/token/revoke` | `POST /api/v1/oauth2/token/revoke` (RFC 7009) | identique |
| Révoquer un jeton coupe tous les jetons de cet accord | Révoquer un jeton coupe les jetons de cette connexion (accès et rafraîchissement) ; la personne coupe tout d'un geste dans ses paramètres | adapté à rcord : deux appareils de la même personne ne se déconnectent pas l'un l'autre |
| `/.well-known/oauth-authorization-server` | Même adresse, même contenu (RFC 8414) | identique |
| `/.well-known/openid-configuration` et portée `openid` | Absents | non fait : rcord ne signe pas de jeton d'identité ; `/oauth2/users/@me` rend le même service |
| Authentification du client par en-tête ou dans le corps | Les deux | identique |
| PKCE facultatif en `S256`, `plain` refusé | `S256` accepté pour tous, obligatoire pour un client public, `plain` refusé | adapté à rcord : un client sans secret n'est protégé que par PKCE |
| `state` facultatif et recommandé, renvoyé tel quel | Idem, 1 024 caractères au plus | identique |
| `iss` ajouté au retour (RFC 9207) | Idem | identique |
| Flux implicite (`response_type=token`) | Refusé | non fait : ce flux met un jeton dans une adresse ; la RFC 9700 le déconseille |
| `client_credentials` | Refusé | non fait : le jeton du robot ou la session du propriétaire suffisent |
| `prompt=none` : pas d'écran si l'accord existe déjà | L'écran est toujours montré | adapté à rcord : rien n'est accordé sans un clic |
| Jeton d'accès de 7 jours | 1 heure, rafraîchissement de 30 jours à usage unique | adapté à rcord : un jeton volé sert moins longtemps |
| Adresses de retour enregistrées et comparées à l'identique | Idem ; 10 au plus ; `https` obligatoire sauf sur la machine de la personne, où le port est libre (RFC 8252) | adapté à rcord : les schémas `monapp://` sont refusés, une autre application peut les capter |
| Erreurs renvoyées au site par redirection | L'erreur s'affiche chez rcord ; le site ne la reçoit que si la personne clique | adapté à rcord : rien ne part avant un clic |

## Portées

| Discord | rcord | Marque |
|---|---|---|
| `identify` | Identifiant, pseudo, nom affiché, avatar, bannière | identique |
| `email` (`email` et `verified`) | Adresse vérifiée seulement ; sans adresse vérifiée, même réponse que refusée | adapté à rcord : une adresse non prouvée ne sert pas à connecter |
| `guilds` | Serveurs, propriétaire, permissions du membre | identique |
| `guilds.members.read` | Surnom, identifiants des rôles et date d'arrivée dans un serveur ; suit la case des serveurs | adapté à rcord : sinon un site devinerait un serveur en essayant son numéro |
| `bot` avec `permissions`, `guild_id`, `disable_guild_select` | Idem, permissions décochables | identique |
| `applications.commands` | Accepté avec `bot`, dont les commandes arrivent déjà ; refusé seul | adapté à rcord : une commande sans robot n'existe pas encore |
| `integration_type` (installation sur un compte) | Absent | non fait : rcord n'installe une application que sur un serveur |
| `connections`, `guilds.join`, `gdm.join`, `rpc…`, `role_connections.write`, `webhook.incoming`, `messages.read`, `activities.*`, `relationships.read`, `voice`… | Refusées par `invalid_scope` | non fait : aucune ne fait partie de ce jalon ; plusieurs toucheraient aux messages ou aux relations |
| Une portée peut être demandée seule | `email`, `guilds` et `guilds.members.read` demandent aussi `identify` | adapté à rcord : décocher les deux cases ne doit pas donner un accord vide |

## Écran de consentement

| Discord | rcord | Marque |
|---|---|---|
| Nom, icône et badge de l'application, compte connecté, changement de compte | Idem | identique |
| Droits demandés en langage courant, et ce que l'application ne pourra pas faire | Idem, toujours visibles sans clic | identique |
| Adresse de retour | Adresse complète et domaine en grand, en forme `xn--` s'il contient des lettres étrangères | adapté à rcord : la personne reconnaît le site avant d'accepter |
| Bouton d'accord | « Autoriser » attend une seconde au premier plan, sans autre clic ; une application renommée ou modifiée entre-temps est relue | adapté à rcord : un double clic fait ailleurs n'accorde rien |
| Droits accordés en bloc | L'adresse e-mail et la liste des serveurs se décochent | adapté à rcord : vie privée |
| Compte de mineur | Ces deux droits sont décochés et verrouillés ; le site reçoit la même réponse que pour un refus. Les accès déjà donnés qui portaient un de ces droits sont retirés quand le compte devient protégé | adapté à rcord : le site ne doit pas apprendre que le compte est protégé |
| Personne non connectée : connexion puis retour à la demande | Idem | identique |
| Choix du serveur et permissions pour un robot | Idem, mêmes contrôles que `/bot-invite/` | identique |

## Compte de la personne

| Discord | rcord | Marque |
|---|---|---|
| Paramètres, « Applications autorisées » : liste, date, droits | Idem, avec la dernière utilisation | identique |
| « Retirer l'autorisation » | « Révoquer l'accès », confirmé, effet immédiat | identique |
| Changement de mot de passe | Coupe tous les accès donnés | adapté à rcord : un accès donné par un intrus tombe avec lui |
| Se déconnecter de tous les appareils | Ne coupe pas les accès donnés aux sites | identique |

## Portail développeur

| Discord | rcord | Marque |
|---|---|---|
| Identifiant client, secret montré une fois, réinitialisation confirmée | Idem ; le secret est gardé en empreinte | identique |
| Case « Public Client » | Idem ; elle efface le secret | identique |
| Liste des adresses de retour | Idem | identique |
| Générateur d'adresse d'autorisation (portées, permissions, adresse) | Idem | identique |
| Lien d'installation dans la fiche du robot | `/bot-invite/…` garde son écran et ses réponses | identique |
