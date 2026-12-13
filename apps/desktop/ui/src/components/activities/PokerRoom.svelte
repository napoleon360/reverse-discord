<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { sendGameAction } from "../../lib/activities";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { displayName } from "../../lib/format";
  import { gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import type { SoundId } from "../../lib/audio/soundManifest";
  import { countdown, describeRejection, gameRecords, gameRejection } from "../../lib/games/gameSync";
  import type { GameRejection } from "../../lib/games/gameSync";
  import type { PokerPrefs, Ranked, TrackerRow, TrackerView } from "../../lib/games/pokerView";
  import {
    POKER_PREFS_KEY,
    POKER_TRACKER_KEY,
    VIRTUAL_CHIPS,
    actLabel,
    blindsLabel,
    cardText,
    cardsFrom,
    cardsName,
    chips,
    exportHistory,
    historyFileName,
    nextLevelText,
    parseJournal,
    parsePokerBoard,
    parsePokerOptions,
    rankLabel,
    readPokerPrefs,
    readTracker,
    relative,
    streetName,
    wonBy,
  } from "../../lib/games/pokerView";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import PokerActions from "./PokerActions.svelte";
  import PokerLobby from "./PokerLobby.svelte";
  import PokerSide from "./PokerSide.svelte";
  import PokerTable from "./PokerTable.svelte";

  type Props = { session: ActivitySession; compact: boolean };
  type Odds = typeof import("../../lib/games/handOdds");

  type Snapshot = {
    match: number;
    phase: string;
    hand: number;
    street: string;
    stage: string;
    log: number;
    toAct: number | null;
    out: number | null;
    level: number;
  };

  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let now = $state(performance.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  let prefs = $state<PokerPrefs>(loadPrefs());
  let tracker = $state(loadTracker());
  let odds = $state<Odds | null>(null);
  let oddsFailed = $state(false);
  let oddsLoading = false;
  let improvedKey = $state("");
  let rankMemo: { hand: number; rank: number } | null = null;
  let last: Snapshot | null = null;
  let lastBeep = -1;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view.kind === "poker" ? record.view : null);
  const board = $derived(view === null ? null : parsePokerBoard(view.board));
  const options = $derived(parsePokerOptions(view?.settings ?? {}));
  const hand = $derived(board?.hand ?? null);
  const you = $derived(view?.you ?? null);
  const mine = $derived(you === null || board === null ? null : (board.seats.find((seat) => seat.seat === you) ?? null));
  const legal = $derived(hand?.legal ?? null);
  const myTurn = $derived(legal !== null && hand !== null && hand.stage === "betting" && hand.toAct === you);
  const journal = $derived(parseJournal(record?.journal ?? []));
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const turnMs = $derived(options.turn_s * 1000);
  const remaining = $derived(
    board === null || record === null || hand === null || hand.stage !== "betting" ? null : countdown(relative(hand.deadline, board.serverNow), record, now, true),
  );
  const seconds = $derived(remaining === null ? null : Math.min(options.turn_s, Math.ceil(remaining / 1000)));
  const levelRemaining = $derived(board === null || record === null ? null : countdown(relative(board.blinds.at, board.serverNow), record, now, true));
  const nextLevel = $derived(board === null ? null : nextLevelText(board.blinds, levelRemaining));
  const waiting = $derived.by((): string => {
    if (mine?.out !== null && mine?.out !== undefined) {
      return `Vous êtes éliminé (${rankLabel(mine.out)}) : vous suivez la fin de la partie en spectateur.`;
    }
    if (hand === null) {
      return "Distribution de la prochaine main…";
    }
    if (hand.stage === "runout") {
      return "Tous les jetons sont engagés : le tableau se dévoile jusqu'à la river.";
    }
    if (hand.stage === "payout") {
      return "Fin de la main : la suivante est distribuée dans un instant.";
    }
    if (hand.toAct !== null) {
      return `${seatName(hand.toAct)} réfléchit…`;
    }
    return "Main en cours.";
  });
  const winner = $derived(board?.ranking[0] ?? null);
  const trackInput = $derived(odds === null || view?.phase !== "playing" ? null : odds.trackerInput(mine, hand));
  const tracking = $derived(odds === null || trackInput === null ? null : odds.trackHand(trackInput.hole, trackInput.board));
  const trackerView = $derived.by((): TrackerView => {
    if (!tracker) {
      return { state: "off", key: "", preflop: false, note: "", summary: "", label: "", rows: {} };
    }
    if (odds === null) {
      return {
        state: oddsFailed ? "error" : "loading",
        key: "",
        preflop: false,
        note: oddsFailed ? "Le suivi n'a pas pu être chargé : vérifiez votre connexion puis réessayez." : "Chargement du suivi…",
        summary: "",
        label: "",
        rows: {},
      };
    }
    if (tracking === null) {
      const note =
        you === null
          ? "Vous regardez la table : en attente de la prochaine main."
          : mine?.out !== null && mine?.out !== undefined
            ? "Vous êtes éliminé : en attente de la prochaine main."
            : mine?.folded === true
              ? "Vous êtes couché : en attente de la prochaine main."
              : "En attente de la prochaine main.";
      return { state: "neutral", key: "", preflop: false, note, summary: "", label: "", rows: {} };
    }
    const module = odds;
    const live = tracking;
    const rows: TrackerView["rows"] = {};
    for (const row of live.rows) {
      const chance = module.chanceText(row, live);
      let detail = "";
      if (row.status === "current") {
        detail = live.toCome > 0 && chance !== "" ? `${live.label} · ${chance} de finir ainsi` : live.label;
      } else if (row.status === "possible") {
        detail = row.probability === null ? module.reachText(row) : chance;
      }
      const outs = row.status === "possible" && row.outs.length > 0 ? cardsFrom(row.outs.join(" ")).map(cardText).join(" ") : "";
      rows[row.category] = { status: row.status, detail, outs } satisfies TrackerRow;
    }
    return { state: "live", key: live.key, preflop: live.street === "preflop", note: "", summary: module.streetSummary(live), label: live.label, rows };
  });
  const trackPill = $derived(
    tracker && odds !== null && tracking !== null ? { text: odds.pillText(tracking), key: improvedKey, improved: improvedKey === tracking.key } : null,
  );

  function loadPrefs(): PokerPrefs {
    try {
      return readPokerPrefs(typeof localStorage === "undefined" ? null : localStorage.getItem(POKER_PREFS_KEY));
    } catch {
      return readPokerPrefs(null);
    }
  }

  function loadTracker(): boolean {
    try {
      return readTracker(typeof localStorage === "undefined" ? null : localStorage.getItem(POKER_TRACKER_KEY));
    } catch {
      return false;
    }
  }

  function setTracker(value: boolean): void {
    tracker = value;
    try {
      localStorage.setItem(POKER_TRACKER_KEY, value ? "on" : "off");
    } catch {
      notice = "Préférence appliquée pour cette session seulement : le stockage local est indisponible.";
    }
  }

  async function loadOdds(): Promise<void> {
    if (oddsLoading) {
      return;
    }
    oddsLoading = true;
    oddsFailed = false;
    try {
      odds = await import("../../lib/games/handOdds");
    } catch {
      oddsFailed = true;
    } finally {
      oddsLoading = false;
    }
  }

  function updatePrefs(patch: Partial<PokerPrefs>): void {
    prefs = { ...prefs, ...patch };
    try {
      localStorage.setItem(POKER_PREFS_KEY, JSON.stringify(prefs));
    } catch {
      notice = "Préférence appliquée pour cette session seulement : le stockage local est indisponible.";
    }
  }

  function userName(userId: Id | null): string {
    return userId === null ? "Joueur" : displayName(findUser($app, userId), userId);
  }

  function seatName(seat: number): string {
    const entry = board?.seats.find((candidate) => candidate.seat === seat) ?? null;
    if (entry === null) {
      return "Place vide";
    }
    return entry.bot !== null ? entry.bot.label : userName(entry.userId);
  }

  function rankedName(entry: Ranked): string {
    return entry.bot !== null ? entry.bot.label : userName(entry.userId);
  }

  function announce(text: string): void {
    announcement = "";
    void Promise.resolve().then(() => {
      announcement = text;
    });
  }

  function send(payload: Record<string, unknown>): boolean {
    notice = null;
    unlockGameAudio();
    if (!online || !sendGameAction(session.session_id, payload)) {
      notice = "Connexion perdue : l'action n'a pas été envoyée. Réessayez dès la reconnexion.";
      return false;
    }
    return true;
  }

  function describe(rejected: GameRejection): string {
    if (rejected.error === "need_two_players") {
      return "Il faut au moins deux places occupées : ajoutez un robot ou attendez un autre joueur.";
    }
    if (rejected.error === "not_a_player") {
      return "Seuls les joueurs installés à la table peuvent faire cela.";
    }
    return describeRejection(rejected);
  }

  function exportText(): void {
    const at = new Date();
    saveBlob(new Blob([exportHistory(journal, seatName, at)], { type: "text/plain;charset=utf-8" }), historyFileName(at));
    announce("Historique enregistré sur votre appareil.");
  }

  function soundFor(act: string): SoundId | null {
    if (act === "check") {
      return "poker.check";
    }
    if (act === "fold") {
      return "poker.fold";
    }
    if (act === "all_in") {
      return "poker.all_in";
    }
    return act === "call" || act === "bet" || act === "raise" ? "poker.chips" : null;
  }

  function react(previous: Snapshot, next: Snapshot): void {
    if (board === null) {
      return;
    }
    const lines: string[] = [];
    let sound: SoundId | null = null;
    if (next.phase === "match_over" && previous.phase !== "match_over") {
      const top = board.ranking[0] ?? null;
      lines.push(top === null ? "Partie terminée." : `Partie terminée : ${top.seat === you ? "vous remportez" : `${rankedName(top)} remporte`} la table.`);
      sound = top !== null && top.seat === you ? "game.win" : you !== null ? "game.lose" : "game.podium";
    } else if (next.match !== previous.match && next.phase === "playing") {
      lines.push("La partie commence.");
      sound = "game.start";
    }
    if (hand !== null && next.phase === "playing") {
      if (next.hand !== previous.hand) {
        lines.push(`Main n° ${hand.number}, blindes ${blindsLabel(hand.smallBlind, hand.bigBlind)}.`);
        if (mine?.cards !== null && mine?.cards !== undefined && mine.cards.length > 0) {
          lines.push(`Vos cartes : ${cardsName(mine.cards)}.`);
        }
        sound = sound ?? (next.level > previous.level && previous.level > 0 ? "poker.blinds_up" : "poker.deal");
      } else {
        if (next.street !== previous.street && hand.board.length > 0) {
          const fresh = next.street === "flop" ? hand.board.slice(0, 3) : hand.board.slice(-1);
          lines.push(`${streetName(hand.street)} : ${cardsName(fresh)}.`);
          sound = sound ?? "poker.flip";
        }
        if (next.log > previous.log) {
          const entry = hand.log[hand.log.length - 1];
          if (entry !== undefined && entry.seat !== you) {
            lines.push(`${seatName(entry.seat)} ${actLabel(entry)}.`);
            sound = sound ?? soundFor(entry.act);
          }
        }
        if (next.stage === "payout" && previous.stage !== "payout" && hand.result !== null) {
          for (const pot of hand.result.pots) {
            const names = pot.winners.map((entry) => (entry.seat === you ? "vous" : seatName(entry.seat))).join(" et ");
            const label = pot.winners[0]?.hand?.label;
            lines.push(`${names} : ${chips(pot.amount)}${label !== undefined ? `, ${label}` : ""}.`);
          }
          const won = you === null ? 0 : wonBy(hand.result, you);
          sound = won > 0 ? "poker.pot_win" : "poker.chips";
        }
      }
      if (next.toAct === you && you !== null && (previous.toAct !== you || next.hand !== previous.hand) && legal !== null) {
        lines.push(legal.call !== null ? `À vous de jouer : ${chips(legal.call)} à suivre.` : "À vous de jouer : parole possible.");
        sound = "game.your_turn";
      }
    }
    if (next.out !== null && previous.out === null) {
      lines.push(`Vous êtes éliminé à la ${rankLabel(next.out)} place : vous suivez la suite en spectateur.`);
      sound = "poker.eliminated";
    }
    if (lines.length > 0) {
      announce(lines.join(" "));
    }
    if (sound !== null) {
      playGameSound(sound);
    }
  }

  $effect(() => {
    const snapshot: Snapshot = {
      match: view?.match ?? 0,
      phase: view?.phase ?? "loading",
      hand: hand?.number ?? 0,
      street: hand?.street ?? "",
      stage: hand?.stage ?? "",
      log: hand?.log.length ?? 0,
      toAct: hand?.stage === "betting" ? hand.toAct : null,
      out: mine?.out ?? null,
      level: board?.blinds.level ?? 0,
    };
    untrack(() => {
      if (last !== null) {
        react(last, snapshot);
      }
      last = snapshot;
    });
  });

  $effect(() => {
    const left = seconds;
    if (left === null || !myTurn || left > 5 || left <= 0 || left === lastBeep) {
      return;
    }
    untrack(() => {
      lastBeep = left;
      playGameSound(left === 5 ? "game.timer_low" : "game.countdown_tick");
    });
  });

  $effect(() => {
    if (record !== null) {
      now = performance.now();
    }
  });

  $effect(() => {
    if (view?.phase !== "playing") {
      return;
    }
    const timer = setInterval(() => {
      now = performance.now();
    }, 250);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const rejected = $gameRejection;
    if (rejected !== null && rejected.sessionId === session.session_id && rejected.at >= mountedAt) {
      untrack(() => {
        notice = describe(rejected);
        playGameSound("ui.error");
      });
    }
  });

  $effect(() => {
    if (record === null && online) {
      untrack(() => sendGameAction(session.session_id, { type: "sync" }));
    }
  });

  $effect(() => {
    if (tracker && odds === null) {
      untrack(() => void loadOdds());
    }
  });

  $effect(() => {
    const live = tracking;
    const number = hand?.number ?? 0;
    if (live === null) {
      return;
    }
    untrack(() => {
      if (rankMemo !== null && rankMemo.hand === number && live.rank > rankMemo.rank) {
        improvedKey = live.key;
      }
      rankMemo = { hand: number, rank: live.rank };
    });
  });

  onMount(() => {
    const unlock = () => unlockGameAudio();
    const synced = (event: StorageEvent) => {
      if (event.key === POKER_TRACKER_KEY) {
        tracker = readTracker(event.newValue);
      }
    };
    root?.addEventListener("pointerdown", unlock);
    window.addEventListener("keydown", unlock);
    window.addEventListener("storage", synced);
    return () => {
      root?.removeEventListener("pointerdown", unlock);
      window.removeEventListener("keydown", unlock);
      window.removeEventListener("storage", synced);
    };
  });
</script>

<div
  class="room"
  class:compact
  bind:this={root}
  data-testid="poker-room"
  data-phase={view?.phase ?? "loading"}
  data-hand={hand?.number ?? 0}
  data-stage={hand?.stage ?? ""}
  data-you={you ?? ""}
  data-turn={myTurn}
>
  <p class="sr-only" aria-live="polite" data-testid="poker-announcer">{announcement}</p>

  {#if view === null || board === null || record === null}
    <p class="ui-hint state" role="status" data-testid="poker-loading">
      {online ? "Chargement de la table…" : "Table indisponible hors ligne : elle reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="poker-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : la main continue sur le serveur et reprendra ici exactement où elle en est.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="poker-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    {#if view.phase === "lobby"}
      <PokerLobby {session} {board} {options} {selfId} {hosting} interactive={online} {compact} {send} nameOf={userName} />
    {:else}
      <header class="bar">
        <div class="where">
          {#if hand !== null}
            <span class="count" data-testid="poker-hand-number">Main n° {hand.number}</span>
          {/if}
          <span class="ui-badge" data-testid="poker-blinds">Blindes {blindsLabel(board.blinds.small, board.blinds.big)} · niveau {board.blinds.level}</span>
          {#if nextLevel !== null && view.phase === "playing"}
            <span class="next" data-testid="poker-next-level">{nextLevel}</span>
          {/if}
        </div>
        <div class="meta">
          {#if you === null}
            <span class="ui-badge" data-testid="poker-spectating"><Icon name="eye" size={12} /> Spectateur</span>
          {/if}
          <button
            type="button"
            class="icon-button"
            aria-pressed={$gameMuted}
            title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            aria-label={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            data-testid="poker-mute"
            onclick={() => setGameMuted(!$gameMuted)}
          >
            <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
          </button>
        </div>
      </header>

      {#if mine?.away && view.phase === "playing"}
        <div class="ui-alert warning banner" role="status" data-testid="poker-away">
          <Icon name="clock" size={16} />
          <span>Vous êtes marqué absent : vos mains sont jouées au plus prudent jusqu'à votre retour.</span>
          <button type="button" class="button-secondary ui-compact" disabled={!online} data-testid="poker-back" onclick={() => send({ type: "back" })}>
            Je suis de retour
          </button>
        </div>
      {/if}

      <div class="layout">
        <div class="play">
          {#if view.phase === "match_over"}
            <section class="over" aria-labelledby="poker-over-title" data-testid="poker-over">
              <h3 id="poker-over-title">
                {winner === null ? "Partie terminée" : winner.seat === you ? "Vous remportez la table" : `${rankedName(winner)} remporte la table`}
              </h3>
              <p class="ui-hint">{board.handsPlayed} main{board.handsPlayed > 1 ? "s" : ""} jouée{board.handsPlayed > 1 ? "s" : ""} · {chips(board.total)} jetons en jeu</p>
              <ol class="ranking" data-testid="poker-ranking">
                {#each board.ranking as entry (entry.seat)}
                  <li class:first={entry.rank === 1} class:self={entry.seat === you}>
                    <span class="place">{rankLabel(entry.rank)}</span>
                    {#if entry.rank === 1}
                      <Icon name="crown" size={14} />
                    {/if}
                    <span class="who">{rankedName(entry)}{entry.seat === you ? " (vous)" : ""}</span>
                    {#if entry.left}
                      <span class="ui-badge">A quitté la table</span>
                    {/if}
                    <span class="stack">{entry.stack > 0 ? `${chips(entry.stack)} jetons` : "Éliminé"}</span>
                  </li>
                {/each}
              </ol>
              {#if hosting}
                <div class="controls">
                  <button type="button" class="button-primary ui-compact" disabled={!online} data-testid="poker-rematch" onclick={() => send({ type: "rematch" })}>
                    <Icon name="replay" size={14} /> Revanche
                  </button>
                  <button type="button" class="button-quiet ui-compact" disabled={!online} data-testid="poker-lobby-back" onclick={() => send({ type: "lobby" })}>
                    Retour aux réglages
                  </button>
                </div>
              {:else}
                <p class="ui-hint" role="status">L'hôte peut relancer une revanche en un clic avec les mêmes réglages.</p>
              {/if}
            </section>
          {:else}
            <PokerTable {board} {you} nameOf={seatName} fourColor={prefs.fourColor} {compact} remainingMs={remaining} {turnMs} pill={trackPill} />
            {#if you !== null}
              <PokerActions {hand} {legal} {myTurn} {mine} muck={board.muck} {seconds} {waiting} {compact} {online} {send} />
            {:else}
              <p class="spectator ui-hint" role="status" data-testid="poker-watch-note">
                {waiting} Les cartes cachées ne sont jamais envoyées aux spectateurs.
              </p>
            {/if}
          {/if}
        </div>
        {#if !compact}
          <PokerSide
            {hand}
            {journal}
            nameOf={seatName}
            {prefs}
            turnSeconds={options.turn_s}
            {compact}
            {tracker}
            tracking={trackerView}
            onprefs={updatePrefs}
            onexport={exportText}
            ontracker={setTracker}
            onretry={() => void loadOdds()}
          />
        {/if}
      </div>
      <p class="mention" data-testid="poker-virtual">{VIRTUAL_CHIPS}</p>
    {/if}
  {/if}
</div>

<style>
  .room {
    --rcord-poker-felt: #1d5a3a;
    --rcord-poker-felt-light: #2b7a50;
    --rcord-poker-rail: #3b2a1e;
    --rcord-poker-rail-line: #5c4330;
    --rcord-poker-slot: rgba(240, 248, 242, 0.35);
    --rcord-poker-plaque: rgba(8, 24, 15, 0.72);
    --rcord-poker-text: #f3f7f4;
    --rcord-poker-text-muted: #c4d6ca;
    --rcord-poker-gold: #f2c14e;
    --rcord-poker-gold-ink: #2b1d00;
    --rcord-poker-shadow: rgba(0, 0, 0, 0.35);
    --rcord-poker-card: #fbfbf8;
    --rcord-poker-card-edge: #b9bec7;
    --rcord-poker-ink-black: #1b1f27;
    --rcord-poker-ink-red: #c41230;
    --rcord-poker-ink-blue: #1f57c3;
    --rcord-poker-ink-green: #19733a;
    --rcord-poker-back: #8e1f2f;
    --rcord-poker-back-edge: #5a121d;
    --rcord-poker-back-line: #c4515f;
    --rcord-poker-dealer: #fbfbf8;
    --rcord-poker-dealer-ink: #1b1f27;
    --rcord-poker-chip: #c41230;
    --rcord-poker-chip-edge: #fbfbf8;
    display: flex;
    flex: 1;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    box-sizing: border-box;
  }
  .state {
    margin: auto;
    padding: 24px;
    text-align: center;
  }
  .banner {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 8px 12px 0;
  }
  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .compact .bar {
    padding: 4px 8px;
  }
  .where,
  .meta {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .count {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
  }
  .next {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .layout {
    display: grid;
    flex: 1 0 auto;
    grid-template-columns: minmax(0, 1fr) minmax(240px, 300px);
    min-width: 0;
    min-height: 0;
  }
  .play {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .spectator {
    margin: 0;
    padding: 10px 12px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .over {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: auto;
    padding: 24px 16px;
    width: min(100%, 460px);
    box-sizing: border-box;
  }
  .over h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xl);
  }
  .ranking {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .ranking li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    color: var(--rcord-text-normal);
  }
  .ranking li.first {
    border-color: var(--rcord-accent);
  }
  .ranking li.self {
    background-color: var(--rcord-surface-raised);
  }
  .place {
    min-width: 3ch;
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .who {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stack {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .mention {
    position: sticky;
    bottom: 0;
    z-index: 1;
    flex: none;
    margin: 0;
    padding: 4px 12px;
    border-top: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-main);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    text-align: center;
  }
  .compact .layout {
    grid-template-columns: minmax(0, 1fr);
  }
  @media (max-width: 1100px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
