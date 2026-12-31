<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { ReminderTarget } from "../lib/panels";
  import { createReminder } from "../lib/reminders";
  import {
    REMINDER_NOTE_MAX,
    localInputValue,
    parseLocalInput,
    reminderPresets,
    reminderTimeIssue,
    whenLabel,
  } from "../lib/reminderTimes";
  import { displayName } from "../lib/format";
  import { app, authorBadge, findUser, messageExcerpt } from "../lib/store";
  import { attempt } from "../lib/lateActions";
  import Icon from "./Icon.svelte";

  type Props = { target: ReminderTarget; onclose: () => void };

  let { target, onclose }: Props = $props();

  const opened = Date.now();
  const presets = reminderPresets(opened);
  let when = $state(localInputValue(Math.ceil(opened / 1000 / 60) * 60 + 3600));
  let note = $state("");
  let busy = $state(false);
  let failure = $state<string | null>(null);

  const message = $derived(
    target.kind === "channel"
      ? ($app.messages.find((entry) => entry.id === target.messageId) ?? null)
      : ($app.dmMessages.find((entry) => entry.id === target.messageId) ?? null),
  );
  const badge = $derived(message === null ? null : authorBadge($app, message));
  const chosen = $derived(parseLocalInput(when));
  const secret = $derived(target.kind === "dm" && $app.dms.some((dm) => dm.id === target.dmId && dm.is_encrypted === true));

  async function save(remindAt: number | null): Promise<void> {
    if (busy) {
      return;
    }
    const issue = remindAt === null ? "Date invalide." : reminderTimeIssue(remindAt, Math.floor(Date.now() / 1000));
    if (issue !== null || remindAt === null) {
      failure = issue;
      return;
    }
    busy = true;
    failure = null;
    const outcome = await attempt(() => createReminder(target, remindAt, secret ? null : note));
    busy = false;
    if (outcome.ok) {
      onclose();
    } else {
      failure = outcome.error;
    }
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void save(chosen);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="reminder-title"
    data-testid="reminder-dialog"
    use:focusTrap
  >
    <form class="sheet" onsubmit={onSubmit}>
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="clock" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="reminder-title">Me rappeler ce message</h2>
        <p class="ui-dialog-subtitle">Vous recevrez une notification et le rappel dans la boîte de réception.</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      {#if message !== null}
        <blockquote class="quote">
          <strong>{displayName(findUser($app, message.author_id), message.author_id)}{#if badge !== null}&nbsp;<span class="ui-badge" data-testid="quote-badge">{badge}</span>{/if}</strong>
          <span>{messageExcerpt($app, message, 160)}</span>
        </blockquote>
      {/if}
      <div class="presets" role="group" aria-label="Raccourcis">
        {#each presets as preset (preset.key)}
          <button
            type="button"
            class="button-quiet"
            data-testid={`reminder-preset-${preset.key}`}
            disabled={busy}
            onclick={() => void save(preset.at)}
          >
            {preset.label}
          </button>
        {/each}
      </div>
      <label class="ui-form-label" for="reminder-when">Date et heure personnalisées</label>
      <input
        id="reminder-when"
        class="ui-field"
        type="datetime-local"
        bind:value={when}
        min={localInputValue(Math.floor(Date.now() / 1000))}
        data-testid="reminder-when"
      />
      {#if chosen !== null}
        <p class="ui-hint">Rappel {whenLabel(chosen, Date.now())}.</p>
      {/if}
      {#if secret}
        <p class="ui-hint" data-testid="reminder-secret">
          Pas de note dans une conversation secrète : elle serait lisible par votre serveur. Le rappel garde seulement la date et le message visé.
        </p>
      {:else}
        <label class="ui-form-label" for="reminder-note">Note (facultative)</label>
        <textarea
          id="reminder-note"
          class="ui-field"
          rows="2"
          maxlength={REMINDER_NOTE_MAX}
          bind:value={note}
          placeholder="Pourquoi y revenir ?"
          data-testid="reminder-note"
        ></textarea>
      {/if}
      {#if failure !== null}
        <p class="ui-alert" role="alert" data-testid="reminder-error">{failure}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
      <button type="submit" class="button-primary" disabled={busy || chosen === null} data-testid="reminder-save">
        Enregistrer le rappel
      </button>
    </footer>
    </form>
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .sheet {
    display: contents;
  }
  .quote {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 0 12px;
    padding: 8px 10px;
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  .quote strong {
    color: var(--text-strong);
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 12px;
  }
  textarea {
    resize: vertical;
  }
</style>
