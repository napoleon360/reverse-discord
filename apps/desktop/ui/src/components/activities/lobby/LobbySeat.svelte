<script lang="ts">
  import type { Snippet } from "svelte";
  import { fly } from "svelte/transition";
  import type { Id } from "../../../lib/api";
  import { motion } from "../../../lib/avatarMotion";
  import { accentColor, avatarPicture, initials } from "../../../lib/format";
  import { app, findUser } from "../../../lib/store";
  import Icon from "../../Icon.svelte";

  type Props = {
    name: string;
    userId?: Id | null;
    bot?: boolean;
    self?: boolean;
    host?: boolean;
    state?: "ready" | "lost" | "waiting" | null;
    testid?: string;
    level?: string;
    trailing?: Snippet;
  };

  let { name, userId = null, bot = false, self = false, host = false, state = null, testid, level, trailing }: Props = $props();

  const user = $derived(userId === null ? null : findUser($app, userId));
  const portrait = $derived(user === null ? null : avatarPicture(user.avatar_url, { motion: $motion }));
  const appear = $derived({ y: 6, duration: $motion.reduced ? 0 : 180 });
</script>

<li class="seat" class:self class:bot data-testid={testid} data-user={userId ?? undefined} data-level={level} transition:fly={appear}>
  <span
    class="face"
    aria-hidden="true"
    style:background={!bot && portrait === null && userId !== null ? accentColor(userId) : undefined}
  >
    {#if bot}
      <Icon name="bot" size={16} />
    {:else if portrait}
      <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(name)}
    {/if}
  </span>
  <span class="who">
    <span class="name">{name}{self ? " (vous)" : ""}</span>
    {#if host || state !== null}
      <span class="tags">
        {#if host}
          <span class="tag host"><Icon name="crown" size={10} />Hôte</span>
        {/if}
        {#if state === "ready"}
          <span class="tag ready" data-testid="lobby-ready"><Icon name="check" size={10} />Prêt</span>
        {:else if state === "lost"}
          <span class="tag lost" data-testid="lobby-lost"><Icon name="signal" size={10} />Connexion perdue</span>
        {:else if state === "waiting"}
          <span class="tag waiting" data-testid="lobby-waiting"><Icon name="hourglass" size={10} />Pas encore prêt</span>
        {/if}
      </span>
    {/if}
  </span>
  {#if trailing}
    <span class="trailing">{@render trailing()}</span>
  {/if}
</li>

<style>
  .seat {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 8px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      background-color var(--rcord-motion-fast) var(--rcord-ease);
  }
  .seat.self {
    border-color: var(--rcord-border-strong);
  }
  .face {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-on-accent);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
  }
  .bot .face {
    border: 1px solid var(--rcord-border-muted);
    color: var(--rcord-text-muted);
  }
  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .who {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 6px;
    border-radius: var(--rcord-radius-pill);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-bold);
    line-height: 1.4;
  }
  .host {
    background-color: var(--rcord-accent);
    background-image: var(--rcord-accent-gradient);
    color: var(--rcord-text-on-accent);
  }
  .ready {
    background-color: var(--rcord-bg-success-soft);
    color: var(--rcord-text-success);
    animation: ready-pop var(--rcord-motion-slow) var(--rcord-ease) both;
  }
  .lost {
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-warning);
  }
  .waiting {
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
  }
  .trailing {
    display: inline-flex;
    flex: 0 1 auto;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  @keyframes ready-pop {
    0% {
      transform: scale(0.6);
      opacity: 0;
    }
    70% {
      transform: scale(1.08);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .seat {
      transition: none;
    }
    .ready {
      animation: none;
    }
  }
</style>
