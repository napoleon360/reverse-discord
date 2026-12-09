<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import type { Id } from "../lib/apiAll";
  import { saveNote } from "../lib/profileExtras";
  import { NOTE_MAX } from "../lib/socialView";

  type Props = { userId: Id; initial: string };

  let { userId, initial }: Props = $props();

  const uid = $props.id();

  let note = $state(untrack(() => initial));
  let saved = untrack(() => initial);
  let status = $state<"idle" | "saving" | "saved" | "failed">("idle");
  let composing = false;

  onDestroy(() => {
    void keep();
  });

  async function keep(): Promise<void> {
    const wanted = note.trim();
    if (wanted === saved) {
      return;
    }
    status = "saving";
    const stored = await saveNote(userId, wanted);
    if (stored === null) {
      status = "failed";
      return;
    }
    saved = stored;
    status = "saved";
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Enter" && !event.shiftKey && !composing && !event.isComposing) {
      event.preventDefault();
      void keep();
    }
  }
</script>

<section class="note" aria-labelledby={`${uid}-note`} data-testid="popout-note-section">
  <h3 class="label" id={`${uid}-note`}>Note</h3>
  <textarea
    class="field"
    rows="2"
    maxlength={NOTE_MAX}
    placeholder="Cliquez pour ajouter une note"
    aria-labelledby={`${uid}-note`}
    aria-describedby={`${uid}-note-status`}
    data-testid="popout-note"
    bind:value={note}
    oninput={() => (status = "idle")}
    onblur={() => void keep()}
    onkeydown={onKey}
    oncompositionstart={() => (composing = true)}
    oncompositionend={() => (composing = false)}
  ></textarea>
  <p class="status" id={`${uid}-note-status`} role="status" data-testid="popout-note-status">
    {#if status === "saving"}
      Enregistrement…
    {:else if status === "saved"}
      Note enregistrée, visible de vous seul.
    {:else if status === "failed"}
      La note n'a pas pu être enregistrée.
    {:else}
      Visible de vous seul. Entrée pour enregistrer, Maj+Entrée pour aller à la ligne.
    {/if}
  </p>
</section>

<style>
  .note {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .label {
    margin: 0;
    color: var(--pop-strong);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .field {
    box-sizing: border-box;
    width: 100%;
    min-height: 2.5rem;
    max-height: 8rem;
    padding: 6px 8px;
    border: 1px solid var(--pop-border);
    border-radius: var(--radius-md);
    background-color: var(--pop-pill);
    color: var(--pop-text);
    font: inherit;
    font-size: 0.8125rem;
    resize: vertical;
  }
  .field::placeholder {
    color: var(--pop-muted);
  }
  .field:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }
  .status {
    margin: 0;
    color: var(--pop-muted);
    font-size: 0.6875rem;
  }
</style>
