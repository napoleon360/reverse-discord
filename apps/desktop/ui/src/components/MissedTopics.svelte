<script lang="ts">
  import type { Id } from "../lib/api";
  import { onDestroy } from "svelte";
  import { onDispatch, topicsPanel } from "../lib/panels";
  import { countLabel } from "../lib/socialText";
  import { channelSummaries } from "../lib/summaries";
  import type { ChannelSummary } from "../lib/summaries";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id; after: Id };

  let { channelId, after }: Props = $props();

  const PREVIEW = 3;
  const LIMIT = 10;

  let topics = $state<ChannelSummary[]>([]);
  let more = $state(false);
  let dismissed = $state(false);

  const preview = $derived(topics.slice(0, PREVIEW).map((entry) => entry.topic).join(" · "));

  let generation = 0;

  async function load(): Promise<void> {
    const ticket = ++generation;
    try {
      const page = await channelSummaries(channelId, { after, limit: LIMIT });
      if (ticket === generation) {
        topics = page.state === "active" ? page.topics : [];
        more = page.has_more;
      }
    } catch {
      if (ticket === generation) {
        topics = [];
      }
    }
  }

  function open(): void {
    dismissed = true;
    topicsPanel.set({ channelId, after });
  }

  const stop = onDispatch((event, payload) => {
    if (event === "CHANNEL_SUMMARIES_UPDATE" && payload.channel_id === channelId) {
      topics = [];
      void load();
    }
  });

  onDestroy(stop);

  $effect(() => {
    void load();
  });
</script>

{#if topics.length > 0 && !dismissed}
  <div class="missed" role="region" aria-label="Ce que vous avez manqué" data-testid="missed-topics">
    <span class="missed-mark" aria-hidden="true"><Icon name="sparkle" size={14} /></span>
    <p class="missed-text">
      <strong>Ce que vous avez manqué</strong>
      <span>
        {countLabel(topics.length, "sujet", "sujets")}{more ? " et plus" : ""} depuis votre dernière lecture :
        {preview}{topics.length > PREVIEW ? "…" : ""}
      </span>
    </p>
    <button type="button" class="button-secondary ui-compact" data-testid="missed-topics-open" onclick={open}>
      Voir les sujets
    </button>
    <button
      type="button"
      class="icon-button dismiss"
      title="Masquer"
      aria-label="Masquer « Ce que vous avez manqué »"
      onclick={() => (dismissed = true)}
    >
      <Icon name="close" size={14} />
    </button>
  </div>
{/if}

<style>
  .missed {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    min-width: 0;
    margin: 8px 16px 0;
    padding: 8px 10px;
    border: 1px solid var(--border-muted);
    border-left: 3px solid var(--brand);
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
  }
  .missed-mark {
    display: flex;
    flex: none;
    color: var(--text-accent);
  }
  .missed-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .missed-text strong {
    color: var(--text-strong);
  }
  .missed-text span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .missed button {
    flex: none;
  }
  .dismiss {
    width: 1.75rem;
    height: 1.75rem;
  }
  @media (max-width: 767px) {
    .missed {
      flex-wrap: wrap;
      margin: 6px 8px 0;
    }
    .missed-text {
      flex-basis: calc(100% - 64px);
    }
    .missed button {
      min-height: 44px;
    }
    .dismiss {
      width: 44px;
    }
  }
</style>
