<script lang="ts">
  import type { PollDraft, SendOptions, UploadTarget } from "../lib/api";
  import { displayName, formatDate } from "../lib/format";
  import { ATTACH_FILES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { slowmodeHeld } from "../lib/slowmode";
  import {
    app,
    editLastMessage,
    findUser,
    mentionDirectory,
    messageExcerpt,
    notifyTyping,
    postMessage,
    postPoll,
    setReplyTarget,
    slowmodeOf,
    timeoutEnd,
  } from "../lib/store";
  import Composer from "./Composer.svelte";
  import Icon from "./Icon.svelte";

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const silencedUntil = $derived($app.user === null ? null : timeoutEnd($app, $app.user.id));
  const allowed = $derived(
    grants($app.channelPermissions, SEND_MESSAGES) && silencedUntil === null,
  );
  const replyTo = $derived($app.replyTo);
  const slowmode = $derived(channel?.slowmode_secs ?? 0);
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
      <Icon name="clock" size={16} />
      <span>
        Vous êtes exclu temporairement de ce serveur jusqu'au {formatDate(silencedUntil)} : vous ne
        pouvez ni écrire, ni réagir, ni rejoindre un salon vocal.
      </span>
    </p>
  {/if}
  {#if replyTo}
    <div class="replying" role="status">
      <span class="reply-mark" aria-hidden="true"><Icon name="reply" size={14} /></span>
      <span class="reply-text">
        Réponse à <strong>{displayName(findUser($app, replyTo.author_id), replyTo.author_id)}</strong>
        <span class="excerpt">{messageExcerpt($app, replyTo, 90)}</span>
      </span>
      <button
        type="button"
        class="icon-button dismiss"
        title="Annuler la réponse"
        aria-label="Annuler la réponse"
        onclick={() => setReplyTarget(null)}
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  {/if}
  <Composer
    {placeholder}
    disabled={channel === null || !allowed}
    directory={mentionDirectory($app)}
    {uploadTarget}
    canAttach={grants($app.channelPermissions, ATTACH_FILES)}
    onsend={(content: string, attachmentIds?: string[], options?: SendOptions) =>
      slowmodeHeld(channel?.id ?? null) ? Promise.resolve(false) : postMessage(content, attachmentIds, options)}
    onpoll={(draft: PollDraft) =>
      channel === null ? Promise.resolve(false) : postPoll({ kind: "channel", channelId: channel.id }, draft)}
    ontyping={notifyTyping}
    onedit={() => editLastMessage("channel")}
  />
  {#if channel !== null && slowmode > 0 && allowed}
    {#await import("./SlowmodeNotice.svelte") then loaded}
      {@const SlowmodeNotice = loaded.default}
      <SlowmodeNotice
        channelId={channel.id}
        seconds={slowmode}
        exempt={slowmodeOf($app, channel.id) === 0}
      />
    {/await}
  {/if}
</div>

<style>
  .input {
    display: flex;
    flex-direction: column;
  }
  .timeout {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 0 16px 8px;
    padding: 10px 12px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-lg);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    line-height: 1.4;
  }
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
  .dismiss {
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 50%;
  }
  @media (max-width: 767px) {
    .timeout,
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
