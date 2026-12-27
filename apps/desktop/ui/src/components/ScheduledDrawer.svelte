<script lang="ts">
  import { formatField } from "../lib/formatAction";
  import { tick, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { escapeLayer } from "../lib/escapeStack";
  import { whenLabel } from "../lib/reminderTimes";
  import {
    dropScheduled,
    refreshScheduled,
    reviseScheduled,
    scheduledBody,
    scheduledExcerpt,
    scheduledPlace,
    scheduledText,
    sendScheduledNow,
  } from "../lib/scheduled";
  import { failureLabel } from "../lib/scheduleTimes";
  import { scheduledLoad, scheduledMessages, scheduledPanel, waiting } from "../lib/scheduledState";
  import type { ScheduledMessage, ScheduledStatus } from "../lib/scheduledState";
  import { app, revealDmMessage, revealMessage } from "../lib/store";
  import { pushToast } from "../lib/toasts";
  import Icon from "./Icon.svelte";
  import SchedulePicker from "./SchedulePicker.svelte";

  type Props = { placeId: Id | null };

  let { placeId }: Props = $props();

  const STATUS: Readonly<Record<ScheduledStatus, string>> = {
    pending: "En attente",
    sending: "Envoi en cours",
    sent: "Envoyé",
    failed: "Échec",
    canceled: "Annulé",
  };

  let scope = $state<"here" | "all">(untrack(() => placeId) === null ? "all" : "here");
  let editing = $state<Id | null>(null);
  let draft = $state("");
  let drawer = $state<HTMLDivElement | undefined>(undefined);
  let editField = $state<HTMLTextAreaElement | undefined>(undefined);
  let rescheduling = $state<ScheduledMessage | null>(null);
  let busy = $state<Id | null>(null);
  let errors = $state<Record<Id, string>>({});

  const online = $derived($app.gatewayStatus === "online");
  const shown = $derived(
    scope === "here" && placeId !== null
      ? $scheduledMessages.filter((entry) => entry.channel_id === placeId || entry.dm_id === placeId)
      : $scheduledMessages,
  );
  const pendingCount = $derived(shown.filter(waiting).length);

  function close(): void {
    scheduledPanel.set(null);
  }

  async function act(entry: ScheduledMessage, task: () => Promise<string | null>): Promise<boolean> {
    busy = entry.id;
    const refused = await task();
    busy = null;
    const { [entry.id]: _dropped, ...rest } = errors;
    errors = refused === null ? rest : { ...rest, [entry.id]: refused };
    return refused === null;
  }

  async function startEdit(entry: ScheduledMessage): Promise<void> {
    editing = entry.id;
    draft = scheduledText($app, entry);
    await tick();
    editField?.focus();
  }

  async function endEdit(id: Id): Promise<void> {
    editing = null;
    await tick();
    drawer?.querySelector<HTMLElement>(`[data-entry="${id}"] [data-testid="scheduled-edit"]`)?.focus();
  }

  function dismiss(): void {
    if (editing !== null && editField !== undefined && document.activeElement === editField) {
      void endEdit(editing);
      return;
    }
    close();
  }

  async function saveEdit(entry: ScheduledMessage): Promise<void> {
    const body = scheduledBody($app, entry, draft);
    if (body === "" && (entry.attachments ?? []).length === 0) {
      errors = { ...errors, [entry.id]: "Le message ne peut pas être vide." };
      return;
    }
    if (await act(entry, () => reviseScheduled(entry.id, { content: body }))) {
      await endEdit(entry.id);
    }
  }

  function onEditKey(event: KeyboardEvent, entry: ScheduledMessage): void {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void saveEdit(entry);
    }
  }

  async function copyText(entry: ScheduledMessage): Promise<void> {
    const { [entry.id]: _dropped, ...rest } = errors;
    try {
      await navigator.clipboard.writeText(scheduledText($app, entry));
      errors = rest;
      pushToast({ title: "Texte copié", body: "Collez-le dans le compositeur pour le reprogrammer.", tone: "info", action: null });
    } catch {
      errors = { ...rest, [entry.id]: "Copie refusée par le navigateur." };
    }
  }

  function jump(entry: ScheduledMessage): void {
    if (entry.message_id === undefined) {
      return;
    }
    close();
    if (entry.dm_id !== undefined) {
      void revealDmMessage(entry.dm_id, entry.message_id);
    } else if (entry.channel_id !== undefined) {
      void revealMessage(entry.guild_id ?? null, entry.channel_id, entry.message_id);
    }
  }
</script>

<button type="button" class="veil" aria-label="Fermer les messages programmés" onclick={close}></button>
<div
  class="drawer ui-glass"
  data-rcord-protected="compose"
  role="dialog"
  aria-modal="false"
  aria-labelledby="scheduled-title"
  data-testid="scheduled-drawer"
  bind:this={drawer}
  use:focusTrap
  use:escapeLayer={dismiss}
>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="clock" size={18} /></span>
    <h2 id="scheduled-title">Messages programmés</h2>
    <button type="button" class="icon-button" title="Fermer (Échap)" aria-label="Fermer" onclick={close}>
      <Icon name="close" size={16} />
    </button>
  </header>
  {#if placeId !== null}
    <div class="ui-tabs" role="tablist" aria-label="Portée de la liste">
      <button
        type="button"
        role="tab"
        class="ui-tab"
        aria-selected={scope === "here"}
        data-testid="scheduled-scope-here"
        onclick={() => (scope = "here")}
      >
        Cette conversation
      </button>
      <button
        type="button"
        role="tab"
        class="ui-tab"
        aria-selected={scope === "all"}
        data-testid="scheduled-scope-all"
        onclick={() => (scope = "all")}
      >
        Tous
      </button>
    </div>
  {/if}
  <div class="list" role="region" aria-label="Liste des messages programmés" aria-busy={$scheduledLoad === "loading"}>
    {#if !online}
      <p class="ui-alert warning" role="status" data-testid="scheduled-offline">
        <Icon name="signal" size={14} />Hors ligne : la liste peut être en retard et les actions reprendront à la reconnexion.
      </p>
    {/if}
    {#if $scheduledLoad === "error"}
      <div class="ui-alert danger" role="alert" data-testid="scheduled-load-error">
        <span>La liste n'a pas pu être chargée.</span>
        <button type="button" class="button-quiet small" onclick={() => void refreshScheduled()}>Réessayer</button>
      </div>
    {/if}
    {#if shown.length === 0}
      <p class="ui-empty" data-testid="scheduled-empty">
        {$scheduledLoad === "loading"
          ? "Chargement des messages programmés…"
          : "Aucun message programmé. Écrivez un message puis choisissez « Programmer l'envoi » : bouton horloge du compositeur (menu + sur téléphone), clic droit ou appui long sur le bouton d'envoi."}
      </p>
    {:else}
      <p class="ui-hint count">
        {pendingCount === 0 ? "Aucun envoi en attente" : `${pendingCount} envoi${pendingCount > 1 ? "s" : ""} en attente`}
      </p>
      <ul>
        {#each shown as entry (entry.id)}
          <li class="item" class:failed={entry.status === "failed"} data-testid="scheduled-item" data-status={entry.status} data-entry={entry.id}>
            <div class="row">
              <span class={`status ${entry.status}`} data-testid="scheduled-status">{STATUS[entry.status]}</span>
              <span class="when">
                <Icon name="clock" size={12} />
                {whenLabel(entry.send_at, Date.now())}
              </span>
              {#if entry.silent === true}
                <span class="quiet" title="Envoi silencieux"><Icon name="bell-off" size={12} /><span class="sr-only">Silencieux</span></span>
              {/if}
            </div>
            <span class="place">{scheduledPlace($app, entry)}</span>
            {#if editing === entry.id}
              <textarea
                use:formatField
                class="ui-field"
                rows="3"
                aria-label="Texte du message programmé"
                data-testid="scheduled-edit-field"
                bind:this={editField}
                bind:value={draft}
                onkeydown={(event) => onEditKey(event, entry)}
              ></textarea>
              <p class="ui-hint">Entrée pour enregistrer · Maj + Entrée pour un saut de ligne · Échap pour annuler</p>
            {:else}
              <p class="what" data-testid="scheduled-excerpt">{scheduledExcerpt($app, entry)}</p>
            {/if}
            {#if entry.status === "failed"}
              <p class="reason" data-testid="scheduled-failure">
                <Icon name="alert" size={14} />{failureLabel(entry.failure)}
              </p>
            {/if}
            {#if errors[entry.id] !== undefined}
              <p class="ui-alert danger" role="alert" data-testid="scheduled-error">{errors[entry.id]}</p>
            {/if}
            <div class="actions">
              {#if entry.status === "pending" && editing === entry.id}
                <button type="button" class="button-quiet small" data-testid="scheduled-edit-cancel" onclick={() => void endEdit(entry.id)}>Annuler la modification</button>
                <button
                  type="button"
                  class="button-primary small"
                  disabled={busy === entry.id || !online}
                  data-testid="scheduled-edit-save"
                  onclick={() => void saveEdit(entry)}
                >
                  Enregistrer
                </button>
              {:else if entry.status === "pending"}
                <button
                  type="button"
                  class="button-quiet small"
                  disabled={busy === entry.id || !online}
                  data-testid="scheduled-edit"
                  onclick={() => void startEdit(entry)}
                >
                  <Icon name="pencil" size={14} />Modifier
                </button>
                <button
                  type="button"
                  class="button-quiet small"
                  disabled={busy === entry.id || !online}
                  data-testid="scheduled-reschedule"
                  onclick={() => (rescheduling = entry)}
                >
                  <Icon name="clock" size={14} />Changer l'heure
                </button>
                <button
                  type="button"
                  class="button-quiet small"
                  disabled={busy === entry.id || !online}
                  data-testid="scheduled-send-now"
                  onclick={() => void act(entry, () => sendScheduledNow(entry.id))}
                >
                  <Icon name="send" size={14} />Envoyer maintenant
                </button>
                <button
                  type="button"
                  class="button-quiet small danger"
                  disabled={busy === entry.id || !online}
                  data-testid="scheduled-cancel"
                  onclick={() => void act(entry, () => dropScheduled(entry))}
                >
                  <Icon name="close" size={14} />Annuler l'envoi
                </button>
              {:else if entry.status !== "sending"}
                {#if entry.status === "sent" && entry.message_id !== undefined}
                  <button type="button" class="button-quiet small" data-testid="scheduled-jump" onclick={() => jump(entry)}>
                    Aller au message
                  </button>
                {/if}
                {#if entry.status !== "sent" && entry.content.trim() !== ""}
                  <button type="button" class="button-quiet small" data-testid="scheduled-copy" onclick={() => void copyText(entry)}>
                    <Icon name="copy" size={14} />Copier le texte
                  </button>
                {/if}
                <button
                  type="button"
                  class="button-quiet small"
                  disabled={busy === entry.id || !online}
                  data-testid="scheduled-remove"
                  onclick={() => void act(entry, () => dropScheduled(entry))}
                >
                  <Icon name="trash" size={14} />Retirer de la liste
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

{#if rescheduling !== null}
  {@const target = rescheduling}
  <SchedulePicker
    place={scheduledPlace($app, target)}
    excerpt={scheduledExcerpt($app, target)}
    title="Changer l'heure d'envoi"
    action="Enregistrer"
    initial={target.send_at}
    onpick={(sendAt: number) => reviseScheduled(target.id, { send_at: sendAt })}
    onclose={() => (rescheduling = null)}
  />
{/if}

<style>
  .veil {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-popover) + 20);
    border: 0;
    background: transparent;
    cursor: default;
  }
  .drawer {
    position: fixed;
    top: 56px;
    right: 16px;
    bottom: 16px;
    z-index: calc(var(--z-popover) + 21);
    display: flex;
    flex-direction: column;
    width: min(420px, calc(100vw - 24px));
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    overflow: hidden;
  }
  header {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 12px 14px 4px;
  }
  header h2 {
    flex: 1;
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
  }
  .mark {
    display: inline-flex;
    color: var(--text-accent);
  }
  .list {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    padding: 8px 10px 12px;
    overflow-y: auto;
  }
  .count {
    margin: 0;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .item.failed {
    border-color: var(--danger-line);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .status {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .status.pending,
  .status.sending {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .status.sent {
    background-color: var(--bg-success-soft);
    color: var(--text-strong);
  }
  .status.failed {
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
  }
  .when,
  .quiet {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .place {
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .what {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .reason {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  textarea {
    resize: vertical;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .actions button {
    display: inline-flex;
    gap: 4px;
    align-items: center;
  }
  @media (max-width: 767px) {
    .drawer {
      top: 8px;
      right: 8px;
      bottom: 8px;
      left: 8px;
      width: auto;
    }
    .actions button {
      min-height: 44px;
    }
  }
</style>
