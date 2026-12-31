<script lang="ts">
  import type { DmMessage, Message } from "../lib/api";
  import { displayName } from "../lib/format";
  import { app, authorBadge, findUser, messageExcerpt } from "../lib/store";
  import { setReplyPing } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Props = { message: Message | DmMessage; ondismiss: () => void };

  let { message, ondismiss }: Props = $props();

  const badge = $derived(authorBadge($app, message));
</script>

<div class="replying" role="status" data-testid="reply-banner">
  <span class="reply-mark" aria-hidden="true"><Icon name="reply" size={14} /></span>
  <span class="reply-text">
    Réponse à <strong>{displayName(findUser($app, message.author_id), message.author_id)}{#if badge !== null}&nbsp;<span class="ui-badge" data-testid="quote-badge">{badge}</span>{/if}</strong>
    <span class="excerpt">{messageExcerpt($app, message, 90)}</span>
  </span>
  {#if message.author_id !== $app.user?.id}
    <button
      type="button"
      class="reply-ping"
      class:on={$app.replyPing}
      aria-pressed={$app.replyPing}
      title={$app.replyPing
        ? "Mention activée : l'auteur sera notifié. Cliquer pour la désactiver."
        : "Mention désactivée : l'auteur ne sera pas notifié. Cliquer pour l'activer."}
      data-testid="reply-ping"
      onclick={() => setReplyPing(!$app.replyPing)}
    >
      @{$app.replyPing ? "ON" : "OFF"}
    </button>
  {/if}
  <button
    type="button"
    class="icon-button dismiss"
    title="Annuler la réponse"
    aria-label="Annuler la réponse"
    onclick={ondismiss}
  >
    <Icon name="close" size={14} />
  </button>
</div>

<style>
  .replying {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 16px 6px;
    padding: 4px 6px 4px 10px;
    border: 1px solid var(--border-subtle);
    border-left: 3px solid var(--brand);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .reply-mark {
    display: inline-flex;
    flex: none;
    color: var(--text-accent);
  }
  .reply-text {
    display: flex;
    flex: 1;
    gap: 6px;
    min-width: 0;
  }
  .excerpt {
    overflow: hidden;
    color: var(--text-faint);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .reply-ping {
    flex: none;
    padding: 2px 8px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: transparent;
    color: var(--text-faint);
    font: inherit;
    font-size: 0.6875rem;
    font-weight: 700;
    cursor: pointer;
  }
  .reply-ping.on {
    border-color: var(--brand);
    color: var(--text-accent);
  }
  .dismiss {
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 50%;
  }
  @media (max-width: 767px) {
    .replying {
      margin-right: 8px;
      margin-left: 8px;
    }
    .dismiss {
      width: 44px;
      height: 44px;
    }
  }
</style>
