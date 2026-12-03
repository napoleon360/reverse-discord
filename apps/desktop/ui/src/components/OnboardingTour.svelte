<script lang="ts">
  import { ECHO_NAME, ONBOARDING_STEPS, echoSegments, onboardingAfter } from "../lib/companion";
  import { runAction } from "../lib/echoRun";
  import { completeOnboarding } from "../lib/store";
  import Icon from "./Icon.svelte";

  let index = $state(0);
  let closed = $state(false);
  const step = $derived(ONBOARDING_STEPS[index]);

  function advance(choice: "next" | "skip"): void {
    const next = onboardingAfter(index, choice);
    if (next === null) {
      closed = true;
      completeOnboarding();
      return;
    }
    index = next;
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      advance("skip");
    }
  }
</script>

{#if !closed && step !== undefined}
  <div
    class="tour"
    role="dialog"
    aria-modal="false"
    aria-label={`Visite guidée d'${ECHO_NAME}, étape ${index + 1} sur ${ONBOARDING_STEPS.length}`}
    data-testid="onboarding-tour"
    data-step={index + 1}
    tabindex="-1"
    onkeydown={onKey}
  >
    <header>
      <img src="/brand/echo.svg" alt="" width="32" height="32" />
      <span class="name">{ECHO_NAME}</span>
      <span class="companion">COMPAGNON</span>
      <span class="count" data-testid="onboarding-count">{index + 1} / {ONBOARDING_STEPS.length}</span>
    </header>
    <h2 data-testid="onboarding-title">{step.title}</h2>
    <p class="text">
      {#each echoSegments(step.body) as segment, part (part)}{#if segment.kind === "bold"}<strong>{segment.text}</strong>{:else if segment.kind === "code"}<code>{segment.text}</code>{:else}{segment.text}{/if}{/each}
    </p>
    <dl class="fields">
      {#each step.fields as field (field.label)}
        <div><dt>{field.label}</dt><dd>{field.value}</dd></div>
      {/each}
    </dl>
    <button type="button" class="shortcut" data-testid="onboarding-shortcut" onclick={() => runAction(step.action.kind)}>
      <Icon name="external" size={14} />{step.action.label}
    </button>
    <footer>
      <p class="visibility"><Icon name="eye-off" size={12} />Visible uniquement par vous</p>
      <div class="steps">
        <button type="button" class="skip" data-testid="onboarding-skip" onclick={() => advance("skip")}>Passer</button>
        <button type="button" class="next" data-testid="onboarding-next" onclick={() => advance("next")}>
          {index + 1 === ONBOARDING_STEPS.length ? "Terminer" : "Suivant"}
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
    z-index: 40;
    box-sizing: border-box;
    width: min(380px, calc(100vw - 32px));
    max-height: calc(100dvh - 112px);
    padding: 14px 16px;
    overflow-y: auto;
    border: 1px solid color-mix(in srgb, var(--rcord-text-link, #38bdf8) 40%, transparent);
    border-left: 3px solid var(--rcord-text-link, #38bdf8);
    border-radius: var(--rcord-radius-lg, 12px);
    background-color: var(--rcord-surface-raised, var(--bg-secondary));
    box-shadow: var(--rcord-shadow-lg, 0 12px 32px rgba(0, 0, 0, 0.45));
    color: var(--rcord-text-normal, var(--text-normal));
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  header img {
    border-radius: 50%;
  }
  .name {
    font-weight: var(--rcord-font-weight-semibold, 600);
  }
  .companion {
    padding: 0 6px;
    border-radius: var(--rcord-radius-xs, 4px);
    background-image: linear-gradient(135deg, #0ea5e9, #10b981);
    color: #fff;
    font-size: 0.625rem;
    font-weight: 800;
    letter-spacing: 0.06em;
  }
  .count {
    margin-left: auto;
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  h2 {
    margin: 10px 0 4px;
    font-size: 1rem;
  }
  .text {
    margin: 0;
  }
  code {
    padding: 0 4px;
    border-radius: 4px;
    background-color: var(--rcord-bg-tertiary, rgba(0, 0, 0, 0.3));
    font-family: var(--rcord-font-mono, monospace);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 6px 12px;
    margin: 10px 0 0;
  }
  dt {
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.6875rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  dd {
    margin: 2px 0 0;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    font-weight: 600;
    cursor: pointer;
  }
  .shortcut {
    margin-top: 12px;
    background-color: var(--rcord-bg-accent-soft, rgba(99, 102, 241, 0.22));
    color: var(--rcord-text-normal, var(--text-normal));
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
    margin: 0;
    color: var(--rcord-text-faint, var(--text-muted));
    font-size: 0.75rem;
  }
  .steps {
    display: flex;
    gap: 6px;
  }
  .skip {
    background: none;
    color: var(--rcord-text-muted, var(--text-muted));
  }
  .next {
    background-color: var(--rcord-accent);
    color: var(--text-on-accent);
  }
  @media (max-width: 767px) {
    .tour {
      right: 16px;
      bottom: 88px;
      left: 16px;
      width: auto;
      max-width: none;
    }
    button {
      min-height: 44px;
    }
  }
</style>
