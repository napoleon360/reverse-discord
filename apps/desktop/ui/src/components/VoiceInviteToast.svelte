<script lang="ts">
  import { accentColor, avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { acceptVoiceInvite, dismissVoiceInvite, inviteNotice, voiceInvites } from "../lib/voiceInvites";
  import Icon from "./Icon.svelte";

  let joining = $state<string | null>(null);

  async function join(id: string): Promise<void> {
    joining = id;
    await acceptVoiceInvite(id);
    joining = null;
  }
</script>

{#if $voiceInvites.length > 0 || $inviteNotice !== null}
  <div class="stack" role="region" aria-label="Invitations vocales" data-testid="voice-invites">
    {#if $inviteNotice !== null}
      <p
        class="ui-card notice"
        class:failed={!$inviteNotice.ok}
        role="status"
        data-testid="voice-invite-notice"
        data-ok={$inviteNotice.ok}
      >
        <Icon name={$inviteNotice.ok ? "phone" : "alert"} size={16} />
        <span>{$inviteNotice.text}</span>
      </p>
    {/if}
    {#each $voiceInvites as invite (invite.id)}
      {@const picture = avatarPicture(invite.avatarUrl, { motion: $motion, always: true })}
      <article class="ui-card invite" data-testid="voice-invite" data-channel={invite.channelId} aria-live="polite">
        <span class="avatar" style:background-color={accentColor(invite.fromId)} aria-hidden="true">
          {#if picture !== null}
            <img src={picture} alt="" />
          {:else}
            {initials(invite.fromName)}
          {/if}
        </span>
        <div class="body">
          <p class="title">
            <strong>{invite.fromName}</strong> vous invite au vocal
          </p>
          <p class="where" title={`${invite.channelName} · ${invite.guildName}`}>
            <Icon name="volume" size={12} />
            <span>{invite.channelName} · {invite.guildName}</span>
          </p>
          <div class="actions">
            <button
              type="button"
              class="button-primary ui-compact"
              data-testid="voice-invite-join"
              disabled={joining !== null}
              onclick={() => void join(invite.id)}
            >
              {joining === invite.id ? "Connexion…" : "Rejoindre le vocal"}
            </button>
            <button
              type="button"
              class="button-quiet ui-compact"
              data-testid="voice-invite-dismiss"
              onclick={() => dismissVoiceInvite(invite.id)}
            >
              Ignorer
            </button>
          </div>
        </div>
      </article>
    {/each}
  </div>
{/if}

<style>
  .stack {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(340px, calc(100vw - 32px));
    pointer-events: none;
  }
  .invite,
  .notice {
    pointer-events: auto;
    animation: rise 160ms ease-out;
  }
  .invite {
    display: flex;
    gap: 10px;
    padding: 12px;
  }
  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 10px 12px;
    color: var(--rcord-text-success);
  }
  .notice.failed {
    color: var(--rcord-text-danger);
  }
  .avatar {
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--rcord-text-on-accent);
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .title,
  .where {
    margin: 0;
  }
  .title {
    color: var(--rcord-text-normal);
  }
  .where {
    display: flex;
    align-items: center;
    gap: 4px;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .actions {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .invite,
    .notice {
      animation: none;
    }
  }
</style>
