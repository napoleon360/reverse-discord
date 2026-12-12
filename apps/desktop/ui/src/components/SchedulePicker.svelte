<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { localInputValue, parseLocalInput, whenLabel } from "../lib/reminderTimes";
  import {
    SCHEDULE_MAX_LEAD_SECS,
    SCHEDULE_MIN_LEAD_SECS,
    localZone,
    presetDetail,
    scheduleIssue,
    schedulePresets,
    zoneLabel,
  } from "../lib/scheduleTimes";
  import Icon from "./Icon.svelte";

  type Props = {
    place: string;
    excerpt: string;
    title?: string;
    action?: string;
    initial?: number | null;
    onpick: (sendAt: number) => Promise<string | null>;
    onclose: () => void;
  };

  let {
    place,
    excerpt,
    title = "Programmer l'envoi",
    action = "Programmer",
    initial = null,
    onpick,
    onclose,
  }: Props = $props();

  const opened = Date.now();
  const openedSecs = Math.floor(opened / 1000);
  const presets = schedulePresets(opened);
  const zone = zoneLabel(opened, localZone());
  let when = $state(localInputValue(untrack(() => initial) ?? Math.ceil((openedSecs + 3_600) / 60) * 60));
  let busy = $state(false);
  let failure = $state<string | null>(null);

  const chosen = $derived(parseLocalInput(when));

  async function save(sendAt: number | null): Promise<void> {
    if (busy) {
      return;
    }
    const issue = scheduleIssue(sendAt, Math.floor(Date.now() / 1000));
    if (issue !== null || sendAt === null) {
      failure = issue;
      return;
    }
    busy = true;
    failure = null;
    const refused = await onpick(sendAt);
    busy = false;
    if (refused === null) {
      onclose();
    } else {
      failure = refused;
    }
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void save(chosen);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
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
    aria-labelledby="schedule-title"
    aria-describedby="schedule-zone schedule-offline-note"
    data-testid="schedule-dialog"
    use:focusTrap
  >
    <form class="sheet" onsubmit={onSubmit}>
      <header class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name="clock" size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id="schedule-title">{title}</h2>
          <p class="ui-dialog-subtitle">Destination : {place}</p>
        </div>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <div class="ui-dialog-body">
        {#if excerpt !== ""}
          <blockquote class="quote" data-testid="schedule-excerpt">{excerpt}</blockquote>
        {/if}
        <div class="presets" role="group" aria-label="Raccourcis">
          {#each presets as preset (preset.key)}
            <button
              type="button"
              class="preset"
              data-testid={`schedule-preset-${preset.key}`}
              disabled={busy}
              onclick={() => void save(preset.at)}
            >
              <span class="preset-label">{preset.label}</span>
              <span class="preset-when">{presetDetail(preset.at)}</span>
            </button>
          {/each}
        </div>
        <label class="ui-form-label" for="schedule-when">Date et heure personnalisées</label>
        <input
          id="schedule-when"
          class="ui-field"
          type="datetime-local"
          bind:value={when}
          min={localInputValue(openedSecs + SCHEDULE_MIN_LEAD_SECS)}
          max={localInputValue(openedSecs + SCHEDULE_MAX_LEAD_SECS)}
          data-testid="schedule-when"
        />
        <p class="ui-hint" id="schedule-zone" data-testid="schedule-zone">
          {chosen === null ? `Fuseau horaire : ${zone}` : `Envoi ${whenLabel(chosen, Date.now())} · Fuseau horaire : ${zone}`}
        </p>
        <p class="ui-hint" id="schedule-offline-note">Le message partira au moment choisi, même si vous êtes hors ligne.</p>
        {#if failure !== null}
          <p class="ui-alert danger" role="alert" data-testid="schedule-error">{failure}</p>
        {/if}
      </div>
      <footer class="ui-dialog-foot">
        <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
        <button type="submit" class="button-primary" disabled={busy || chosen === null} data-testid="schedule-save">
          {busy ? "Enregistrement…" : action}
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
    margin: 0 0 12px;
    padding: 8px 10px;
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    margin-bottom: 12px;
  }
  .preset {
    display: flex;
    flex-direction: column;
    gap: 2px;
    align-items: flex-start;
    min-height: 44px;
    padding: 8px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .preset:hover:not(:disabled) {
    border-color: var(--accent);
    background-color: var(--bg-hover);
  }
  .preset:disabled {
    cursor: progress;
    opacity: 0.7;
  }
  .preset-label {
    color: var(--text-strong);
    font-weight: 700;
  }
  .preset-when {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
</style>
