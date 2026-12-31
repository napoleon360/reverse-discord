<script lang="ts">
  import { emojiUrl } from "../lib/api";
  import type { Id, ReactionSummary } from "../lib/api";
  import { openChatOverlay } from "../lib/chatOverlay";
  import type { ChatPlace } from "../lib/chatOverlay";
  import { chipKey, reactionChips, superPulses } from "../lib/superReactions";
  import type { ReactionChip } from "../lib/superReactions";
  import Icon from "./StartIcon.svelte";

  type ReactorList = { count: number; names: string[] };

  type KnownReactors = { stamp: string; count: number; names: string[] | null };

  type CustomReaction = { id: Id; name: string; animated: boolean };

  type Props = {
    id: string;
    reactions: ReactionSummary[];
    canReact?: boolean;
    canModerate?: boolean;
    place?: ChatPlace | null;
    onreact?: (emoji: string, burst: boolean) => void;
    onreactors?: (emoji: string, burst: boolean) => Promise<ReactorList | null>;
  };

  const HOVER_DELAY_MS = 300;
  const CUSTOM_TOKEN = /^<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>$/;
  const STILL_MOTION =
    typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  let { id, reactions, canReact = false, canModerate = false, place = null, onreact, onreactors }: Props = $props();

  let reactors = $state<Record<string, KnownReactors>>({});
  let hovered = $state<string | null>(null);
  let burstColors = $state<Record<string, string>>({});
  const chips = $derived(reactionChips(reactions));
  const pulse = $derived($superPulses[id]);

  $effect(() => {
    const wanted = chips.filter((chip) => chip.burst && burstColors[chip.emoji] === undefined).map((chip) => chip.emoji);
    if (wanted.length === 0) {
      return;
    }
    void import("../lib/superColor").then(async (loaded) => {
      for (const emoji of wanted) {
        const custom = customReaction(emoji);
        const color = await loaded.superColor(emoji, custom === null ? null : emojiUrl(custom.id, false));
        burstColors = { ...burstColors, [emoji]: color };
      }
    }).catch(() => undefined);
  });
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;

  function customReaction(emoji: string): CustomReaction | null {
    const found = CUSTOM_TOKEN.exec(emoji);
    return found === null ? null : { id: found[3], name: found[2], animated: found[1] === "a" };
  }

  function reactionLabel(emoji: string): string {
    const custom = customReaction(emoji);
    return custom === null ? emoji : `:${custom.name}:`;
  }

  function customImage(id: Id, animated: boolean): string {
    return emojiUrl(id, animated && !STILL_MOTION);
  }

  function showReactions(emoji: string | null, burst = false): void {
    if (place !== null) {
      openChatOverlay({ kind: "reactions", place, messageId: id, emoji, burst, moderate: canModerate });
    }
  }

  function reactionMenu(event: MouseEvent, chip: ReactionChip): void {
    if (place === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    showReactions(chip.emoji, chip.burst);
  }

  function reactionStamp(chip: ReactionChip): string {
    return `${chip.count}:${chip.mine}`;
  }

  async function loadReactors(chip: ReactionChip): Promise<void> {
    if (onreactors === undefined) {
      return;
    }
    const key = chipKey(chip.emoji, chip.burst);
    const stamp = reactionStamp(chip);
    if (reactors[key]?.stamp === stamp) {
      return;
    }
    reactors = { ...reactors, [key]: { stamp, count: chip.count, names: null } };
    const listed = await onreactors(chip.emoji, chip.burst);
    reactors = {
      ...reactors,
      [key]: {
        stamp,
        count: listed?.count ?? chip.count,
        names: listed?.names ?? [],
      },
    };
  }

  function chipCount(chip: ReactionChip): string {
    const noun = chip.burst ? "Super Réaction" : "réaction";
    return `${chip.count} ${noun}${chip.count > 1 ? "s" : ""}`;
  }

  function reactorsLabel(chip: ReactionChip): string {
    const known = reactors[chipKey(chip.emoji, chip.burst)];
    if (known === undefined || known.names === null) {
      return "Chargement…";
    }
    if (known.names.length === 0) {
      return chipCount(chip);
    }
    const hidden = Math.max(known.count - known.names.length, 0);
    const listed = known.names.join(", ");
    const names = hidden === 0 ? listed : `${listed} et ${hidden} autre${hidden > 1 ? "s" : ""}`;
    return chip.burst ? `Super Réaction de ${names}` : names;
  }

  function clearHover(): void {
    if (hoverTimer !== null) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
  }

  function hoverReaction(chip: ReactionChip): void {
    if (onreactors === undefined) {
      return;
    }
    clearHover();
    hovered = chipKey(chip.emoji, chip.burst);
    hoverTimer = setTimeout(() => {
      hoverTimer = null;
      void loadReactors(chip);
    }, HOVER_DELAY_MS);
  }

  function leaveReaction(): void {
    clearHover();
    hovered = null;
  }

  function react(emoji: string, burst = false): void {
    onreact?.(emoji, burst);
  }
</script>

<div class="reactions">
  {#each chips as chip (chipKey(chip.emoji, chip.burst))}
    {@const custom = customReaction(chip.emoji)}
    <span class="reaction-wrap">
      <button
        type="button"
        class="reaction"
        class:mine={chip.mine}
        class:super={chip.burst}
        style:--burst-color={chip.burst ? burstColors[chip.emoji] : undefined}
        aria-pressed={chip.mine}
        aria-label={`${reactionLabel(chip.emoji)} ${chipCount(chip)}`}
        data-testid={chip.burst ? "super-reaction" : undefined}
        disabled={!canReact && !chip.mine}
        onclick={() => react(chip.emoji, chip.burst)}
        onmouseenter={() => hoverReaction(chip)}
        onmouseleave={leaveReaction}
        onfocus={() => hoverReaction(chip)}
        onblur={leaveReaction}
        oncontextmenu={(event) => reactionMenu(event, chip)}
      >
        {#if custom}
          <img
            class="reaction-emoji"
            src={customImage(custom.id, custom.animated)}
            alt=""
            loading="lazy"
          />
        {:else}
          <span aria-hidden="true">{chip.emoji}</span>
        {/if}
        <span class="count">{chip.count}</span>
        {#if chip.burst && pulse !== undefined && pulse.emoji === chip.emoji}
          {#key pulse.stamp}
            <span class="super-burst" aria-hidden="true" data-testid="super-burst"></span>
          {/key}
        {/if}
      </button>
      {#if hovered === chipKey(chip.emoji, chip.burst)}
        <span class="reactors-tip" role="tooltip">{reactorsLabel(chip)}</span>
      {/if}
    </span>
  {/each}
  {#if place !== null}
    <button
      type="button"
      class="reaction details"
      title="Voir les réactions"
      aria-label="Voir les réactions"
      data-testid="reaction-details"
      onclick={() => showReactions(null)}
    >
      <Icon name="more" size={16} />
    </button>
  {/if}
</div>

<style>
  .reaction-emoji {
    width: 1.125rem;
    height: 1.125rem;
    object-fit: contain;
  }
  .reactions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 6px;
  }
  .reaction {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 9px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-pill);
    background-color: var(--bg-secondary);
    color: var(--text-normal);
    font-size: 0.875rem;
    cursor: pointer;
    transition:
      background-color var(--transition),
      border-color var(--transition),
      transform var(--transition);
  }
  .reaction:hover:not(:disabled) {
    border-color: var(--border-strong);
    background-color: var(--bg-hover);
  }
  .reaction:active:not(:disabled) {
    transform: scale(0.96);
  }
  .reaction.mine {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .reaction.super {
    --burst-tint: var(--burst-color, var(--brand));
    position: relative;
    border-color: color-mix(in srgb, var(--burst-tint) 70%, var(--border-subtle));
    background-color: color-mix(in srgb, var(--burst-tint) 14%, var(--bg-secondary));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--burst-tint) 35%, transparent);
  }
  .reaction.super.mine {
    border-color: var(--burst-tint);
    background-color: color-mix(in srgb, var(--burst-tint) 26%, var(--bg-secondary));
  }
  .super-burst {
    position: absolute;
    inset: -6px;
    border: 2px solid var(--burst-tint);
    border-radius: var(--radius-pill);
    opacity: 0;
    pointer-events: none;
    animation: super-burst 250ms cubic-bezier(0.2, 0, 0, 1);
  }
  @keyframes super-burst {
    from {
      opacity: 0.9;
      transform: scale(0.7);
    }
    to {
      opacity: 0;
      transform: scale(1.25);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .super-burst {
      display: none;
    }
  }
  :global(:root[data-rcord-motion="reduced"]) .super-burst {
    display: none;
  }
  .reaction:disabled {
    cursor: default;
  }
  .reaction .count {
    font-size: 0.75rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .reaction.details {
    padding: 1px 6px;
    color: var(--text-faint);
  }
  .reaction-wrap {
    position: relative;
    display: inline-flex;
  }
  .reactors-tip {
    position: absolute;
    bottom: calc(100% + 6px);
    left: 0;
    z-index: 3;
    width: max-content;
    max-width: 260px;
    padding: 6px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--bg-floating);
    color: var(--text-normal);
    font-size: 0.75rem;
    box-shadow: var(--shadow-md);
    pointer-events: none;
  }
  @media (max-width: 767px) {
    .reaction {
      min-height: 44px;
      padding: 2px 12px;
    }
  }
</style>
