<script lang="ts">
  import type { Id } from "../lib/api";
  import { clipCards, clipEditor } from "../lib/clipState";
  import type { ClipCard } from "../lib/clipState";
  import { clock } from "../lib/clips/timeline";
  import { displayName } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { current?: number | null; onopen?: () => void };

  let { current = null, onopen }: Props = $props();

  let confirming = $state<number | null>(null);

  const time = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit", second: "2-digit" });

  function name(userId: Id): string {
    return $app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId);
  }

  function describe(card: ClipCard): string {
    return card.own ? "Votre partage" : `Partage de ${name(card.owner)}`;
  }

  async function remove(id: number): Promise<void> {
    if (confirming !== id) {
      confirming = id;
      return;
    }
    confirming = null;
    const { shelf } = await import("../lib/clips/control");
    shelf.remove(id);
  }
</script>

{#if $clipCards.length === 0}
  <p class="ui-hint" data-testid="clip-list-empty">Aucun clip pendant cette session.</p>
{:else}
  <ul class="clips" aria-label="Clips récents" data-testid="clip-list">
    {#each $clipCards as card (card.id)}
      <li class:current={card.id === current} data-testid="clip-card" data-clip={card.id}>
        <span class="text">
          <strong>{describe(card)}</strong>
          <span class="detail">
            {time.format(card.takenAt)} · {clock(card.duration)}{card.moment === null ? "" : " · moment fort"}
          </span>
        </span>
        {#if card.id !== current}
          <button
            type="button"
            class="icon-button"
            title="Éditer ce clip"
            data-testid="clip-open"
            onclick={() => {
              clipEditor.set(card.id);
              onopen?.();
            }}
          >
            <Icon name="pencil" size={16} />
            <span class="sr-only">Éditer le clip de {time.format(card.takenAt)}</span>
          </button>
          <button
            type="button"
            class={confirming === card.id ? "button-danger ui-compact" : "icon-button"}
            title="Supprimer ce clip"
            data-testid="clip-remove"
            onblur={() => (confirming = null)}
            onclick={() => void remove(card.id)}
          >
            {#if confirming === card.id}
              Supprimer ?
            {:else}
              <Icon name="trash" size={16} />
              <span class="sr-only">Supprimer le clip de {time.format(card.takenAt)}</span>
            {/if}
          </button>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .clips {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-sm);
  }
  li:hover {
    background-color: var(--rcord-bg-hover);
  }
  li.current {
    background-color: var(--rcord-bg-accent-soft);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  strong {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
