<script lang="ts">
  import type { UploadTarget } from "../lib/api";
  import { displayName, formatDate } from "../lib/format";
  import { ATTACH_FILES, SEND_MESSAGES, grants } from "../lib/permissions";
  import {
    app,
    editLastMessage,
    findUser,
    mentionDirectory,
    messageExcerpt,
    notifyTyping,
    postMessage,
    setReplyTarget,
    timeoutEnd,
  } from "../lib/store";
  import Composer from "./Composer.svelte";

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const silencedUntil = $derived($app.user === null ? null : timeoutEnd($app, $app.user.id));
  const allowed = $derived(
    grants($app.channelPermissions, SEND_MESSAGES) && silencedUntil === null,
  );
  const replyTo = $derived($app.replyTo);
  const uploadTarget = $derived<UploadTarget | null>(
    channel === null ? null : { channelId: channel.id },
  );
  const placeholder = $derived(
    channel === null
      ? "Sélectionnez un salon"
      : silencedUntil !== null
        ? "Vous êtes exclu temporairement de ce serveur"
        : allowed
          ? `Envoyer un message dans #${channel.name}`
          : "Vous n'avez pas la permission d'écrire dans ce salon",
  );
</script>

<div class="input">
  {#if silencedUntil !== null}
    <p class="timeout" role="status" data-testid="timeout-notice">
      Vous êtes exclu temporairement de ce serveur jusqu'au {formatDate(silencedUntil)} : vous ne
      pouvez ni écrire, ni réagir, ni rejoindre un salon vocal.
    </p>
  {/if}
  {#if replyTo}
    <div class="replying" role="status">
      <span class="reply-text">
        Réponse à <strong>{displayName(findUser($app, replyTo.author_id), replyTo.author_id)}</strong>
        <span class="excerpt">{messageExcerpt($app, replyTo, 90)}</span>
      </span>
      <button type="button" aria-label="Annuler la réponse" onclick={() => setReplyTarget(null)}>
        ✕
      </button>
    </div>
  {/if}
  <Composer
    {placeholder}
    disabled={channel === null || !allowed}
    directory={mentionDirectory($app)}
    {uploadTarget}
    canAttach={grants($app.channelPermissions, ATTACH_FILES)}
    onsend={postMessage}
    ontyping={notifyTyping}
    onedit={() => editLastMessage("channel")}
  />
</div>

<style>
  .input {
    display: flex;
    flex-direction: column;
  }
  .timeout {
    margin: 0 16px 6px;
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  .replying {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 0 16px;
    padding: 6px 12px;
    border-radius: 8px 8px 0 0;
    background: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .reply-text {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .excerpt {
    overflow: hidden;
    color: var(--text-faint);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button {
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    cursor: pointer;
  }
</style>
