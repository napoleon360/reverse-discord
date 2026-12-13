<script lang="ts">
  import type { Snippet } from "svelte";
  import { RULE_STEPS } from "../../../lib/games/lobbyKit";
  import type { LobbyGame } from "../../../lib/games/lobbyKit";
  import type { IconName } from "../../../lib/icons";
  import GameIcon from "../../GameIcon.svelte";
  import Icon from "../../Icon.svelte";

  type Badge = { icon: IconName; text: string; testid?: string };

  type Props = {
    game: LobbyGame;
    title: string;
    subtitle: string;
    badges: readonly Badge[];
    testid: string;
    compact: boolean;
    startable: boolean;
    recap: string;
    notice?: string;
    settingsTitle?: string;
    salonTitle?: string;
    tools?: Snippet;
    presets?: Snippet;
    settings: Snippet;
    salon: Snippet;
    extra?: Snippet;
    extraTitle?: string;
    extraIcon?: IconName;
    actions: Snippet;
  };

  let {
    game,
    title,
    subtitle,
    badges,
    testid,
    compact,
    startable,
    recap,
    notice,
    settingsTitle = "Préréglages et options",
    salonTitle = "Salon",
    tools,
    presets,
    settings,
    salon,
    extra,
    extraTitle = "",
    extraIcon = "grid",
    actions,
  }: Props = $props();

  const uid = $props.id();
  const titleId = `${uid}-title`;
  const rulesId = `${uid}-rules`;
  const steps = $derived(RULE_STEPS[game]);

  let rulesOpen = $state(false);
</script>

<section class="lobby" class:compact aria-labelledby={titleId} data-testid={testid} data-startable={startable} data-game={game}>
  <div class="hero">
    <span class="emblem" aria-hidden="true"><GameIcon name={game} size={compact ? 28 : 36} /></span>
    <div class="intro">
      <h3 id={titleId}>{title}</h3>
      <p class="subtitle">{subtitle}</p>
      {#if badges.length > 0}
        <ul class="badges" aria-label="En bref">
          {#each badges as badge (badge.text)}
            <li class="badge" data-testid={badge.testid}><Icon name={badge.icon} size={12} />{badge.text}</li>
          {/each}
        </ul>
      {/if}
    </div>
    {#if tools}
      <div class="tools">{@render tools()}</div>
    {/if}
  </div>

  <div class="cards">
    <section class="card settings" aria-labelledby={`${uid}-settings`} data-testid={`${testid}-settings`}>
      <h4 id={`${uid}-settings`}><Icon name="sliders" size={14} />{settingsTitle}</h4>
      {#if presets}
        {@render presets()}
      {/if}
      {@render settings()}
    </section>

    <section class="card salon" aria-labelledby={`${uid}-salon`} data-testid={`${testid}-salon`}>
      <h4 id={`${uid}-salon`}><Icon name="users" size={14} />{salonTitle}</h4>
      {@render salon()}
      <div class="rules">
        <button
          type="button"
          class="rules-toggle"
          aria-expanded={rulesOpen}
          aria-controls={rulesId}
          data-testid={`${testid}-rules-toggle`}
          onclick={() => (rulesOpen = !rulesOpen)}
        >
          <Icon name="help" size={14} />
          <span>Les règles en trois étapes</span>
          <span class="caret" aria-hidden="true"><Icon name="chevron-down" size={14} /></span>
        </button>
        <ol id={rulesId} class="steps" hidden={!rulesOpen} data-testid={`${testid}-rules`}>
          {#each steps as step, index (step.title)}
            <li class="step" style:--i={index}>
              <span class="step-icon" aria-hidden="true"><Icon name={step.icon} size={16} /></span>
              <span class="step-text">
                <strong><span class="step-number">{index + 1}.</span> {step.title}</strong>
                <span>{step.text}</span>
              </span>
            </li>
          {/each}
        </ol>
      </div>
    </section>

    {#if extra}
      <section class="card wide" aria-labelledby={`${uid}-extra`} data-testid={`${testid}-extra`}>
        <h4 id={`${uid}-extra`}><Icon name={extraIcon} size={14} />{extraTitle}</h4>
        {@render extra()}
      </section>
    {/if}
  </div>

  <div class="dock" data-testid={`${testid}-dock`}>
    <div class="summary">
      <p class="recap" data-testid={`${testid}-recap`}>{recap}</p>
      {#if notice}
        <p class="notice" data-testid={`${testid}-notice`}><Icon name="info" size={12} />{notice}</p>
      {/if}
    </div>
    <div class="actions">
      {@render actions()}
    </div>
  </div>
</section>

<style>
  .lobby {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    container-name: lobby;
    container-type: inline-size;
  }
  .hero {
    display: flex;
    flex: none;
    align-items: center;
    gap: 16px;
    margin: 16px 16px 0;
    padding: 16px 20px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-main);
    background-image: linear-gradient(120deg, var(--rcord-bg-accent-soft), var(--rcord-bg-accent-faint) 45%, transparent 75%);
    animation: lobby-rise var(--rcord-motion-slow) var(--rcord-ease) both;
  }
  .compact .hero {
    gap: 12px;
    margin: 8px 8px 0;
    padding: 10px 12px;
  }
  .emblem {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 64px;
    height: 64px;
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-accent);
    background-image: var(--rcord-accent-gradient);
    color: var(--rcord-text-on-accent);
    box-shadow: var(--rcord-glow-brand);
  }
  .compact .emblem {
    width: 44px;
    height: 44px;
    border-radius: var(--rcord-radius-md);
  }
  .tools {
    display: flex;
    flex: none;
    align-self: flex-start;
    gap: 4px;
    margin-left: auto;
  }
  .intro {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xl);
    font-weight: var(--rcord-font-weight-bold);
    line-height: var(--rcord-line-height-tight);
    letter-spacing: -0.01em;
  }
  .compact h3 {
    font-size: var(--rcord-font-size-lg);
  }
  .subtitle {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    line-height: var(--rcord-line-height-normal);
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
  }
  .cards {
    display: grid;
    flex: none;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
    padding: 12px 16px 16px;
  }
  .compact .cards {
    gap: 8px;
    padding: 8px;
  }
  @container lobby (min-width: 760px) {
    .cards {
      grid-template-columns: minmax(0, 1.3fr) minmax(280px, 1fr);
      align-items: start;
    }
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
    padding: 16px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-main);
    box-shadow: var(--rcord-elevation-1);
    animation: lobby-rise var(--rcord-motion-slow) var(--rcord-ease) both;
    animation-delay: 60ms;
  }
  .card.salon {
    animation-delay: 120ms;
  }
  .card.wide {
    grid-column: 1 / -1;
    animation-delay: 180ms;
  }
  .compact .card {
    gap: 10px;
    padding: 12px;
  }
  h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .rules {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .rules-toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    align-self: flex-start;
    min-height: 32px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-strong);
    font: inherit;
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
  }
  .rules-toggle:hover {
    background-color: var(--rcord-state-hover);
  }
  .rules-toggle:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .caret {
    display: inline-flex;
    color: var(--rcord-text-muted);
    transition: transform var(--rcord-motion-slow) var(--rcord-ease);
  }
  .rules-toggle[aria-expanded="true"] .caret {
    transform: rotate(180deg);
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .steps[hidden] {
    display: none;
  }
  .step {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-faint);
    animation: lobby-rise var(--rcord-motion-slow) var(--rcord-ease) both;
    animation-delay: calc(var(--i) * 50ms);
  }
  .step-icon {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-accent);
  }
  .step-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    line-height: var(--rcord-line-height-normal);
  }
  .step-text strong {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .step-number {
    color: var(--rcord-text-accent);
    font-variant-numeric: tabular-nums;
  }
  .dock {
    position: sticky;
    bottom: 0;
    z-index: 1;
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
    margin-top: auto;
    padding: 10px 16px;
    border-top: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-raised);
    box-shadow: var(--rcord-shadow-sm);
  }
  .compact .dock {
    padding: 8px;
  }
  .summary {
    display: flex;
    flex: 1 1 240px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .notice {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .recap {
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-medium);
    font-variant-numeric: tabular-nums;
  }
  .actions {
    display: flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    min-width: 0;
  }
  .compact .subtitle,
  .compact .badges,
  .compact .card.settings,
  .compact .card.wide,
  .compact .rules {
    display: none;
  }
  @keyframes lobby-rise {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  @media (max-width: 767px) {
    .hero {
      margin: 8px 8px 0;
      padding: 12px;
    }
    .cards {
      padding: 8px;
    }
    .dock {
      padding: 8px;
    }
    .rules-toggle {
      min-height: 44px;
    }
    .actions {
      flex: 1 1 100%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .hero,
    .card,
    .step {
      animation: none;
    }
    .caret {
      transition: none;
    }
  }
</style>
