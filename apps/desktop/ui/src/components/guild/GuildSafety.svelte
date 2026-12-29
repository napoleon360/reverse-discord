<script lang="ts">
  import { onMount } from "svelte";
  import { listTimeouts } from "../../lib/api";
  import type { Id, MemberTimeout } from "../../lib/api";
  import { formatCountdown, formatSlowmode } from "../../lib/channelSettings";
  import { displayName } from "../../lib/format";
  import { MANAGE_GUILD, grants } from "../../lib/permissions";
  import type { GuildSection } from "../../lib/settingsTree";
  import { app, findUser, guildPermissions } from "../../lib/store";
  import { canModerateGuild } from "../../lib/guildActions";

  type Props = { guildId: Id; onsection: (section: GuildSection) => void };

  let { guildId, onsection }: Props = $props();

  let timeouts = $state<MemberTimeout[] | null>(null);
  let timeoutError = $state<string | null>(null);
  let now = $state(Math.floor(Date.now() / 1000));

  const slowed = $derived(
    $app.channels
      .filter((channel) => channel.guild_id === guildId && (channel.slowmode_secs ?? 0) > 0)
      .sort((left, right) => left.position - right.position),
  );
  const textChannels = $derived($app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"));
  const active = $derived((timeouts ?? []).filter((entry) => entry.communication_disabled_until > now));

  onMount(() => {
    void refresh();
    const timer = setInterval(() => (now = Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(timer);
  });

  async function refresh(): Promise<void> {
    try {
      timeouts = await listTimeouts(guildId);
      timeoutError = null;
    } catch {
      timeouts = [];
      timeoutError = "Les exclusions temporaires n'ont pas pu être lues (permission de modération requise).";
    }
  }
</script>

<div class="pane" data-testid="guild-panel-safety">
  <fieldset class="ui-section first">
    <legend>Mode lent</legend>
    <p class="ui-hint">
      {slowed.length} salon{slowed.length > 1 ? "s" : ""} sur {textChannels.length} limite{slowed.length > 1 ? "nt" : ""} la
      cadence d'envoi. Le serveur l'applique lui-même (429 et délai restant), sauf aux modérateurs.
    </p>
    {#if slowed.length > 0}
      <ul class="list" data-testid="safety-slowmode">
        {#each slowed as channel (channel.id)}
          <li class="ui-row"><span class="grow"># {channel.name}</span><span class="ui-badge">{formatSlowmode(channel.slowmode_secs ?? 0)}</span></li>
        {/each}
      </ul>
    {/if}
    <p class="ui-hint">Réglez-le salon par salon : clic droit sur le salon, Modifier le salon.</p>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Exclusions temporaires en cours</legend>
    {#if timeouts === null}
      <p class="ui-hint">Chargement…</p>
    {:else if active.length === 0}
      <p class="ui-empty" data-testid="safety-timeouts-empty">Aucun membre exclu temporairement.</p>
    {:else}
      <ul class="list" data-testid="safety-timeouts">
        {#each active as entry (entry.user_id)}
          <li class="ui-row">
            <span class="grow">{displayName(findUser($app, entry.user_id), entry.user_id)}</span>
            <span class="ui-badge warning">{formatCountdown(entry.communication_disabled_until - now)}</span>
          </li>
        {/each}
      </ul>
    {/if}
    {#if timeoutError}
      <p class="ui-alert warning" role="status">{timeoutError}</p>
    {/if}
  </fieldset>
  <fieldset class="ui-section">
    <legend>AutoMod</legend>
    {#if grants(guildPermissions($app), MANAGE_GUILD)}
      {#await import("./GuildAutoMod.svelte")}
        <p class="ui-hint">Chargement…</p>
      {:then loaded}
        <loaded.default {guildId} />
      {:catch}
        <p class="ui-alert danger" role="alert">Les règles AutoMod n'ont pas pu être chargées.</p>
      {/await}
      <h4 class="ui-section-title">AutoMod par l'IA de l'instance</h4>
      {#await import("./AutoModAi.svelte")}
        <p class="ui-hint" role="status">Chargement… Une règle active fait lire à une IA les nouveaux messages de ce serveur, jamais les messages privés.</p>
      {:then loaded}
        <loaded.default {guildId} />
      {:catch}
        <p class="ui-alert danger" role="alert" data-testid="lazy-offline">
          Les règles lues par l'IA n'ont pas pu être chargées : reconnectez-vous puis réessayez. Celles qui sont actives continuent de lire
          les nouveaux messages.
        </p>
      {/await}
    {:else}
      <p class="ui-hint" data-testid="safety-automod">
        Le serveur filtre les messages selon les règles AutoMod définies par les gestionnaires : mots interdits,
        liens externes, invitations vers d'autres serveurs et mentions en masse.
      </p>
    {/if}
    {#if canModerateGuild($app)}
      <div class="ui-actions">
        <button type="button" class="button-secondary" onclick={() => onsection("reports")}>Voir les signalements</button>
        <button type="button" class="button-ghost" onclick={() => onsection("audit")}>Journal d'audit</button>
      </div>
    {/if}
  </fieldset>
</div>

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
  .grow {
    flex: 1;
    min-width: 0;
    color: var(--rcord-text-strong);
  }
</style>
