<script lang="ts">
  import type { IconName } from "../../lib/icons";
  import type { JournalEntry, PokerHand, PokerPrefs, TrackStatus, TrackerView } from "../../lib/games/pokerView";
  import {
    HAND_RANKINGS,
    ODD_CHIP_RULE,
    VIRTUAL_CHIPS,
    actLabel,
    cardText,
    cardsFrom,
    chips,
    potName,
    streetName,
  } from "../../lib/games/pokerView";
  import GameIcon from "../GameIcon.svelte";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import PokerCard from "./PokerCard.svelte";

  type Tab = "history" | "hands" | "rules";

  type Props = {
    hand: PokerHand | null;
    journal: JournalEntry[];
    nameOf: (seat: number) => string;
    prefs: PokerPrefs;
    turnSeconds: number;
    compact: boolean;
    tracker: boolean;
    tracking: TrackerView;
    onprefs: (patch: Partial<PokerPrefs>) => void;
    onexport: () => void;
    ontracker: (value: boolean) => void;
    onretry: () => void;
  };

  const STATUS: Record<TrackStatus, { label: string; icon: IconName }> = {
    current: { label: "Actuelle", icon: "star" },
    beaten: { label: "Déjà dépassée", icon: "check" },
    possible: { label: "Possible", icon: "sparkle" },
    impossible: { label: "Impossible", icon: "ban" },
  };

  let { hand, journal, nameOf, prefs, turnSeconds, compact, tracker, tracking, onprefs, onexport, ontracker, onretry }: Props = $props();

  let tab = $state<Tab>("history");

  const handsTab = $derived(prefs.memo || tracker);
  const shown = $derived<Tab>(tab === "hands" && !handsTab ? "history" : tab);

  const recent = $derived([...journal].reverse());
  const live = $derived(hand === null || hand.stage === "payout" ? [] : hand.log.filter((entry) => entry.act !== "small_blind" && entry.act !== "big_blind"));
  const examples = HAND_RANKINGS.map((entry) => ({ ...entry, cards: cardsFrom(entry.example) }));

  function headline(entry: JournalEntry): string {
    const winners = new Map<number, number>();
    for (const pot of entry.pots) {
      for (const winner of pot.winners) {
        winners.set(winner.seat, (winners.get(winner.seat) ?? 0) + winner.amount);
      }
    }
    const best = [...winners.entries()].sort((left, right) => right[1] - left[1])[0];
    if (best === undefined) {
      return "Main sans gagnant";
    }
    const label = entry.players.find((player) => player.seat === best[0])?.label ?? null;
    const how = label !== null ? ` · ${label}` : entry.uncontested ? " · sans abattage" : "";
    return `${nameOf(best[0])} remporte ${chips(best[1])}${how}`;
  }

  function delta(start: number, end: number): string {
    const value = end - start;
    return value > 0 ? `+${chips(value)}` : value < 0 ? `−${chips(-value)}` : "±0";
  }
</script>

<aside class="side" class:compact aria-label="Historique et aide" data-testid="poker-side">
  <div class="ui-tabs tabs" role="tablist" aria-label="Panneau de la table">
    <button
      type="button"
      class="ui-tab"
      role="tab"
      id="poker-tab-history"
      aria-selected={shown === "history"}
      aria-controls="poker-panel"
      data-testid="poker-tab-history"
      onclick={() => (tab = "history")}
    >
      Historique
    </button>
    {#if handsTab}
      <button
        type="button"
        class="ui-tab"
        role="tab"
        id="poker-tab-hands"
        aria-selected={shown === "hands"}
        aria-controls="poker-panel"
        data-testid="poker-tab-hands"
        onclick={() => (tab = "hands")}
      >
        Mains
      </button>
    {/if}
    <button
      type="button"
      class="ui-tab"
      role="tab"
      id="poker-tab-rules"
      aria-selected={shown === "rules"}
      aria-controls="poker-panel"
      data-testid="poker-tab-rules"
      onclick={() => (tab = "rules")}
    >
      Règles
    </button>
  </div>

  <div class="panel" id="poker-panel" role="tabpanel" aria-labelledby={`poker-tab-${shown}`} tabindex="0">
    {#if shown === "history"}
      {#if hand !== null && live.length > 0}
        <h4>Main n° {hand.number} en cours</h4>
        <ol class="log" data-testid="poker-live-log">
          {#each live.slice(-12) as entry, index (index)}
            <li>
              <span class="street">{streetName(entry.street)}</span>
              <span class="what">{nameOf(entry.seat)} {actLabel(entry)}{entry.auto ? " (auto)" : ""}</span>
            </li>
          {/each}
        </ol>
      {/if}
      <div class="head">
        <h4>Mains jouées</h4>
        {#if prefs.exportHistory && journal.length > 0}
          <button type="button" class="button-quiet ui-compact" data-testid="poker-export" onclick={onexport}>
            <Icon name="download" size={14} /> Exporter (.txt)
          </button>
        {/if}
      </div>
      {#if recent.length === 0}
        <p class="ui-hint" data-testid="poker-history-empty">Aucune main terminée pour l'instant.</p>
      {:else}
        <ol class="hands" data-testid="poker-history">
          {#each recent as entry (entry.number)}
            <li>
              <details>
                <summary>
                  <span class="number">N° {entry.number}</span>
                  <span class="what">{headline(entry)}</span>
                </summary>
                <div class="detail">
                  {#if entry.board.length > 0}
                    <p class="board">Tableau : <span class="mono">{entry.board.map(cardText).join(" ")}</span></p>
                  {/if}
                  <ul class="players">
                    {#each entry.players as player (player.seat)}
                      <li>
                        <span class="name">{nameOf(player.seat)}</span>
                        {#if player.cards !== null && player.cards.length > 0}
                          <span class="mono">{player.cards.map(cardText).join(" ")}</span>
                        {/if}
                        {#if player.cards !== null && player.label !== null}
                          <span class="label">{player.label}</span>
                        {/if}
                        <span class="delta" class:up={player.end > player.start} class:down={player.end < player.start}>{delta(player.start, player.end)}</span>
                      </li>
                    {/each}
                  </ul>
                  <ul class="pots">
                    {#each entry.pots as pot, index (index)}
                      <li>
                        {potName(index, entry.pots.length)} {chips(pot.amount)} :
                        {pot.winners.map((winner) => `${nameOf(winner.seat)} ${chips(winner.amount)}`).join(", ")}
                      </li>
                    {/each}
                  </ul>
                </div>
              </details>
            </li>
          {/each}
        </ol>
      {/if}
    {:else if shown === "hands"}
      <div class="tracker-switch">
        <RcordSwitch
          checked={tracker}
          label="Suivi en direct de ma main"
          hint="Calculé sur cet appareil avec vos deux cartes et le tableau visible, jamais avec les cartes adverses."
          testid="poker-tracker-toggle"
          onchange={ontracker}
        />
      </div>
      {#if tracking.state === "live"}
        <div class="tracker-head" data-testid="poker-tracker-status" data-key={tracking.key}>
          <p class="tracker-label" aria-live="polite">Votre main : <strong data-testid="poker-tracker-label">{tracking.label}</strong></p>
          <p class="ui-hint">{tracking.summary}</p>
        </div>
      {:else if tracking.state === "neutral"}
        <p class="tracker-note" role="status" data-testid="poker-tracker-waiting"><Icon name="hourglass" size={14} /> {tracking.note}</p>
      {:else if tracking.state === "loading"}
        <p class="tracker-note" role="status" data-testid="poker-tracker-loading">{tracking.note}</p>
      {:else if tracking.state === "error"}
        <div class="tracker-note error" role="alert" data-testid="poker-tracker-error">
          <span><Icon name="alert" size={14} /> {tracking.note}</span>
          <button type="button" class="button-quiet ui-compact" onclick={onretry}>Réessayer</button>
        </div>
      {/if}
      <h4>
        {tracking.state !== "live"
          ? "Classement des mains, de la plus forte à la plus faible"
          : tracking.preflop
            ? "Ce que vos deux cartes rendent accessible"
            : "Chances de finir sur chaque combinaison"}
      </h4>
      <ol class="memo" class:tracked={tracking.state === "live"} data-testid="poker-memo" data-tracking={tracking.state}>
        {#each examples as entry, index (entry.category)}
          {@const row = tracking.state === "live" ? (tracking.rows[entry.category] ?? null) : null}
          <li class={row === null ? "" : row.status} data-testid="poker-memo-row" data-category={entry.category} data-status={row?.status ?? "static"}>
            <span class="rank">{index + 1}</span>
            <span class="memo-text">
              <span class="memo-name">
                {entry.name}
                {#if row !== null && row.status === "current"}
                  {#key tracking.key}
                    <span class="now" data-testid="poker-tracker-current"><Icon name={STATUS.current.icon} size={10} />{STATUS.current.label}</span>
                  {/key}
                {/if}
              </span>
              {#if row === null}
                <span class="ui-hint">{entry.detail}</span>
              {:else}
                <span class="verdict" data-testid="poker-tracker-verdict">
                  {#if row.status !== "current"}
                    <span class="status"><Icon name={STATUS[row.status].icon} size={12} />{STATUS[row.status].label}</span>
                  {/if}
                  {#if row.detail !== ""}
                    <span class="chance" data-testid="poker-tracker-chance">{row.detail}</span>
                  {/if}
                </span>
                {#if row.outs !== ""}
                  <span class="outs" data-testid="poker-tracker-outs">Cartes utiles : {row.outs}</span>
                {/if}
              {/if}
            </span>
            <span class="mini" aria-hidden="true">
              {#each entry.cards as card (card.code)}
                <PokerCard {card} size="xs" fourColor={prefs.fourColor} decorative />
              {/each}
            </span>
          </li>
        {/each}
      </ol>
      <p class="ui-hint">
        {tracking.state === "live"
          ? "Pourcentages exacts sur toutes les cartes encore inconnues de vous : les cartes adverses ne sont jamais utilisées."
          : "Le meilleur ensemble de 5 cartes parmi vos 2 cartes et les 5 du tableau compte. À combinaison égale, les cartes restantes départagent."}
      </p>
    {:else}
      <h4 class="rules-title"><GameIcon name="rulebook" size={16} /> Règles de la table</h4>
      <ul class="rules" data-testid="poker-rules">
        <li>Texas Hold'em No Limit : vous pouvez miser tout votre tapis à tout moment.</li>
        <li>Relance minimale : au moins la dernière relance complète. Un tapis incomplet ne rouvre pas les enchères pour ceux qui ont déjà parlé.</li>
        <li>{ODD_CHIP_RULE}</li>
        <li>Pots annexes : un joueur à tapis ne peut gagner que ce qu'il a pu couvrir chez chaque adversaire.</li>
        <li>Temps de parole : {turnSeconds} s. À l'échéance, vous checkez si c'est gratuit, sinon vous vous couchez. Après deux échéances, vous êtes marqué absent.</li>
        <li>À l'abattage, le dernier à avoir misé montre en premier ; une main battue peut être cachée.</li>
        <li>Un joueur sans jetons devient spectateur ; la partie s'arrête au dernier tapis.</li>
        <li><strong>{VIRTUAL_CHIPS}</strong></li>
      </ul>
      <h4>Affichage</h4>
      <div class="prefs">
        <RcordSwitch
          checked={prefs.fourColor}
          label="Jeu quatre couleurs"
          hint="Carreaux en bleu et trèfles en vert pour distinguer les couleurs d'un coup d'œil."
          testid="poker-pref-four-color"
          onchange={(value) => onprefs({ fourColor: value })}
        />
        <RcordSwitch
          checked={tracker}
          label="Suivi en direct de ma main"
          hint="Ajoute à l'onglet Mains vos chances de finir sur chaque combinaison, calculées sur cet appareil."
          testid="poker-pref-tracker"
          onchange={ontracker}
        />
        <RcordSwitch
          checked={prefs.memo}
          label="Aide-mémoire des mains"
          hint="Affiche l'onglet Mains avec le classement des combinaisons."
          testid="poker-pref-memo"
          onchange={(value) => onprefs({ memo: value })}
        />
        <RcordSwitch
          checked={prefs.exportHistory}
          label="Export texte de l'historique"
          hint="Ajoute un bouton pour enregistrer l'historique sur votre appareil, sans rien envoyer au serveur."
          testid="poker-pref-export"
          onchange={(value) => onprefs({ exportHistory: value })}
        />
      </div>
    {/if}
  </div>
</aside>

<style>
  .rules-title {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .side {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-main);
    contain: size;
  }
  @media (max-width: 1100px) {
    .side {
      max-height: 420px;
      border-top: 1px solid var(--rcord-border-subtle);
      border-left: 0;
      contain: none;
    }
  }
  .side.compact {
    border-top: 1px solid var(--rcord-border-subtle);
    border-left: 0;
  }
  .tabs {
    padding: 6px 8px;
  }
  .panel {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    padding: 10px 12px;
    overflow: auto;
  }
  .panel:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  h4 {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  ol,
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    min-width: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .log li {
    display: flex;
    gap: 6px;
  }
  .street,
  .number {
    flex: none;
    min-width: 4.5ch;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .what {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  details {
    border-radius: var(--rcord-radius-sm);
  }
  summary {
    display: flex;
    gap: 6px;
    padding: 4px 6px;
    border-radius: var(--rcord-radius-sm);
    cursor: pointer;
    list-style: none;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary:hover {
    background-color: var(--rcord-state-hover);
  }
  summary:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px 6px 8px 12px;
  }
  .detail p {
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .players li {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
  }
  .name {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .mono {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
  .label {
    color: var(--rcord-text-accent);
  }
  .delta {
    margin-left: auto;
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .delta.up {
    color: var(--rcord-text-success);
  }
  .delta.down {
    color: var(--rcord-text-danger);
  }
  .pots li {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .memo li {
    display: grid;
    grid-template-columns: 2ch minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
  }
  .rank {
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .memo-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .memo-name {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .mini {
    display: flex;
    gap: 1px;
  }
  .compact .mini {
    display: none;
  }
  .tracker-switch {
    padding-bottom: 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .tracker-head {
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: tracker-in var(--rcord-motion-slow) var(--rcord-ease);
  }
  .tracker-label {
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .tracker-label strong {
    color: var(--rcord-text-strong);
  }
  .tracker-note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin: 0;
    padding: 8px 10px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .tracker-note.error {
    background-color: var(--rcord-bg-danger-soft);
    color: var(--rcord-text-danger);
  }
  .memo li {
    padding: 4px 6px;
    border: 1px solid transparent;
    border-radius: var(--rcord-radius-md);
    transition:
      background-color var(--rcord-motion-slow) var(--rcord-ease),
      border-color var(--rcord-motion-slow) var(--rcord-ease),
      opacity var(--rcord-motion-slow) var(--rcord-ease);
  }
  .memo li.current {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-accent-soft);
  }
  .memo li.beaten .memo-name,
  .memo li.impossible .memo-name {
    color: var(--rcord-text-muted);
  }
  .memo li.impossible {
    opacity: 0.6;
  }
  .memo li.impossible .mini {
    filter: grayscale(1);
  }
  .now {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-left: 6px;
    padding: 0 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-accent);
    background-image: var(--rcord-accent-gradient);
    color: var(--rcord-text-on-accent);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-bold);
    vertical-align: 1px;
    animation: tracker-pop var(--rcord-motion-slow) var(--rcord-ease);
  }
  .verdict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 8px;
    font-size: var(--rcord-font-size-xs);
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--rcord-text-muted);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .possible .status {
    color: var(--rcord-text-accent);
  }
  .chance {
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
  }
  .current .chance {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .outs {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-2xs);
    overflow-wrap: anywhere;
  }
  @keyframes tracker-in {
    from {
      opacity: 0;
      transform: translateY(-2px);
    }
  }
  @keyframes tracker-pop {
    from {
      opacity: 0;
      transform: scale(0.7);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .memo li {
      transition: none;
    }
    .tracker-head,
    .now {
      animation: none;
    }
  }
  .rules li {
    padding-left: 10px;
    border-left: 2px solid var(--rcord-border-subtle);
  }
  .prefs {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ui-hint {
    margin: 0;
  }
</style>
