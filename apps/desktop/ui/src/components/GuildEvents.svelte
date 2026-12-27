<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import {
    changeGuildEvent,
    createGuildEvent,
    deleteGuildEvent,
    eventClock,
    guildEvents,
    setInterested,
    watchGuildEvents,
  } from "../lib/guildEvents";
  import type { EventsView } from "../lib/panels";
  import { MANAGE_GUILD, grants } from "../lib/permissions";
  import {
    EVENT_DESCRIPTION_MAX,
    EVENT_NAME_MAX,
    eventDraftIssue,
    eventStatus,
    eventWhen,
    eventsLabel,
    fromLocalInput,
    interestLabel,
    toLocalInput,
    upcomingEvents,
  } from "../lib/socialView";
  import type { GuildEvent } from "../lib/socialView";
  import { app, guildPermissions } from "../lib/store";
  import { joinVoiceChannel } from "../lib/voiceDock";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { view: EventsView; onclose: () => void };

  let { view, onclose }: Props = $props();

  const HOUR = 3600;

  let composing = $state(untrack(() => view.create));
  let name = $state("");
  let description = $state("");
  let channelId = $state("");
  let startsAt = $state(toLocalInput(Math.ceil(Date.now() / 1000 / HOUR) * HOUR + HOUR));
  let endsAt = $state("");
  let busy = $state(false);
  let confirming = $state<Id | null>(null);

  const guild = $derived($app.guilds.find((entry) => entry.id === view.guildId) ?? null);
  const canManage = $derived(grants(guildPermissions($app), MANAGE_GUILD));
  const voiceChannels = $derived($app.channels.filter((entry) => entry.kind === "voice"));
  const events = $derived(upcomingEvents($guildEvents[view.guildId] ?? [], $eventClock));
  const issue = $derived(
    eventDraftIssue(name, fromLocalInput(startsAt), fromLocalInput(endsAt), $eventClock),
  );

  $effect(() => {
    void watchGuildEvents(view.guildId);
  });

  $effect(() => {
    if (guild === null) {
      onclose();
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  function channelName(id: Id | null): string | null {
    return id === null ? null : (voiceChannels.find((entry) => entry.id === id)?.name ?? null);
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const start = fromLocalInput(startsAt);
    if (issue !== null || start === null || busy) {
      return;
    }
    busy = true;
    const created = await createGuildEvent(view.guildId, {
      name: name.trim(),
      description: description.trim(),
      channel_id: channelId === "" ? null : channelId,
      starts_at: start,
      ends_at: fromLocalInput(endsAt),
    });
    busy = false;
    if (created) {
      composing = false;
      name = "";
      description = "";
      endsAt = "";
    }
  }

  async function join(event: GuildEvent): Promise<void> {
    if (event.channel_id !== null) {
      await joinVoiceChannel(event.channel_id);
      onclose();
    }
  }

  function remove(event: GuildEvent): void {
    if (confirming !== event.id) {
      confirming = event.id;
      return;
    }
    confirming = null;
    void deleteGuildEvent(event);
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer les événements" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    data-rcord-protected="compose"
    role="dialog"
    aria-modal="true"
    aria-labelledby="guild-events-title"
    data-testid="guild-events"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="clock" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="guild-events-title">Événements</h2>
        <p class="ui-dialog-subtitle" data-testid="guild-events-count">
          {guild?.name ?? ""} · {events.length === 0 ? "aucun événement à venir" : eventsLabel(events.length)}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      {#if composing && canManage}
        <form class="draft" data-testid="guild-event-form" onsubmit={create}>
          <label class="ui-label" for="event-name">Nom de l'événement</label>
          <input
            id="event-name"
            class="ui-field"
            type="text"
            maxlength={EVENT_NAME_MAX}
            required
            data-testid="guild-event-name"
            bind:value={name}
          />
          <label class="ui-label" for="event-description">Description</label>
          <textarea
            id="event-description"
            class="ui-field"
            rows="3"
            maxlength={EVENT_DESCRIPTION_MAX}
            data-testid="guild-event-description"
            bind:value={description}
          ></textarea>
          <label class="ui-label" for="event-channel">Salon vocal</label>
          <RcordSelect
            id="event-channel"
            testid="guild-event-channel"
            bind:value={channelId}
            options={[
              { value: "", label: "Aucun salon" },
              ...voiceChannels.map((channel) => ({ value: channel.id as string, label: channel.name })),
            ]}
          />
          <div class="dates">
            <div>
              <label class="ui-label" for="event-start">Début</label>
              <input
                id="event-start"
                class="ui-field"
                type="datetime-local"
                required
                data-testid="guild-event-start"
                bind:value={startsAt}
              />
            </div>
            <div>
              <label class="ui-label" for="event-end">Fin (facultative)</label>
              <input
                id="event-end"
                class="ui-field"
                type="datetime-local"
                data-testid="guild-event-end"
                bind:value={endsAt}
              />
            </div>
          </div>
          {#if issue !== null && name.trim() !== ""}
            <p class="ui-hint warn" role="alert">{issue}</p>
          {/if}
          <div class="actions">
            <button type="button" class="button-quiet" onclick={() => (composing = false)}>
              Annuler
            </button>
            <button
              type="submit"
              class="button-primary"
              data-testid="guild-event-submit"
              disabled={busy || issue !== null}
            >
              Créer l'événement
            </button>
          </div>
        </form>
      {:else}
        <ul class="events">
          {#each events as event (event.id)}
            {@const status = eventStatus(event, $eventClock)}
            {@const voice = channelName(event.channel_id)}
            <li class="event" class:live={status === "active"} data-testid="guild-event">
              <div class="when">
                <span class="ui-badge" class:live={status === "active"} data-testid="guild-event-when">
                  {eventWhen(event, $eventClock)}
                </span>
                {#if voice !== null}
                  <span class="place"><Icon name="volume" size={13} />{voice}</span>
                {/if}
              </div>
              <h3 data-testid="guild-event-title">{event.name}</h3>
              {#if event.description !== ""}
                <p class="description">{event.description}</p>
              {/if}
              <p class="interest" data-testid="guild-event-interest">
                {interestLabel(event.interested_count)}
              </p>
              {#if event.reminder_at !== null && event.reminder_at !== undefined && event.reminder_at > $eventClock}
                <p class="reminder" data-testid="guild-event-reminder">
                  <Icon name="bell" size={12} />Rappel 15 min avant le début, à {new Date(
                    event.reminder_at * 1000,
                  ).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" })}
                </p>
              {/if}
              <div class="actions">
                {#if status === "active" && voice !== null}
                  <button
                    type="button"
                    class="button-primary ui-compact"
                    data-testid="guild-event-join"
                    onclick={() => void join(event)}
                  >
                    <Icon name="volume" size={15} />
                    Rejoindre le vocal
                  </button>
                {/if}
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  class:chosen={event.interested}
                  aria-pressed={event.interested}
                  data-testid="guild-event-interested"
                  onclick={() => void setInterested(event, !event.interested)}
                >
                  <Icon name={event.interested ? "check" : "star"} size={15} />
                  Intéressé
                </button>
                {#if canManage}
                  {#if status === "scheduled"}
                    <button
                      type="button"
                      class="button-quiet ui-compact"
                      data-testid="guild-event-start-now"
                      onclick={() => void changeGuildEvent(event, { status: "active" })}
                    >
                      Démarrer
                    </button>
                    <button
                      type="button"
                      class="button-quiet ui-compact"
                      data-testid="guild-event-cancel"
                      onclick={() => void changeGuildEvent(event, { status: "canceled" })}
                    >
                      Annuler l'événement
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="button-quiet ui-compact"
                      data-testid="guild-event-finish"
                      onclick={() => void changeGuildEvent(event, { status: "completed" })}
                    >
                      Terminer
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="button-danger ui-compact"
                    data-testid="guild-event-delete"
                    onclick={() => remove(event)}
                  >
                    {confirming === event.id ? "Confirmer la suppression" : "Supprimer"}
                  </button>
                {/if}
              </div>
            </li>
          {:else}
            <li class="empty" data-testid="guild-events-empty">
              Aucun événement à venir sur ce serveur.
            </li>
          {/each}
        </ul>
      {/if}
    </div>
    {#if canManage && !composing}
      <footer class="ui-dialog-foot">
        <button
          type="button"
          class="button-primary"
          data-testid="guild-event-new"
          onclick={() => (composing = true)}
        >
          <Icon name="plus" size={16} />
          Créer un événement
        </button>
      </footer>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(560px, 100%);
  }
  .draft {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .draft textarea {
    resize: vertical;
    font: inherit;
  }
  .dates {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .dates div {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }
  .events {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .event {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .event.live {
    border-color: var(--brand);
  }
  .when {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .place {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .description {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.45;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .interest {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .reminder {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    color: var(--text-accent);
    font-size: 0.75rem;
  }
  .chosen {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .warn {
    color: var(--text-warning);
  }
  .empty {
    padding: 20px 8px;
    color: var(--text-faint);
    font-size: 0.875rem;
    text-align: center;
  }
  @media (max-width: 520px) {
    .dates {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
