<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, getBaseUrl, kickMember } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import type { ApplicationInstall, Webhook } from "../../lib/appTypes";
  import { createWebhook, deleteWebhook, guildApplications, listWebhooks } from "../../lib/botsApi";
  import { formatSlowmode } from "../../lib/channelSettings";
  import { formatDate } from "../../lib/format";
  import { guildEvents, watchGuildEvents } from "../../lib/guildEvents";
  import { PERMISSION_FLAGS } from "../../lib/permissions";
  import { app } from "../../lib/store";
  import RcordSelect from "../RcordSelect.svelte";

  type Props = { guildId: Id; part: "integrations" | "automations" };

  let { guildId, part }: Props = $props();

  let webhooks = $state<Webhook[]>([]);
  let installs = $state<ApplicationInstall[]>([]);
  let loaded = $state(false);
  let failure = $state<string | null>(null);
  let hookName = $state("");
  let hookChannel = $state<Id>("");
  let busy = $state(false);
  let revealed = $state<{ id: Id; url: string } | null>(null);
  let copied = $state(false);

  const textChannels = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"),
  );
  const channelChoices = $derived(textChannels.map((channel) => ({ value: channel.id, label: `# ${channel.name}` })));
  const origin = $derived(getBaseUrl() === "" ? window.location.origin : getBaseUrl());

  function reason(error: unknown): string {
    return error instanceof ApiError ? error.message : "La requête n'a pas abouti.";
  }

  function channelName(channelId: Id): string {
    return $app.channels.find((channel) => channel.id === channelId)?.name ?? "salon supprimé";
  }

  function grantedLabels(mask: number): string {
    const labels = PERMISSION_FLAGS.filter((flag) => (mask & flag.bit) !== 0).map((flag) => flag.label);
    return labels.length === 0 ? "Aucune permission" : labels.join(", ");
  }

  async function refresh(): Promise<void> {
    const [hooks, bots] = await Promise.allSettled([listWebhooks(guildId), guildApplications(guildId)]);
    if (hooks.status === "fulfilled") {
      webhooks = hooks.value;
    }
    if (bots.status === "fulfilled") {
      installs = bots.value;
    }
    failure = hooks.status === "rejected" ? reason(hooks.reason) : null;
    loaded = true;
  }

  async function addWebhook(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const channelId = hookChannel === "" ? (textChannels[0]?.id ?? "") : hookChannel;
    if (hookName.trim() === "" || channelId === "") {
      return;
    }
    busy = true;
    try {
      const created = await createWebhook(guildId, channelId, hookName.trim());
      revealed = created.url === undefined ? null : { id: created.id, url: `${origin}${created.url}` };
      copied = false;
      hookName = "";
      webhooks = [...webhooks, { ...created, token: undefined, url: undefined }];
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function removeWebhook(webhook: Webhook): Promise<void> {
    busy = true;
    try {
      await deleteWebhook(webhook.id);
      webhooks = webhooks.filter((entry) => entry.id !== webhook.id);
      if (revealed?.id === webhook.id) {
        revealed = null;
      }
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function removeBot(install: ApplicationInstall): Promise<void> {
    busy = true;
    try {
      await kickMember(guildId, install.bot.id, null);
      installs = installs.filter((entry) => entry.application_id !== install.application_id);
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function copyRevealed(): Promise<void> {
    if (revealed === null) {
      return;
    }
    try {
      await navigator.clipboard.writeText(revealed.url);
      copied = true;
    } catch {
      copied = false;
    }
  }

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
    } else {
      void refresh();
    }
  });
</script>

{#if part === "integrations"}
  <div class="pane" data-testid="guild-panel-integrations">
    {#if failure !== null}
      <p class="ui-alert danger" role="alert" data-testid="integrations-error">{failure}</p>
    {/if}
    <fieldset class="ui-section first">
      <legend>Webhooks</legend>
      <p class="ui-hint">
        Un webhook publie dans un salon depuis un service extérieur (intégration continue, supervision…) par une
        simple requête <code>POST</code>, limitée à 5 envois toutes les 5 secondes. Ses messages portent le badge
        WEBHOOK.
      </p>
      <form class="create" onsubmit={(event) => void addWebhook(event)}>
        <input
          type="text"
          maxlength="80"
          placeholder="Nom du webhook"
          aria-label="Nom du webhook"
          data-testid="webhook-name"
          bind:value={hookName}
        />
        <RcordSelect
          value={hookChannel === "" ? (textChannels[0]?.id ?? "") : hookChannel}
          options={channelChoices}
          label="Salon du webhook"
          testid="webhook-channel"
          compact
          onchange={(value: Id) => (hookChannel = value)}
        />
        <button type="submit" class="button-primary" disabled={busy || hookName.trim() === ""} data-testid="webhook-create">
          Créer le webhook
        </button>
      </form>
      {#if revealed !== null}
        <div class="reveal" data-testid="webhook-reveal">
          <p class="ui-hint">Copiez cette adresse maintenant : son jeton secret ne sera plus jamais affiché.</p>
          <code data-testid="webhook-url" data-rcord-sensitive="personal">{revealed.url}</code>
          <button type="button" class="button-ghost ui-compact" onclick={() => void copyRevealed()} data-testid="webhook-copy">
            {copied ? "Copié" : "Copier l'adresse"}
          </button>
        </div>
      {/if}
      {#if !loaded}
        <p class="ui-hint">Chargement…</p>
      {:else if webhooks.length === 0}
        <p class="ui-empty" data-testid="integrations-webhooks-empty">Aucun webhook dans ce serveur.</p>
      {:else}
        <ul class="list" data-testid="webhook-list">
          {#each webhooks as webhook (webhook.id)}
            <li class="ui-row">
              <span class="grow">
                <strong>{webhook.name}</strong>
                <span class="ui-hint"># {channelName(webhook.channel_id)} · créé le {formatDate(webhook.created_at)}</span>
              </span>
              <span class="ui-badge">WEBHOOK</span>
              <button
                type="button"
                class="button-ghost ui-compact"
                disabled={busy}
                data-testid={`webhook-delete-${webhook.id}`}
                onclick={() => void removeWebhook(webhook)}
              >
                Supprimer
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </fieldset>
    <fieldset class="ui-section">
      <legend>Robots</legend>
      <p class="ui-hint">
        Un robot s'ajoute par son lien d'installation (<code>/bot-invite/…</code>), créé dans Paramètres → Développeurs
        → Portail Développeur. Il reçoit un rôle à son nom et passe par les mêmes permissions que tout membre.
      </p>
      {#if !loaded}
        <p class="ui-hint">Chargement…</p>
      {:else if installs.length === 0}
        <p class="ui-empty" data-testid="integrations-bots-empty">Aucun robot dans ce serveur.</p>
      {:else}
        <ul class="list" data-testid="bot-list">
          {#each installs as install (install.application_id)}
            <li class="ui-row">
              <span class="avatar" aria-hidden="true">
                {#if install.icon_url}
                  <img src={install.icon_url} alt="" loading="lazy" />
                {:else}
                  {install.name.slice(0, 1).toUpperCase()}
                {/if}
              </span>
              <span class="grow">
                <strong>{install.name} <span class="ui-badge accent">BOT</span></strong>
                <span class="ui-hint">{grantedLabels(install.permissions)}</span>
              </span>
              <button
                type="button"
                class="button-ghost ui-compact"
                disabled={busy}
                data-testid={`bot-remove-${install.application_id}`}
                onclick={() => void removeBot(install)}
              >
                Retirer du serveur
              </button>
            </li>
          {/each}
        </ul>
      {/if}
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
  .create {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .create input {
    flex: 1;
    min-width: 180px;
  }
  .reveal {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-accent, var(--accent));
    border-radius: 10px;
  }
  .reveal code,
  .ui-hint code {
    font-family: var(--rcord-font-mono, monospace);
    overflow-wrap: anywhere;
  }
  .avatar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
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
