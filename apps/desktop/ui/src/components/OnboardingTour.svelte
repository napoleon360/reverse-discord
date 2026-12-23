<script lang="ts">
  import { uiIntent } from "../lib/contextMenu";
  import { displayName } from "../lib/format";
  import { officialBot } from "../lib/officialBot";
  import { tourAfter, tourCards } from "../lib/welcomeTour";
  import type { TourAction } from "../lib/welcomeTour";
  import { completeOnboarding } from "../lib/accountActions";
  import { openDirectMessage } from "../lib/sharedActions";
  import Icon from "./StartIcon.svelte";

  let index = $state(0);
  let closed = $state(false);
  let opening = $state(false);

  const official = $derived($officialBot.user);
  const cards = $derived(tourCards(official === null ? null : displayName(official, official.id)));
  const card = $derived(cards[Math.min(index, cards.length - 1)]);

  function advance(choice: "next" | "skip"): void {
    const next = tourAfter(index, choice, cards.length);
    if (next === null) {
      closed = true;
      completeOnboarding();
      return;
    }
    index = next;
  }

  async function act(kind: TourAction): Promise<void> {
    if (kind === "open-official") {
      if (official === null || opening) {
        return;
      }
      opening = true;
      try {
        await openDirectMessage(official.id);
      } finally {
        opening = false;
      }
      return;
    }
    uiIntent.set({ kind: "account", section: kind });
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      advance("skip");
    }
  }
</script>

{#if !closed && card !== undefined}
  <div
    class="tour"
    role="dialog"
    aria-modal="false"
    aria-labelledby="onboarding-title"
    data-testid="onboarding-tour"
    data-step={index + 1}
    data-card={card.id}
    tabindex="-1"
    onkeydown={onKey}
  >
    <header>
      <img src="/brand/rcord-official.svg" alt="" width="28" height="28" />
      <span class="name">Visite de rcord</span>
      <span class="count" data-testid="onboarding-count">{index + 1} / {cards.length}</span>
    </header>
    <h2 id="onboarding-title" data-testid="onboarding-title">{card.title}</h2>
    <p class="text">{card.body}</p>
    <dl class="fields">
      {#each card.fields as field (field.label)}
        <div>
          <dt>{#if field.command}<code>{field.label}</code>{:else}{field.label}{/if}</dt>
          <dd>{field.value}</dd>
        </div>
      {/each}
    </dl>
    {#if card.actions.length > 0}
      <div class="shortcuts">
        {#each card.actions as action (action.kind)}
          <button
            type="button"
            class="shortcut"
            data-testid={`onboarding-action-${action.kind}`}
            disabled={action.kind === "open-official" && opening}
            onclick={() => void act(action.kind)}
          >
            <Icon name={action.kind === "open-official" ? "message" : "settings"} size={14} />{action.label}
          </button>
        {/each}
      </div>
    {/if}
    <footer>
      <p class="visibility"><Icon name="eye-off" size={12} />Visible uniquement par vous</p>
      <div class="steps">
        <button type="button" class="skip" data-testid="onboarding-skip" onclick={() => advance("skip")}>Passer</button>
        <button type="button" class="next" data-testid="onboarding-next" onclick={() => advance("next")}>
          {index + 1 === cards.length ? "Terminer" : "Suivant"}
        </button>
      </div>
    </footer>
  </div>
{/if}

<style>
  .tour {
    position: fixed;
    right: 20px;
    bottom: 96px;
    z-index: calc(var(--z-modal) + 10);
    box-sizing: border-box;
    width: min(380px, calc(100vw - 32px));
    max-height: calc(100dvh - 112px);
    padding: 14px 16px;
    overflow-y: auto;
    border: 1px solid var(--rcord-border-muted);
    border-left: 3px solid var(--rcord-accent);
    border-radius: 8px;
    background-color: var(--rcord-surface-raised, var(--bg-secondary));
    box-shadow: var(--rcord-shadow-lg, 0 12px 32px rgba(0, 0, 0, 0.45));
    color: var(--rcord-text-normal);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  header img {
    flex: none;
    border-radius: 6px;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
    margin-left: auto;
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  h2 {
    margin: 10px 0 4px;
    font-size: 1rem;
    overflow-wrap: anywhere;
  }
  .text {
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: 0.875rem;
    line-height: 1.4;
  }
  code {
    padding: 0 4px;
    border-radius: 4px;
    background-color: var(--rcord-bg-tertiary);
    color: var(--rcord-text-strong, var(--rcord-text-normal));
    font-family: var(--rcord-font-mono);
    font-size: 0.75rem;
    text-transform: none;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 8px 12px;
    margin: 10px 0 0;
  }
  .fields > div {
    min-width: 0;
  }
  dt {
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  dd {
    margin: 2px 0 0;
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 0;
    border-radius: 4px;
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  button:disabled {
    cursor: progress;
    opacity: 0.6;
  }
  button:focus-visible {
    outline: 2px solid var(--rcord-focus-ring, var(--rcord-accent));
    outline-offset: 2px;
  }
  .shortcuts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  .shortcut {
    background-color: var(--rcord-bg-modifier-hover, var(--rcord-bg-tertiary));
    color: var(--rcord-text-normal);
  }
  .shortcut:hover:not(:disabled) {
    background-color: var(--rcord-bg-modifier-active, var(--rcord-bg-tertiary));
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 12px;
  }
  .visibility {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
  }
  .steps {
    display: flex;
    flex: none;
    gap: 6px;
  }
  .skip {
    background: none;
    color: var(--rcord-text-muted);
  }
  .skip:hover {
    color: var(--rcord-text-normal);
  }
  .next {
    background-color: var(--rcord-accent);
    color: var(--rcord-text-on-accent);
  }
  @media (max-width: 767px) {
    .tour {
      top: calc(env(safe-area-inset-top, 0px) + 64px);
      right: 16px;
      bottom: auto;
      left: 16px;
      width: auto;
      max-width: none;
      max-height: calc(100dvh - 220px);
    }
    button {
      min-height: 44px;
    }
    .visibility {
      display: none;
    }
    .steps {
      flex: 1;
      justify-content: flex-end;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    button {
      transition: none;
    }
  }
</style>
