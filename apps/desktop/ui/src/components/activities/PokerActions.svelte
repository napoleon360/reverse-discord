<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { trapDepth } from "../../lib/a11y";
  import type { Legal, PokerHand, PokerSeat } from "../../lib/games/pokerView";
  import {
    aggressiveLabel,
    aggressivePayload,
    amountProblem,
    chips,
    clampAmount,
    nudge,
    pokerKey,
    presets,
    sizingFor,
  } from "../../lib/games/pokerView";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = {
    hand: PokerHand | null;
    legal: Legal | null;
    myTurn: boolean;
    mine: PokerSeat | null;
    muck: boolean | null;
    seconds: number | null;
    waiting: string;
    compact: boolean;
    online: boolean;
    send: (payload: Record<string, unknown>) => boolean;
  };

  let { hand, legal, myTurn, mine, muck, seconds, waiting, compact, online, send }: Props = $props();

  let amount = $state(0);
  let typed = $state("");
  let problem = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);
  let allInButton = $state<HTMLButtonElement | null>(null);
  let mainButton = $state<HTMLButtonElement | null>(null);
  let decisionKey = "";

  const sizing = $derived(myTurn && hand !== null && legal !== null ? sizingFor(hand, legal) : null);
  const presetList = $derived(sizing === null ? [] : presets(sizing));
  const callAll = $derived(legal?.call !== null && legal?.call !== undefined && mine !== null && legal.call >= mine.stack);
  const showDown = $derived(
    hand?.stage === "payout" &&
      mine !== null &&
      mine.inHand &&
      !mine.folded &&
      hand.result !== null &&
      !hand.result.shown.some((entry) => entry.seat === mine.seat),
  );
  const inHand = $derived(mine !== null && mine.inHand && !mine.folded && hand?.stage !== "payout");
  const hint = $derived(compact ? "F · C · R · A · flèches · Entrée" : "F se coucher · C parole ou suivre · R régler la mise · A tapis · flèches ajuster · Entrée valider");

  function setAmount(value: number): void {
    if (sizing === null) {
      return;
    }
    amount = clampAmount(value, sizing);
    typed = String(amount);
    problem = null;
  }

  function act(payload: Record<string, unknown>): void {
    if (!online) {
      return;
    }
    problem = null;
    send(payload);
  }

  function fold(): void {
    act({ type: "act", kind: "fold" });
  }

  function passive(): void {
    if (legal?.check) {
      act({ type: "act", kind: "check" });
    } else if (legal?.call !== null && legal?.call !== undefined) {
      act({ type: "act", kind: "call" });
    }
  }

  function aggressive(): void {
    if (sizing === null || legal === null) {
      return;
    }
    const issue = amountProblem(typed, sizing);
    if (issue !== null) {
      problem = issue;
      field?.focus();
      return;
    }
    act({ ...aggressivePayload(sizing, Number(typed.replace(/[\s ]/g, "")), legal) });
  }

  function allIn(): void {
    if (legal?.allIn !== null && legal?.allIn !== undefined) {
      act({ type: "act", kind: "all_in" });
    }
  }

  function onTyped(event: Event & { currentTarget: HTMLInputElement }): void {
    typed = event.currentTarget.value;
    const value = Number(typed.replace(/[\s ]/g, ""));
    if (sizing !== null && amountProblem(typed, sizing) === null) {
      amount = value;
      problem = null;
    }
  }

  function onSlide(event: Event & { currentTarget: HTMLInputElement }): void {
    setAmount(Number(event.currentTarget.value));
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    aggressive();
  }

  function onKey(event: KeyboardEvent): void {
    if (!myTurn || legal === null || trapDepth() > 0 || event.ctrlKey || event.metaKey || event.altKey || event.repeat || event.defaultPrevented) {
      return;
    }
    const target = event.target instanceof HTMLElement ? event.target : null;
    if (target !== null && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))) {
      return;
    }
    const intent = pokerKey(event.key);
    if (intent === null || (intent === "confirm" && target?.tagName === "BUTTON")) {
      return;
    }
    event.preventDefault();
    if (intent === "fold") {
      fold();
    } else if (intent === "passive") {
      passive();
    } else if (intent === "aggressive") {
      if (sizing !== null) {
        field?.focus();
        field?.select();
      } else {
        allInButton?.focus();
      }
    } else if (intent === "all_in") {
      if (sizing !== null) {
        setAmount(sizing.max);
        void tick().then(() => mainButton?.focus());
      } else {
        allInButton?.focus();
      }
    } else if ((intent === "up" || intent === "down") && sizing !== null && hand !== null) {
      setAmount(nudge(amount, intent === "up" ? 1 : -1, hand.bigBlind, sizing));
    } else if (intent === "confirm" && sizing !== null) {
      aggressive();
    }
  }

  $effect(() => {
    const key = myTurn && hand !== null ? `${hand.number}:${hand.street}:${hand.current}:${hand.log.length}` : "";
    untrack(() => {
      if (key !== decisionKey) {
        decisionKey = key;
        problem = null;
        if (sizing !== null) {
          amount = sizing.min;
          typed = String(sizing.min);
        }
      }
    });
  });

  onMount(() => {
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

<section class="actions" class:compact aria-label="Vos actions" data-testid="poker-actions" data-turn={myTurn}>
  {#if myTurn && legal !== null && hand !== null}
    <div class="decision">
      <p class="prompt" data-testid="poker-prompt">
        <strong>À vous de jouer</strong>
        <span>{legal.call !== null ? `${chips(legal.call)} à suivre` : "Parole possible"}</span>
        {#if seconds !== null}
          <span class="clock" class:low={seconds <= 5} data-testid="poker-clock">{seconds} s</span>
        {/if}
      </p>

      {#if sizing !== null}
        <form class="sizing" novalidate onsubmit={onSubmit} data-testid="poker-sizing">
          <div class="presets" role="group" aria-label="Montants préréglés">
            {#each presetList as preset (preset.key)}
              <button
                type="button"
                class="button-quiet ui-compact"
                aria-pressed={amount === preset.to}
                disabled={!online}
                data-testid={`poker-preset-${preset.key}`}
                onclick={() => setAmount(preset.to)}
              >
                {preset.label}
              </button>
            {/each}
          </div>
          <div class="amount">
            <input
              class="slider rcord-range"
              type="range"
              style:--fill={`${sizing.max > sizing.min ? Math.round(((amount - sizing.min) / (sizing.max - sizing.min)) * 100) : 100}%`}
              min={sizing.min}
              max={sizing.max}
              step="1"
              value={amount}
              aria-label={sizing.kind === "bet" ? "Montant de la mise" : "Montant de la relance"}
              aria-valuetext={`${chips(amount)} jetons`}
              disabled={!online}
              data-testid="poker-slider"
              oninput={onSlide}
            />
            <label class="sr-only" for="poker-amount">{sizing.kind === "bet" ? "Mise exacte" : "Relance exacte, montant total"}</label>
            <input
              bind:this={field}
              id="poker-amount"
              class="ui-field exact"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              value={typed}
              aria-invalid={problem !== null}
              aria-describedby="poker-amount-range"
              disabled={!online}
              data-testid="poker-amount"
              oninput={onTyped}
            />
            <span id="poker-amount-range" class="range">{chips(sizing.min)} à {chips(sizing.max)}</span>
          </div>
        </form>
      {/if}

      <div class="buttons">
        <button type="button" class="button-danger" aria-keyshortcuts="F" disabled={!online} data-testid="poker-fold" onclick={fold}>
          Se coucher <kbd class="ui-kbd" aria-hidden="true">F</kbd>
        </button>
        {#if legal.check}
          <button type="button" class="button-secondary" aria-keyshortcuts="C" disabled={!online} data-testid="poker-check" onclick={passive}>
            Parole <kbd class="ui-kbd" aria-hidden="true">C</kbd>
          </button>
        {:else if legal.call !== null}
          <button type="button" class="button-secondary" aria-keyshortcuts="C" disabled={!online} data-testid="poker-call" onclick={passive}>
            Suivre {chips(legal.call)}{callAll ? " (tapis)" : ""} <kbd class="ui-kbd" aria-hidden="true">C</kbd>
          </button>
        {/if}
        {#if sizing !== null}
          <button
            bind:this={mainButton}
            type="button"
            class="button-primary"
            aria-keyshortcuts="R Enter"
            disabled={!online}
            data-testid="poker-raise"
            data-kind={sizing.kind}
            onclick={aggressive}
          >
            {aggressiveLabel(sizing, amount)} <kbd class="ui-kbd" aria-hidden="true">R</kbd>
          </button>
        {:else if legal.allIn !== null && !callAll}
          <button bind:this={allInButton} type="button" class="button-primary" aria-keyshortcuts="A" disabled={!online} data-testid="poker-all-in" onclick={allIn}>
            Tapis {chips(legal.allIn)} <kbd class="ui-kbd" aria-hidden="true">A</kbd>
          </button>
        {/if}
      </div>
      {#if problem !== null}
        <p class="problem" role="alert" data-testid="poker-amount-problem">{problem}</p>
      {/if}
    </div>
  {:else}
    <p class="waiting" role="status" data-testid="poker-waiting">
      <span>{waiting}</span>
      {#if seconds !== null}
        <span class="clock">{seconds} s</span>
      {/if}
    </p>
  {/if}

  {#if showDown}
    <button type="button" class="button-secondary ui-compact show" disabled={!online} data-testid="poker-show" onclick={() => act({ type: "show" })}>
      Montrer mes cartes
    </button>
  {/if}
  {#if (myTurn && legal !== null) || (inHand && muck !== null)}
    <div class="foot">
      {#if myTurn && legal !== null}
        <p class="ui-hint keys">{hint}</p>
      {/if}
      {#if inHand && muck !== null}
        <span class="muck" title="À l'abattage, une main battue est jetée sans être montrée. Désactivez pour toujours la montrer.">
          <RcordSwitch bare checked={muck} label="Cacher ma main si elle perd" testid="poker-muck" disabled={!online} onchange={(value) => act({ type: "muck", value })} />
          <span aria-hidden="true">Cacher ma main si elle perd</span>
        </span>
      {/if}
    </div>
  {/if}
</section>

<style>
  .actions {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    min-width: 0;
    padding: 10px 12px;
    border-top: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-main);
  }
  .actions.compact {
    padding: 6px 8px;
  }
  .decision {
    display: flex;
    flex: 1 1 100%;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    min-width: 0;
  }
  .prompt,
  .waiting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .prompt strong {
    color: var(--rcord-text-strong);
  }
  .waiting {
    flex: 1 1 auto;
    color: var(--rcord-text-muted);
  }
  .clock {
    min-width: 4ch;
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .clock.low {
    color: var(--rcord-text-danger);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .sizing {
    display: flex;
    flex: 1 1 360px;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    min-width: 0;
    margin: 0;
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .presets button[aria-pressed="true"] {
    border-color: var(--rcord-accent);
    color: var(--rcord-text-strong);
  }
  .amount {
    display: flex;
    flex: 1 1 220px;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .slider {
    flex: 1 1 auto;
    min-width: 80px;
  }
  .exact {
    width: 9ch;
    flex: none;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .range {
    flex: none;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .buttons {
    display: flex;
    flex: 1 1 100%;
    flex-wrap: wrap;
    gap: 6px;
  }
  .buttons button {
    display: inline-flex;
    flex: 1 1 140px;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 40px;
    font-variant-numeric: tabular-nums;
  }
  .compact .buttons button {
    flex-basis: 96px;
    min-height: 44px;
  }
  .compact .ui-kbd,
  .compact .range {
    display: none;
  }
  .problem {
    flex: 1 1 100%;
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-sm);
  }
  .foot {
    display: flex;
    flex: 1 1 100%;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 12px;
    min-width: 0;
  }
  .keys {
    flex: 1 1 auto;
    min-width: 0;
    margin: 0;
  }
  .muck {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .show {
    flex: none;
  }
</style>
