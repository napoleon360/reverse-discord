<script lang="ts">
  import { activeStatus } from "../lib/richPresence";
  import { QUICK_EMOJIS, STATUS_DURATIONS, draftStatus, expiryLabel, statusDraftIssue } from "../lib/statusChoices";
  import type { StatusDuration } from "../lib/statusChoices";
  import { app } from "../lib/store";
  import { richOf } from "../lib/sharedActions";
  import { setCustomStatus } from "../lib/accountActions";
  import RcordSelect from "./RcordSelect.svelte";

  const current = $derived(
    $app.user === null ? null : activeStatus(richOf($app, $app.user.id).customStatus, Date.now() / 1000),
  );

  let text = $state("");
  let emoji = $state("");
  let duration = $state<StatusDuration>("never");
  let issue = $state<string | null>(null);
  let saving = $state(false);
  let seeded = false;

  $effect(() => {
    if (!seeded && current !== null) {
      seeded = true;
      text = current.text ?? "";
      emoji = current.emoji ?? "";
    }
  });

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    issue = statusDraftIssue(text, emoji);
    if (issue !== null) {
      return;
    }
    saving = true;
    const saved = await setCustomStatus(draftStatus(text, emoji, duration, new Date()));
    saving = false;
    if (!saved) {
      issue = "Le statut n'a pas pu être enregistré.";
    }
  }

  async function clear(): Promise<void> {
    saving = true;
    const cleared = await setCustomStatus(null);
    saving = false;
    if (cleared) {
      text = "";
      emoji = "";
      duration = "never";
      issue = null;
    }
  }
</script>

<form class="editor" aria-label="Statut personnalisé" data-testid="status-editor" onsubmit={save}>
  <span class="title">Statut personnalisé</span>
  {#if current !== null}
    <p class="current" data-testid="status-current">
      {#if current.emoji}<span aria-hidden="true">{current.emoji}</span>{/if}
      <span class="current-text">{current.text ?? ""}</span>
      <span class="expiry">{expiryLabel(current.expires_at, new Date())}</span>
    </p>
  {/if}
  <div class="row">
    <input
      class="ui-field emoji"
      type="text"
      maxlength="32"
      placeholder="🙂"
      aria-label="Emoji du statut"
      bind:value={emoji}
      data-testid="status-emoji"
    />
    <input
      class="ui-field grow"
      type="text"
      data-rcord-protected="compose"
      maxlength="128"
      placeholder="Que faites-vous ?"
      aria-label="Texte du statut"
      bind:value={text}
      data-testid="status-text"
    />
  </div>
  <div class="quick" role="group" aria-label="Emojis rapides">
    {#each QUICK_EMOJIS as choice (choice)}
      <button
        type="button"
        class="pick"
        class:chosen={emoji === choice}
        aria-pressed={emoji === choice}
        aria-label={`Choisir ${choice}`}
        onclick={() => (emoji = emoji === choice ? "" : choice)}
      >
        {choice}
      </button>
    {/each}
  </div>
  <label class="duration">
    <span>Effacer après</span>
    <RcordSelect
      testid="status-duration"
      value={duration}
      options={STATUS_DURATIONS}
      onchange={(value) => (duration = value)}
    />
  </label>
  {#if issue}
    <p class="issue" role="alert">{issue}</p>
  {/if}
  <div class="actions">
    <button type="submit" class="button-primary compact" disabled={saving} data-testid="status-save">Définir</button>
    <button
      type="button"
      class="button-quiet compact"
      disabled={saving || current === null}
      onclick={() => void clear()}
      data-testid="status-clear"
    >
      Effacer
    </button>
  </div>
</form>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .title {
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .current {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-strong);
  }
  .current-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .expiry {
    color: var(--rcord-text-faint);
    font-size: 0.6875rem;
  }
  .row,
  .actions {
    display: flex;
    gap: 6px;
  }
  .emoji {
    width: 3.25rem;
    text-align: center;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .pick {
    padding: 2px 5px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: none;
    font-size: 1rem;
    cursor: pointer;
  }
  .pick:hover,
  .pick.chosen {
    border-color: var(--rcord-accent);
    background: var(--rcord-bg-hover);
  }
  .duration {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
  }
  .issue {
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: 0.75rem;
  }
</style>
