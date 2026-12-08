<script lang="ts">
  import type { Id } from "../lib/api";
  import { displayName } from "../lib/format";
  import { app } from "../lib/store";
  import { sendVoiceInvite } from "../lib/voiceInvites";
  import type { InviteOutcome } from "../lib/voiceInvites";

  type Props = { channelId: Id };

  const SHOWN_MAX = 12;

  let { channelId }: Props = $props();

  let filter = $state("");
  let sending = $state<Id | null>(null);
  let outcomes = $state<Record<Id, InviteOutcome>>({});

  const friends = $derived(
    $app.relationships
      .filter((entry) => entry.kind === "friend")
      .filter((entry) => $app.voiceStates[entry.user.id]?.channelId !== channelId)
      .map((entry) => ({
        id: entry.user.id,
        name: entry.nickname ?? displayName(entry.user, entry.user.id),
        online: entry.status != null && entry.status !== "offline",
      }))
      .filter((entry) => entry.name.toLowerCase().includes(filter.trim().toLowerCase()))
      .sort((left, right) => Number(right.online) - Number(left.online) || left.name.localeCompare(right.name))
      .slice(0, SHOWN_MAX),
  );

  async function ring(userId: Id): Promise<void> {
    sending = userId;
    const outcome = await sendVoiceInvite(userId);
    outcomes = { ...outcomes, [userId]: outcome };
    sending = null;
  }
</script>

<div class="picker" data-testid="voice-invite-picker">
  <input
    type="search"
    class="ui-field"
    placeholder="Rechercher un ami"
    aria-label="Rechercher un ami à inviter"
    data-testid="voice-invite-search"
    bind:value={filter}
  />
  {#if friends.length === 0}
    <p class="empty">Aucun ami à inviter.</p>
  {:else}
    <ul>
      {#each friends as friend (friend.id)}
        {@const outcome = outcomes[friend.id]}
        <li data-testid="voice-invite-friend" data-user={friend.id}>
          <span class="dot" class:online={friend.online} aria-hidden="true"></span>
          <span class="name" title={friend.name}>{friend.name}</span>
          <button
            type="button"
            class="button-secondary ui-compact"
            data-testid="voice-invite-ring"
            disabled={sending !== null}
            onclick={() => void ring(friend.id)}
          >
            {sending === friend.id ? "…" : "Sonner"}
          </button>
          {#if outcome !== undefined}
            <p class="outcome" class:failed={!outcome.ok} data-testid="voice-invite-outcome" data-ok={outcome.ok}>
              {outcome.text}
            </p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 2px var(--rcord-status-offline);
  }
  .dot.online {
    background-color: var(--rcord-status-online);
    box-shadow: none;
  }
  .name {
    overflow: hidden;
    color: var(--rcord-text-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .outcome {
    grid-column: 2 / 4;
    margin: 0;
    color: var(--rcord-text-success);
    font-size: var(--rcord-font-size-xs);
  }
  .outcome.failed {
    color: var(--rcord-text-danger);
  }
  .empty {
    margin: 0;
    color: var(--rcord-text-faint);
  }
</style>
