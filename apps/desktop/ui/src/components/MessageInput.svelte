<script lang="ts">
  import { displayName } from "../lib/format";
  import { plainExcerpt } from "../lib/markdown";
  import { SEND_MESSAGES, grants } from "../lib/permissions";
  import { app, findUser, postMessage, setReplyTarget } from "../lib/store";
  import Composer from "./Composer.svelte";

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const allowed = $derived(grants($app.channelPermissions, SEND_MESSAGES));
  const replyTo = $derived($app.replyTo);
  const placeholder = $derived(
    channel === null
      ? "Sélectionnez un salon"
      : allowed
        ? `Envoyer un message dans #${channel.name}`
        : "Vous n'avez pas la permission d'écrire dans ce salon",
  );
</script>

<div class="input">
  {#if replyTo}
    <div class="replying" role="status">
      <span class="reply-text">
        Réponse à <strong>{displayName(findUser($app, replyTo.author_id), replyTo.author_id)}</strong>
        <span class="excerpt">{plainExcerpt(replyTo.content, 90)}</span>
      </span>
      <button type="button" aria-label="Annuler la réponse" onclick={() => setReplyTarget(null)}>
        ✕
      </button>
    </div>
  {/if}
  <Composer {placeholder} disabled={channel === null || !allowed} onsend={postMessage} />
</div>

<style>
  .input {
    display: flex;
    flex-direction: column;
  }
  .replying {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 0 16px;
    padding: 6px 12px;
    border-radius: 8px 8px 0 0;
    background: #2b2d31;
    color: #b5bac1;
    font-size: 12px;
  }
  .reply-text {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .excerpt {
    overflow: hidden;
    color: #949ba4;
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
    background: #4e5058;
    color: #fff;
    font-size: 11px;
    cursor: pointer;
  }
</style>
