<script lang="ts">
  import type { Snippet } from "svelte";
  import { onMount } from "svelte";
  import { dismissable } from "../lib/dismiss";
  import { portal } from "../lib/portal";
  import { isCompact, popoverFrame } from "../lib/voicePopover";
  import type { OpenPopover, PopoverFrame } from "../lib/voicePopover";

  type Props = {
    kind: OpenPopover;
    id: string;
    title: string;
    anchor: () => HTMLElement | null;
    trigger: () => HTMLElement | null;
    onclose: () => void;
    children: Snippet;
  };

  const MOBILE_QUERY = "(max-width: 767px)";
  const VISIBLE_SHARE = 0.5;

  let { kind, id, title, anchor, trigger, onclose, children }: Props = $props();

  let frame = $state<PopoverFrame | null>(null);

  function pixels(name: string): number | null {
    const value = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name));
    return Number.isFinite(value) ? value : null;
  }

  function columnRight(): number | null {
    if (window.matchMedia(MOBILE_QUERY).matches) {
      return null;
    }
    const rail = pixels("--rcord-rail-width");
    const sidebar = pixels("--rcord-sidebar-width");
    return rail === null || sidebar === null ? null : rail + sidebar;
  }

  function measure(): void {
    const node = anchor();
    if (node === null) {
      return;
    }
    const box = node.getBoundingClientRect();
    frame = popoverFrame(
      kind,
      { left: box.left, top: box.top, right: box.right, bottom: box.bottom },
      columnRight(),
      { width: window.innerWidth, height: window.innerHeight },
    );
  }

  $effect(() => {
    void kind;
    measure();
  });

  onMount(() => {
    const node = anchor();
    const watcher =
      node === null
        ? null
        : new IntersectionObserver(
            (entries) => {
              if (entries.some((entry) => !entry.isIntersecting || entry.intersectionRatio < VISIBLE_SHARE)) {
                onclose();
              }
            },
            { threshold: [VISIBLE_SHARE] },
          );
    if (node !== null) {
      watcher?.observe(node);
    }
    window.addEventListener("resize", measure);
    return () => {
      watcher?.disconnect();
      window.removeEventListener("resize", measure);
    };
  });
</script>

<div
  use:portal
  use:dismissable={{ active: true, outside: true, onclose, anchors: () => [trigger()] }}
  class="voice-popover"
  class:compact={isCompact(kind)}
  class:above={frame?.side === "above"}
  {id}
  role="dialog"
  aria-modal="false"
  aria-labelledby={`${id}-title`}
  tabindex="-1"
  data-voice-popover={kind}
  data-testid="voice-popover"
  data-side={frame?.side ?? ""}
  style:left={frame === null ? undefined : `${frame.left}px`}
  style:bottom={frame === null ? undefined : `${frame.bottom}px`}
  style:width={frame === null ? undefined : `${frame.width}px`}
  style:max-height={frame === null ? undefined : `${frame.maxHeight}px`}
  style:visibility={frame === null ? "hidden" : undefined}
>
  <header class="head">
    <h2 id={`${id}-title`}>{title}</h2>
  </header>
  <div class="body">
    {@render children()}
  </div>
</div>

<style>
  .voice-popover {
    position: fixed;
    z-index: calc(var(--z-popover) + 15);
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    min-height: 0;
    overflow: hidden;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-normal);
    box-shadow: var(--rcord-elevation-3);
    font-size: var(--rcord-font-size-sm);
    transform-origin: bottom left;
    animation: voice-popover-in 120ms var(--rcord-ease);
  }
  .voice-popover:focus {
    outline: none;
  }
  .voice-popover:focus-visible {
    box-shadow:
      var(--rcord-elevation-3),
      0 0 0 2px var(--rcord-focus-ring);
  }
  .head {
    display: flex;
    flex: none;
    align-items: center;
    min-height: 36px;
    padding: 10px 12px 6px;
  }
  h2 {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-overflow: ellipsis;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 0 12px 12px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  @keyframes voice-popover-in {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .voice-popover {
      animation: none;
    }
  }
</style>
