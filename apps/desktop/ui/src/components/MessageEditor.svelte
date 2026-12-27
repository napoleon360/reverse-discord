<script lang="ts">
  import { formatField } from "../lib/formatAction";
  import { onMount, untrack } from "svelte";

  type Props = {
    initial: string;
    canBeEmpty: boolean;
    onsave: (text: string) => Promise<boolean>;
    oncancel: () => void;
  };

  let { initial, canBeEmpty, onsave, oncancel }: Props = $props();

  let draft = $state(untrack(() => initial));
  let saving = $state(false);
  let field = $state<HTMLTextAreaElement | undefined>(undefined);

  onMount(() => {
    if (field !== undefined) {
      field.focus();
      field.setSelectionRange(field.value.length, field.value.length);
      field.scrollIntoView({ block: "nearest" });
    }
  });

  async function submit(): Promise<void> {
    const next = draft.trim();
    if (saving || (next === "" && !canBeEmpty)) {
      return;
    }
    if (next === initial.trim()) {
      oncancel();
      return;
    }
    saving = true;
    await onsave(next);
    saving = false;
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void submit();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      oncancel();
    } else if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<form class="editor" data-rcord-protected="compose" data-rcord-target="Modification de votre message, visible de toute la conversation" onsubmit={onSubmit}>
  <textarea
    use:formatField
    bind:this={field}
    bind:value={draft}
    maxlength="4000"
    rows="3"
    aria-label="Modifier le message"
    data-testid="message-editor"
    onkeydown={onKey}
  ></textarea>
  <div class="editor-actions">
    <button type="submit" class="button-primary" disabled={saving || (draft.trim() === "" && !canBeEmpty)}>Enregistrer</button>
    <button type="button" class="button-quiet" onclick={oncancel}>Annuler</button>
    <span class="hint">Entrée pour enregistrer, Échap pour annuler</span>
  </div>
</form>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 4px;
  }
  .editor textarea {
    padding: 10px 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: inherit;
    font: inherit;
    font-size: 0.9375rem;
    line-height: 1.5;
    resize: vertical;
  }
  .editor textarea:focus-visible {
    border-color: var(--brand);
  }
  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .hint {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
</style>
