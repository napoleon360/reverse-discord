---
title: Écrire un robot avec les SDK
nav: SDK TypeScript et Python
group: exploitation
order: 3
summary: Deux SDK officiels en version 0.3.0, sans dépendance d’exécution, avec les exemples réels du dépôt.
---

rcord a sa propre API de robots : commandes slash, menus contextuels, boutons, menus, modales, fichiers, messages privés, voix. Deux SDK officiels la couvrent, à parité : `sdk/ts` pour TypeScript et JavaScript, `sdk/python` pour Python. Nex, le bot officiel, est écrit avec le SDK Python.

| | TypeScript | Python |
| --- | --- | --- |
| Paquet | `rcord-bot` 0.3.0 | `rcord_bot` 0.3.0 |
| Environnement | Node 22 ou plus récent | Python 3.11 ou plus récent, `asyncio` |
| Dépendances d’exécution | aucune (`fetch` et `WebSocket` natifs) | aucune (bibliothèque standard seule) |
| Typage | `tsc --strict` | `pyright --strict`, `py.typed` |

## Prérequis

- Une instance rcord joignable en `https://`, ou sur la boucle locale.
- Un compte sur l’instance, pour créer l’application dans le Portail Développeur.

## Étapes

1. Dans rcord, ouvrez Paramètres utilisateur › Portail Développeur, onglet « Applications et robots », et créez une application.
2. Onglet « Robot » : copiez le jeton. Il n’est affiché qu’une fois ; s’il fuit, utilisez « Réinitialiser le jeton ».
3. Dans « Intents du gateway », cochez ceux dont le robot a besoin : Serveurs, Membres, Messages, Contenu des messages, États vocaux.
4. Onglet « Installation » : cochez les permissions voulues, ouvrez le lien d’installation et choisissez le serveur.
5. Installez le SDK depuis le dépôt.

```bash
cd reverse-discord/sdk/ts && npm install && npm run build
cd ~/mon-robot && npm install ~/reverse-discord/sdk/ts
```

```bash
pip install ~/reverse-discord/sdk/python
```

6. Écrivez le robot. Les deux exemples ci-dessous sont ceux des README des SDK, avec l’adresse de votre instance.

```ts
import { ActionRowBuilder, ButtonBuilder, EmbedBuilder, RcordBot, SlashCommandBuilder } from "rcord-bot";

const bot = new RcordBot({ token: process.env.RCORD_BOT_TOKEN ?? "", baseUrl: "{{origin}}", syncCommands: true });

bot.commands.command({
  data: new SlashCommandBuilder().setName("ping").setDescription("Mesure la latence"),
  run: (interaction) =>
    interaction.reply({
      embeds: [new EmbedBuilder().setTitle("Pong !").setColor(0x5865f2)],
      components: [new ActionRowBuilder(ButtonBuilder.primary("ping:again", "Relancer"))],
    }),
});
bot.commands.button("ping:again", (interaction) => interaction.replyEphemeral("Encore là !"));

await bot.start();
```

```python
import os

from rcord_bot import ActionRowBuilder, ButtonBuilder, EmbedBuilder, Interaction, RcordBot, SlashCommandBuilder

bot = RcordBot(os.environ["RCORD_BOT_TOKEN"], "{{origin}}", sync_commands=True)


@bot.slash(SlashCommandBuilder("ping", "Mesure la latence"))
async def ping(interaction: Interaction) -> None:
    embed = EmbedBuilder("Pong !", color=0x5865F2)
    await interaction.reply(embeds=[embed], components=[ActionRowBuilder(ButtonBuilder.primary("ping:again", "Relancer"))])


@bot.button("ping:again")
async def again(interaction: Interaction) -> None:
    await interaction.reply_ephemeral("Encore là !")


bot.run()
```

7. Lancez-le avec le jeton dans l’environnement, jamais dans le code.

```bash
RCORD_URL="{{origin}}" RCORD_BOT_TOKEN="votre-jeton" node examples/community-bot.ts
RCORD_URL="{{origin}}" RCORD_BOT_TOKEN="votre-jeton" python examples/community_bot.py
```

## Variables .env exactes

Les exemples des SDK lisent deux variables :

| Variable | Rôle |
| --- | --- |
| `RCORD_BOT_TOKEN` | Jeton du robot. |
| `RCORD_URL` | Adresse de l’instance. |

## Vérification

- Avec `syncCommands: true` (ou `sync_commands=True`), le robot enregistre ses commandes au premier `READY` : `/ping` apparaît dans le menu slash du serveur.
- `bot.latencyMs` donne la latence du battement du gateway.

## Les exemples du dépôt

| Fichier | Contenu |
| --- | --- |
| `sdk/ts/examples/starter-bot.ts`, `sdk/python/examples/starter_bot.py` | `/ping`, `/ticket` (modale, réponse différée, suivi éphémère), `/radio`. |
| `sdk/ts/examples/community-bot.ts`, `sdk/python/examples/community_bot.py` | Robot communautaire en six cogs : accueil, utilitaires, modération, tickets et candidatures, menu de rôles, radio. |
| `bots/nex-rcord/` | Nex, le robot complet et maintenu. Partez de lui pour un vrai serveur, des exemples pour apprendre. |

## Ce que le SDK fait pour vous

- **Débit.** Une fenêtre glissante tient d’avance le plafond de 20 requêtes par 10 secondes du robot, en réservant 4 places aux réponses d’interaction. Un 429 met la file en pause le temps annoncé.
- **Échéances.** Une commande slash doit répondre en 5 000 ms, un menu en 3 000 ms. `autoDefer` diffère la réponse une seconde avant l’échéance ; le jeton d’interaction vaut ensuite 15 minutes.
- **Transport.** Le jeton ne part qu’en `https://` et `wss://`, ou vers la boucle locale. Une adresse `http://` vers une autre machine lève une erreur dès la construction du client.
- **Gateway.** Reprise après coupure, attente exponentielle de 0,5 à 60 s, arrêt sur jeton refusé.
- **Erreurs typées.** Chaque refus de l’API devient une sous-classe de `RcordApiError`, avec son code.
- **Voix.** Une connexion par serveur, paquets Opus de 20 ms, lecture de fichiers Ogg Opus, pont ffmpeg facultatif. Un robot n’entend jamais le salon.

Encodez vos propres fichiers audio pour la voix :

```bash
ffmpeg -i musique.mp3 -c:a libopus -frame_duration 20 musique.opus
```

## Limites de l’API des robots

| Limite | Valeur |
| --- | --- |
| Commandes slash par portée | 50 |
| Menus contextuels par type et par portée | 5 |
| Embeds par message | 10, 6 000 caractères au total |
| Rangées de composants | 5 rangées de 5 boutons, ou un menu seul |
| Raison d’audit (`X-Audit-Log-Reason`) | 512 caractères |

Le protocole complet est décrit dans `docs/protocol/` du dépôt : `rest-api.md`, `gateway.md`, `voice.md` et `activities.md`.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| `TypeError` à la construction du client | L’adresse est en `http://` vers une autre machine. Utilisez `https://`. |
| Le robot ne lit pas le texte des messages | L’intent « Contenu des messages » n’est pas coché : rcord masque le texte aux robots qui ne l’ont pas. |
| `InteractionExpiredError` | La réponse est partie après l’échéance : activez `autoDefer`. |
| Fermeture `4014` du gateway | Le jeton est refusé ou une limite de sessions est atteinte : le SDK s’arrête. |
| Une réponse éphémère refuse un fichier | C’est la règle : une réponse éphémère ne porte pas de fichier. |
