<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { guildFollows, unfollow } from "../../lib/channelTools";
  import type { ChannelFollow } from "../../lib/channelTools";
  import { formatDate } from "../../lib/format";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let follows = $state<ChannelFollow[]>([]);
  let loaded = $state(false);
  let failure = $state<string | null>(null);
  let busy = $state(false);

  async function refresh(): Promise<void> {
    const listed = await guildFollows(guildId);
    loaded = true;
    if (listed.ok) {
      follows = listed.value;
      failure = null;
    } else {
      failure = listed.error;
    }
  }

  onMount(() => {
    void refresh();
  });

  async function remove(follow: ChannelFollow): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const removed = await unfollow(follow.id);
    busy = false;
    if (removed.ok) {
      follows = follows.filter((entry) => entry.id !== follow.id);
    } else {
      failure = removed.error;
    }
  }
</script>

<fieldset class="ui-section" data-testid="followed-channels">
  <legend>Salons d'annonces suivis</legend>
  <p class="ui-hint">
    Les messages publiés dans ces salons d'autres serveurs sont relayés ici. Suivez un salon depuis son
    bouton « Suivre ».
  </p>
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
  {/if}
  {#if !loaded}
    <p class="ui-hint">Chargement…</p>
  {:else if follows.length === 0}
    <p class="ui-empty">Aucun salon suivi pour l'instant.</p>
  {:else}
    <ul class="follows">
      {#each follows as follow (follow.id)}
        <li data-testid="followed-channel">
          <span class="route">
            <strong>{follow.source_guild_name} · #{follow.source_channel_name}</strong>
            <small>vers #{follow.target_channel_name} · depuis le {formatDate(follow.created_at)}</small>
          </span>
          <button
            type="button"
            class="button-danger"
            disabled={busy}
            aria-label={`Ne plus suivre #${follow.source_channel_name} de ${follow.source_guild_name}`}
            data-testid="unfollow"
            onclick={() => void remove(follow)}
          >
            Se désabonner
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</fieldset>

<style>
  .follows {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .follows li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .route {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .route strong {
    overflow: hidden;
    color: var(--text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .route small {
    color: var(--text-muted);
  }
</style>
