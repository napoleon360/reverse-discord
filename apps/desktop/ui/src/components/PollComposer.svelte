<script lang="ts">
  import type { PollDraft } from "../lib/api";
  import { focusTrap } from "../lib/a11y";
  import { pollDraftError } from "../lib/pollMath";
  import Icon from "./Icon.svelte";

  type Props = {
    onsubmit: (draft: PollDraft) => Promise<boolean>;
    onclose: () => void;
  };

  const ANSWERS_MAX = 10;

  let { onsubmit, onclose }: Props = $props();

  let question = $state("");
  let answers = $state<string[]>(["", ""]);
  let multiple = $state(false);
  let busy = $state(false);
  let shown = $state<string | null>(null);
  let questionField = $state<HTMLInputElement | null>(null);

  const problem = $derived(pollDraftError(question, answers));

  function addAnswer(): void {
    if (answers.length < ANSWERS_MAX) {
      answers = [...answers, ""];
    }
  }

  function removeAnswer(index: number): void {
    if (answers.length > 2) {
      answers = answers.filter((_, position) => position !== index);
    }
  }

  function onkey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      onclose();
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (problem !== null) {
      shown = problem;
      return;
    }
    if (busy) {
      return;
    }
    busy = true;
    const sent = await onsubmit({
      question: question.trim(),
      answers: answers.map((answer) => answer.trim()).filter((answer) => answer !== ""),
      allow_multiselect: multiple,
    });
    busy = false;
    if (sent) {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<button
  type="button"
  class="scrim"
  tabindex="-1"
  aria-label="Fermer la création de sondage"
  onclick={onclose}
></button>
<div
  class="dialog ui-glass"
  data-rcord-protected="compose"
  role="dialog"
  aria-modal="true"
  aria-labelledby="poll-composer-title"
  use:focusTrap={{ initial: () => questionField }}
  data-testid="poll-composer"
>
  <form onsubmit={(event) => void submit(event)}>
    <header>
      <h2 id="poll-composer-title"><Icon name="poll" size={18} /> Créer un sondage</h2>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={16} />
      </button>
    </header>
    <label class="field">
      Question
      <input
        class="ui-field"
        type="text"
        maxlength="300"
        required
        bind:value={question}
        bind:this={questionField}
        data-testid="poll-question"
      />
    </label>
    <fieldset>
      <legend>Réponses ({answers.length} / {ANSWERS_MAX})</legend>
      {#each answers as _, index (index)}
        <div class="answer">
          <input
            class="ui-field"
            type="text"
            maxlength="55"
            aria-label={`Réponse ${index + 1}`}
            bind:value={answers[index]}
            data-testid="poll-answer"
          />
          <button
            type="button"
            class="icon-button"
            title="Retirer"
            aria-label={`Retirer la réponse ${index + 1}`}
            disabled={answers.length <= 2}
            onclick={() => removeAnswer(index)}
          >
            <Icon name="close" size={14} />
          </button>
        </div>
      {/each}
      <button
        type="button"
        class="button-quiet add"
        disabled={answers.length >= ANSWERS_MAX}
        onclick={addAnswer}
      >
        <Icon name="plus" size={14} /> Ajouter une réponse
      </button>
    </fieldset>
    <label class="check">
      <input type="checkbox" bind:checked={multiple} />
      Autoriser plusieurs réponses
    </label>
    {#if shown !== null && problem !== null}
      <p class="problem" role="alert">{problem}</p>
    {/if}
    <div class="actions">
      <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
      <button type="submit" class="button-primary" disabled={busy} data-testid="poll-publish">
        Publier le sondage
      </button>
    </div>
  </form>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 10);
    border: 0;
    background: var(--overlay);
  }

  .dialog {
    position: fixed;
    top: 50%;
    left: 50%;
    z-index: calc(var(--z-modal) + 11);
    box-sizing: border-box;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: 18px;
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-high);
    transform: translate(-50%, -50%);
  }

  form {
    display: grid;
    gap: 12px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h2 {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 1.05rem;
    color: var(--text-strong);
  }

  .field,
  fieldset {
    display: grid;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.85rem;
  }

  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
  }

  .answer {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .answer input {
    flex: 1;
    min-width: 0;
  }

  .add {
    justify-self: start;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: center;
    color: var(--text-normal);
  }

  .problem {
    margin: 0;
    color: var(--text-danger);
  }

  .actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }
</style>
