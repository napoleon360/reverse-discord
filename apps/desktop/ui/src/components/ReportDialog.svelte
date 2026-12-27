<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { displayName } from "../lib/format";
  import { app, findUser, messageExcerpt } from "../lib/store";
  import { closeReport, submitReport } from "../lib/accountActions";
  import Icon from "./Icon.svelte";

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

<div class="ui-overlay top">
  <button type="button" class="ui-backdrop" aria-label="Fermer le signalement" onclick={closeReport}
  ></button>
  <div
    class="ui-dialog panel"
    data-rcord-protected="compose"
    role="dialog"
    aria-modal="true"
    aria-labelledby="report-title"
    data-testid="report-dialog"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark danger" aria-hidden="true"><Icon name="flag" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="report-title">
          {target?.kind === "message" ? "Signaler un message" : "Signaler un membre"}
        </h2>
        <p class="ui-dialog-subtitle">Les modérateurs du serveur recevront votre signalement</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={closeReport}>
        <Icon name="close" size={18} />
      </button>
    </header>
    {#if done}
      <div class="ui-dialog-body">
        <p class="ui-alert success" role="status" data-testid="report-done">
          <Icon name="check" size={16} />
          <span>Signalement envoyé. Les modérateurs du serveur vont l'examiner.</span>
        </p>
      </div>
      <div class="ui-dialog-foot">
        <button type="button" class="button-primary" onclick={closeReport}>Fermer</button>
      </div>
    {:else}
      <form class="form" onsubmit={submit}>
        <div class="ui-dialog-body">
          <p class="subject">
            {target?.kind === "message" ? "Message de" : "Membre :"} <strong>{subject}</strong>
          </p>
          {#if excerpt !== null}
            <blockquote>{excerpt}</blockquote>
          {/if}
          <label class="ui-form-label">
            Raison du signalement
            <textarea
              class="ui-field"
              data-testid="report-reason"
              bind:value={reason}
              maxlength={REASON_MAX}
              rows="4"
              required
              use:focusField
            ></textarea>
          </label>
          {#if error}
            <p class="ui-alert danger" role="alert" data-testid="report-error">{error}</p>
          {/if}
        </div>
        <div class="ui-dialog-foot">
          <button type="button" class="button-quiet" disabled={busy} onclick={closeReport}>
            Annuler
          </button>
          <button
            type="submit"
            class="button-danger"
            data-testid="report-submit"
            disabled={busy || reason.trim() === ""}
          >
            <Icon name="flag" size={16} />
            {busy ? "Envoi…" : "Envoyer le signalement"}
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .top {
    z-index: calc(var(--z-modal) + 20);
  }
  .panel {
    width: min(480px, 100%);
  }
  .form {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .subject {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .subject strong {
    color: var(--text-strong);
  }
  blockquote {
    margin: 0;
    padding: 8px 12px;
    border-left: 3px solid var(--brand);
    border-radius: var(--radius-sm);
    background-color: var(--surface-inset);
    color: var(--text-normal);
    font-size: 0.8125rem;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  textarea {
    font: inherit;
    font-size: 0.875rem;
    resize: vertical;
  }
</style>
