<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { formatSlowmode } from "../../lib/channelSettings";
  import { formatDate } from "../../lib/format";
  import { guildEvents, watchGuildEvents } from "../../lib/guildEvents";
  import { app } from "../../lib/store";

  type Props = { guildId: Id; part: "integrations" | "automations" };

  let { guildId, part }: Props = $props();

  const slowed = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && (channel.slowmode_secs ?? 0) > 0),
  );
  const limited = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && (channel.user_limit ?? 0) > 0),
  );
  const upcoming = $derived(
    ($guildEvents[guildId] ?? []).filter((event) => event.status === "scheduled" || event.status === "active"),
  );

  onMount(() => {
    if (part === "automations") {
      void watchGuildEvents(guildId);
    }
  });
</script>

{#if part === "integrations"}
  <div class="pane" data-testid="guild-panel-integrations">
    <fieldset class="ui-section first">
      <legend>Webhooks</legend>
      <p class="ui-empty" data-testid="integrations-webhooks-empty">
        Aucun webhook : rcord n'expose pas encore d'adresse d'envoi pour les services extérieurs. Rien ne peut donc
        publier dans ce serveur sans un compte membre.
      </p>
    </fieldset>
    <fieldset class="ui-section">
      <legend>Robots</legend>
      <p class="ui-empty" data-testid="integrations-bots-empty">
        Aucun robot : les comptes d'application arriveront avec le Portail Développeur. Chaque membre de ce serveur
        est aujourd'hui une personne inscrite sur l'instance.
      </p>
    </fieldset>
  </div>
{:else}
  <div class="pane" data-testid="guild-panel-automations">
    <fieldset class="ui-section first">
      <legend>Automatisations actives</legend>
      <ul class="list">
        <li class="ui-row">
          <span class="grow"><strong>Mode lent</strong><span class="ui-hint">appliqué par le serveur à chaque envoi</span></span>
          <span class="ui-badge">{slowed.length} salon{slowed.length > 1 ? "s" : ""}</span>
        </li>
        {#each slowed as channel (channel.id)}
          <li class="ui-row nested"><span class="grow"># {channel.name}</span><span class="ui-hint">{formatSlowmode(channel.slowmode_secs ?? 0)}</span></li>
        {/each}
        <li class="ui-row">
          <span class="grow"><strong>Limite de participants vocaux</strong><span class="ui-hint">refus automatique au-delà</span></span>
          <span class="ui-badge">{limited.length} salon{limited.length > 1 ? "s" : ""}</span>
        </li>
        <li class="ui-row">
          <span class="grow"><strong>Événements programmés</strong><span class="ui-hint">annoncés aux membres, puis purgés par le serveur une fois finis</span></span>
          <span class="ui-badge" data-testid="automations-events">{upcoming.length}</span>
        </li>
        {#each upcoming as event (event.id)}
          <li class="ui-row nested"><span class="grow">{event.name}</span><span class="ui-hint">{formatDate(event.starts_at)}</span></li>
        {/each}
        <li class="ui-row">
          <span class="grow"><strong>Messages éphémères et rappels</strong><span class="ui-hint">supprimés et déclenchés par le serveur, message par message</span></span>
        </li>
      </ul>
      <p class="ui-hint">
        Les règles d'automatisation personnalisées (déclencheur et action) ne sont pas encore disponibles ; cette page
        liste les automatismes que le serveur applique déjà ici.
      </p>
    </fieldset>
  </div>
{/if}

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .nested {
    margin-left: 18px;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--rcord-text-strong);
  }
</style>
