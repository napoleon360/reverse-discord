<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { displayName } from "../lib/format";
  import { app, closeReport, findUser, messageExcerpt, submitReport } from "../lib/store";

  const REASON_MAX = 512;

  let reason = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let done = $state(false);

  const target = $derived($app.reportTarget);
  const subject = $derived.by((): string => {
    if (target === null) {
      return "";
    }
    const userId = target.kind === "user" ? target.userId : target.authorId;
    return displayName(findUser($app, userId), userId);
  });
  const excerpt = $derived.by((): string | null => {
    if (target === null || target.kind !== "message") {
      return null;
    }
    const message = $app.messages.find((entry) => entry.id === target.messageId);
    return message === undefined ? null : messageExcerpt($app, message, 140);
  });

  function focusField(node: HTMLElement): void {
    node.focus();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      closeReport();
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || reason.trim() === "") {
      return;
    }
    busy = true;
    error = null;
    const outcome = await submitReport(reason);
    busy = false;
    if (outcome.ok) {
      done = true;
    } else {
      error = outcome.error;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="overlay">
  <button type="button" class="backdrop" aria-label="Fermer le signalement" onclick={closeReport}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="report-title"
    data-testid="report-dialog"
    use:focusTrap
  >
    <h2 id="report-title">
      {target?.kind === "message" ? "Signaler un message" : "Signaler un membre"}
    </h2>
    {#if done}
      <p class="done" role="status" data-testid="report-done">
        Signalement envoyé. Les modérateurs du serveur vont l'examiner.
      </p>
      <div class="actions">
        <button type="button" onclick={closeReport}>Fermer</button>
      </div>
    {:else}
      <form onsubmit={submit}>
        <p class="subject">
          {target?.kind === "message" ? "Message de" : "Membre :"} <strong>{subject}</strong>
        </p>
        {#if excerpt !== null}
          <blockquote>{excerpt}</blockquote>
        {/if}
        <label>
          Raison du signalement
          <textarea
            data-testid="report-reason"
            bind:value={reason}
            maxlength={REASON_MAX}
            rows="4"
            required
            use:focusField
          ></textarea>
        </label>
        {#if error}
          <p class="error" role="alert" data-testid="report-error">{error}</p>
        {/if}
        <div class="actions">
          <button type="submit" data-testid="report-submit" disabled={busy || reason.trim() === ""}>
            {busy ? "Envoi…" : "Envoyer le signalement"}
          </button>
          <button type="button" class="secondary" disabled={busy} onclick={closeReport}>
            Annuler
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(440px, calc(100vw - 32px));
    padding: 18px;
    border-radius: 10px;
    background: var(--bg-primary);
    box-shadow: 0 16px 48px var(--shadow-high);
  }
  h2 {
    margin: 0;
    font-size: 1.0625rem;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .subject {
    margin: 0;
    font-size: 0.8125rem;
  }
  blockquote {
    margin: 0;
    padding: 6px 10px;
    border-left: 3px solid var(--border-strong);
    color: var(--text-muted);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  textarea {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
    font: inherit;
    resize: vertical;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions button {
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .actions button.secondary {
    background: var(--button-secondary-bg);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  .done {
    margin: 0;
    color: var(--text-success);
    font-size: 0.875rem;
  }
</style>
