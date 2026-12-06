# rcord-embedded-app

SDK officiel des applications embarquées de rcord : une page web chargée dans une iframe isolée dialogue avec rcord par un pont `postMessage` authentifié. TypeScript strict, aucune dépendance à l’exécution.

La référence du protocole est `docs/protocol/activities.md`.

## Ce que l’application reçoit, et ce qu’elle ne reçoit jamais

rcord monte l’application ainsi :

```html
<iframe
  sandbox="allow-scripts allow-forms allow-pointer-lock"
  allow="autoplay"
  referrerpolicy="no-referrer"
  src="https://votre-application.example/#rcord_token=<64 caractères hexadécimaux>"
></iframe>
```

- Sans `allow-same-origin`, la page a l’origine opaque `"null"` : pas de cookie, pas de `localStorage`, pas d’IndexedDB, pas de service worker. Gardez votre état en mémoire ou sur votre serveur.
- Sans `allow-popups` ni `allow-top-navigation`, la page n’ouvre aucune fenêtre et ne navigue pas hors de l’iframe.
- Le jeton de pont (256 bits, tiré par rcord à chaque montage) arrive dans le fragment `#`, jamais dans la query ni dans un en-tête : votre serveur ne le voit pas. Le SDK le lit, l’efface de la barre d’adresse et le joint à chaque message.
- L’application ne reçoit jamais le jeton de session rcord de l’utilisateur, ses cookies, ses autres serveurs, ses messages privés ni ses clés de chiffrement.

## Installation

```sh
cd sdk/embedded-app
npm ci
npm run build
```

`dist/index.js` est un module ES autonome : copiez-le à côté de votre page ou importez `rcord-embedded-app` depuis votre projet.

## Exemple

```ts
import { connect } from "rcord-embedded-app";

const app = connect();
const context = await app.ready();

console.log(context.user.username, context.participants.length);

app.onEvent((event) => {
  if (event.type === "context") {
    render(event.data);
  } else if (event.type === "action") {
    apply(event.data.user_id, event.data.payload);
  } else if (event.type === "closed") {
    stop(event.data.reason);
  }
});

await app.setReady();
await app.sendAction({ kind: "move", cell: 4 });
```

## API

| Appel | Effet |
| --- | --- |
| `connect(options?)` | Crée le client à partir du fragment de l’URL. Lève `BridgeError("missing_token")` hors de rcord. |
| `ready()` | Poignée de main obligatoire avant tout autre appel ; rend le contexte. |
| `getContext()` | Rend le contexte à jour. |
| `sendAction(payload)` | Relaie `payload` (JSON, 16 Kio au plus) à tous les participants. Réservé aux joueurs. |
| `setReady(ready = true)` | Marque le participant prêt dans le salon d’attente. |
| `requestLeave()` | Demande à rcord de fermer l’activité pour ce participant. |
| `authorize()` | Demande un code éphémère à échanger par votre serveur (voir plus bas). rcord demande son accord à la personne. |
| `onEvent(cb)` | Abonne `cb` aux événements ; rend la fonction de désabonnement. |
| `close()` | Détache le client de la fenêtre. |

Le contexte (`ActivityContext`) contient : `session_id`, `activity_id`, `channel` (`id`, `name`, `kind`, `guild_id`, `guild_name`), `user` et `participants` (`id`, `username`, `display_name`, `avatar_url`, `role`, `ready`, `connected`, `host`), `state` (`lobby`, `playing`, `finished`), `max_players`, `settings`, `shared_state`, `locale`, `theme` et `layout` (`focused`, `pip`, `fullscreen`). `avatar_url` est une adresse absolue vers l’instance (ou `null`) : les avatars sont publics, votre page peut les afficher dans un `<img>`.

Événements : `context` (participants, rôle, état ou réglages ont changé), `action` (action d’un joueur), `state` (état partagé publié par l’hôte), `rejected` (action refusée par le serveur : `rate_limited`, `payload_too_large`, `spectator`…), `layout`, `closed`.

Erreurs (`BridgeError.code`) : `missing_token`, `timeout`, `closed`, `payload_too_large`, `invalid_payload`, `refused`, `unavailable`, `rate_limited`.

## Limites

- 20 actions par seconde et par participant côté serveur, 16 Kio par action ; au-delà, l’événement `rejected` arrive et l’action n’est pas relayée.
- 60 messages par seconde sur le pont, 32 Kio par message ; l’excès est ignoré sans réponse.
- Un message sans le jeton exact, venu d’une autre fenêtre ou hors schéma est ignoré sans réponse.
- Si votre page se recharge ou navigue, rappelez `ready()` : rcord oublie la poignée de main à chaque nouveau chargement.

## Authentifier la personne côté serveur

`getContext()` suffit pour afficher un pseudo, mais une page peut mentir à son propre serveur. Pour une identité vérifiée :

1. Dans la page : `const { code } = await app.authorize();` (valable 60 s, une seule fois).
2. La page envoie `code` à votre serveur.
3. Votre serveur l’échange avec le jeton de robot de votre application :

```sh
curl -X POST https://votre-instance.example/api/v1/activities/codes/exchange \
  -H "Authorization: Bot <jeton du robot>" \
  -H "Content-Type: application/json" \
  -d '{"code":"<code reçu>"}'
```

Réponse : `{ user: { id, username, display_name, avatar_url }, session_id, activity_id, channel_id, guild_id, role, host, issued_at }`. C’est une assertion d’identité, pas un jeton d’accès : elle n’ouvre aucune route de l’API au nom de la personne. Ici `avatar_url` est un chemin relatif à l’instance (`/api/v1/avatars/…`). Un code inconnu, expiré, déjà utilisé ou émis pour une autre application rend le code d’erreur `40121`.

## Déclarer l’application

Dans rcord : Paramètres → Développeur → votre application → onglet « Activité ». L’adresse d’entrée doit être en `https://`, sur un nom de domaine public, sans port, sans identifiants `user:pass@` et sans fragment. L’application n’apparaît dans le lanceur qu’après l’approbation de l’administrateur de l’instance ; changer l’adresse renvoie l’application en attente. Les applications embarquées s’ouvrent dans le client web ; `rcord.exe` affiche un message qui y renvoie.

## Développement

```sh
npm run check
npm test
```
