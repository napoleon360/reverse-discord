<script lang="ts">
  import type { DmPrivacy, FriendRequestPrivacy } from "../lib/api";
  import { app, updateSettings } from "../lib/store";

  type Choice<T> = { value: T; label: string; help: string };

  const DM_CHOICES: readonly Choice<DmPrivacy>[] = [
    {
      value: "everyone",
      label: "Tout le monde",
      help: "N'importe quel compte de l'instance peut ouvrir une conversation avec vous.",
    },
    {
      value: "requests",
      label: "Demandes de messages pour les non-amis (recommandé)",
      help: "Un membre de vos serveurs qui n'est pas votre ami attend votre accord dans « Demandes de messages », sans le savoir.",
    },
    {
      value: "guild_members",
      label: "Membres de mes serveurs et amis",
      help: "Vos amis et les personnes qui partagent un serveur avec vous.",
    },
    {
      value: "friends_only",
      label: "Amis seulement",
      help: "Seuls vos amis peuvent ouvrir une nouvelle conversation.",
    },
  ];
  const FRIEND_CHOICES: readonly Choice<FriendRequestPrivacy>[] = [
    {
      value: "everyone",
      label: "Tout le monde",
      help: "Toute personne qui connaît votre nom d'utilisateur peut vous inviter.",
    },
    {
      value: "guild_members",
      label: "Membres de mes serveurs",
      help: "Seulement les personnes qui partagent un serveur avec vous.",
    },
    {
      value: "none",
      label: "Personne",
      help: "Vous seul envoyez des demandes ; celles que vous envoyez restent acceptables.",
    },
  ];

  const dmPrivacy = $derived<DmPrivacy>($app.settings.ui.dm_privacy ?? "requests");
  const friendPrivacy = $derived<FriendRequestPrivacy>(
    $app.settings.ui.friend_request_privacy ?? "everyone",
  );
</script>

<div class="privacy">
  <fieldset class="ui-section" data-testid="privacy-dm">
    <legend>Qui peut m'envoyer un message privé</legend>
    <div class="choices" role="radiogroup" aria-label="Qui peut m'envoyer un message privé">
      {#each DM_CHOICES as choice (choice.value)}
        <label class="ui-choice wide">
          <input
            type="radio"
            name="dm-privacy"
            value={choice.value}
            checked={dmPrivacy === choice.value}
            data-testid={`privacy-dm-${choice.value}`}
            onchange={() => updateSettings({ ui: { dm_privacy: choice.value } })}
          />
          <span class="text">
            <strong>{choice.label}</strong>
            <small>{choice.help}</small>
          </span>
        </label>
      {/each}
    </div>
    <p class="ui-hint">
      Ce réglage vaut pour les nouvelles conversations ; celles déjà ouvertes restent dans votre liste.
    </p>
  </fieldset>

  <fieldset class="ui-section" data-testid="privacy-friends">
    <legend>Qui peut m'envoyer une demande d'ami</legend>
    <div class="choices" role="radiogroup" aria-label="Qui peut m'envoyer une demande d'ami">
      {#each FRIEND_CHOICES as choice (choice.value)}
        <label class="ui-choice wide">
          <input
            type="radio"
            name="friend-privacy"
            value={choice.value}
            checked={friendPrivacy === choice.value}
            data-testid={`privacy-friend-${choice.value}`}
            onchange={() => updateSettings({ ui: { friend_request_privacy: choice.value } })}
          />
          <span class="text">
            <strong>{choice.label}</strong>
            <small>{choice.help}</small>
          </span>
        </label>
      {/each}
    </div>
  </fieldset>
</div>

<style>
  .privacy {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .wide {
    display: flex;
    align-items: flex-start;
    width: 100%;
    box-sizing: border-box;
  }
  .wide input {
    margin-top: 3px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  small {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 400;
  }
</style>
