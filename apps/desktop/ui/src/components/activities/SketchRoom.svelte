<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { sendGameAction } from "../../lib/activities";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { displayName } from "../../lib/format";
  import { gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import { countdown, describeRejection, gameRecords, gameRejection } from "../../lib/games/gameSync";
  import {
    addToGallery,
    dataUrlBlob,
    feedOf,
    galleryKey,
    freshHints,
    hintLetters,
    maskLetters,
    maskText,
    parseSketchBoard,
    parseSketchOptions,
    readGallery,
    sketchFileName,
  } from "../../lib/games/partyView";
  import type { FeedEntry, GalleryItem, SketchTurn } from "../../lib/games/partyView";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import PartyPodium from "./PartyPodium.svelte";
  import SketchCanvas from "./SketchCanvas.svelte";
  import SketchLobby from "./SketchLobby.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = { session: ActivitySession; compact: boolean };

  const ENDINGS: Record<string, string> = {
    all_found: "Tout le monde a trouvé",
    time: "Temps écoulé",
    drawer_left: "Le dessinateur a quitté la partie",
    finished: "Dessin terminé",
    stopped: "Partie arrêtée",
  };

  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let feedList = $state<HTMLElement | null>(null);
  let canvas = $state<SketchCanvas | undefined>(undefined);
  let now = $state(performance.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  let guess = $state("");
  let gallery = $state<GalleryItem[]>([]);
  let stageKey: string | null = null;
  let hintMask: { turn: number; mask: (string | null)[] } | null = null;
  let seenFeed = -1;
  let lastBeep = -1;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view.kind === "sketch" ? record.view : null);
  const board = $derived(view === null ? null : parseSketchBoard(view.board));
  const options = $derived(parseSketchOptions(view?.settings ?? {}));
  const turn = $derived(board?.turn ?? null);
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const amPlayer = $derived(session.participants.some((entry) => entry.user_id === selfId && entry.role === "player"));
  const drawing = $derived(view?.phase === "playing" && turn !== null && turn.drawer === selfId);
  const feed = $derived(feedOf(record?.journal ?? []));
  const remaining = $derived(turn === null || record === null ? null : countdown(turn.deadlineMs, record, now, true));
  const seconds = $derived(remaining === null ? null : Math.ceil(remaining / 1000));
  const canGuess = $derived(
    view?.phase === "playing" && turn?.stage === "drawing" && !drawing && amPlayer && board?.solo === false,
  );
  const rows = $derived(
    (board?.ranking ?? []).map((row) => ({
      userId: row.userId,
      score: row.score,
      rank: row.rank,
      detail: `${row.found} trouvé${row.found > 1 ? "s" : ""} · ${row.drawn} dessin${row.drawn > 1 ? "s" : ""}`,
    })),
  );

  function nameOf(userId: Id | null): string {
    return userId === null ? "Joueur" : displayName(findUser($app, userId), userId);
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

  function sendOps(ops: Record<string, unknown>[]): boolean {
    return send({ type: "draw", ops });
  }

  function submitGuess(event: SubmitEvent): void {
    event.preventDefault();
    const text = guess.trim();
    if (text === "" || !canGuess) {
      return;
    }
    if (send({ type: "guess", text })) {
      guess = "";
    }
  }

  function storeGallery(items: GalleryItem[]): void {
    gallery = items;
    try {
      sessionStorage.setItem(galleryKey(session.session_id), JSON.stringify(items));
    } catch {
      notice = "La galerie est pleine sur cet appareil : téléchargez vos dessins puis videz-la.";
    }
  }

  function capture(current: SketchTurn): void {
    const word = current.word;
    if (!options.gallery || word === null || current.ended === "drawer_left") {
      return;
    }
    requestAnimationFrame(() => {
      const url = canvas?.snapshot() ?? null;
      if (url !== null) {
        storeGallery(addToGallery(gallery, { turn: current.number, word, drawer: current.drawer, url, at: Date.now() }));
      }
    });
  }

  function download(item: GalleryItem): void {
    const blob = dataUrlBlob(item.url);
    if (blob !== null) {
      saveBlob(blob, sketchFileName(item.word, new Date(item.at)));
    }
  }

  function clearGallery(): void {
    gallery = [];
    try {
      sessionStorage.removeItem(galleryKey(session.session_id));
    } catch {
      notice = null;
    }
  }

  function vote(up: boolean): void {
    if (send({ type: "vote", up })) {
      playGameSound("sketch.react");
    }
  }

  function onStage(current: SketchTurn, phase: string): void {
    if (phase === "match_over") {
      const top = board?.ranking[0]?.userId ?? null;
      announce(board?.solo ? "Entraînement terminé." : `Partie terminée : ${nameOf(top)} remporte la partie.`);
      playGameSound(top === selfId && !board?.solo ? "game.win" : "game.podium");
      return;
    }
    if (current.stage === "choosing") {
      if (current.drawer === selfId) {
        announce("À vous de dessiner : choisissez un mot.");
      } else {
        announce(`${nameOf(current.drawer)} choisit un mot.`);
      }
      playGameSound(current.number === 1 ? "game.start" : current.drawer === selfId ? "game.your_turn" : "sketch.round_clear");
    } else if (current.stage === "drawing") {
      announce(current.drawer === selfId ? `Dessinez « ${current.word ?? ""} ».` : `${nameOf(current.drawer)} dessine : ${maskLetters(current.mask)} lettres.`);
      playGameSound("sketch.word_pick");
    } else {
      announce(`Le mot était « ${current.word ?? ""} ». ${ENDINGS[current.ended ?? ""] ?? ""}.`);
      playGameSound("sketch.round_clear");
      capture(current);
    }
  }

  function onFeed(entries: FeedEntry[], from: number): void {
    for (const entry of entries.slice(from)) {
      if (entry.kind === "found") {
        if (entry.userId === selfId) {
          announce(`Bravo, vous avez trouvé ! Plus ${entry.points} points.`);
          playGameSound("sketch.found_self");
        } else {
          announce(`${nameOf(entry.userId)} a trouvé le mot.`);
          playGameSound("sketch.found_other");
        }
      } else if (entry.kind === "close" && entry.userId === selfId) {
        announce("Vous chauffez !");
        playGameSound("sketch.warm");
      }
    }
  }

  $effect(() => {
    const current = turn;
    const phase = view?.phase ?? "loading";
    if (current === null) {
      return;
    }
    const key = `${view?.match ?? 0}:${current.number}:${current.stage}:${phase}`;
    untrack(() => {
      if (stageKey !== null && stageKey !== key) {
        onStage(current, phase);
      }
      stageKey = key;
    });
  });

  $effect(() => {
    const current = turn;
    if (current === null || current.stage !== "drawing" || current.word !== null) {
      return;
    }
    const mask = current.mask;
    untrack(() => {
      const fresh = hintMask !== null && hintMask.turn === current.number ? freshHints(hintMask.mask, mask) : [];
      if (fresh.length > 0) {
        announce(`Indice : ${fresh.join(", ")}.`);
        playGameSound("sketch.hint_reveal");
      }
      hintMask = { turn: current.number, mask };
    });
  });

  $effect(() => {
    const entries = feed;
    untrack(() => {
      if (seenFeed >= 0 && entries.length > seenFeed) {
        onFeed(entries, seenFeed);
      }
      seenFeed = entries.length;
      void tick().then(() => {
        if (feedList !== null) {
          feedList.scrollTop = feedList.scrollHeight;
        }
      });
    });
  });

  $effect(() => {
    const left = seconds;
    if (left === null || turn?.stage !== "drawing" || left > 5 || left <= 0 || left === lastBeep) {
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
        notice = describeRejection(rejected);
        playGameSound("ui.error");
      });
    }
  });

  $effect(() => {
    if (record === null && online) {
      untrack(() => sendGameAction(session.session_id, { type: "sync" }));
    }
  });

  onMount(() => {
    try {
      gallery = readGallery(sessionStorage.getItem(galleryKey(session.session_id)));
    } catch {
      gallery = [];
    }
    const unlock = () => unlockGameAudio();
    root?.addEventListener("pointerdown", unlock);
    root?.addEventListener("keydown", unlock);
    return () => {
      root?.removeEventListener("pointerdown", unlock);
      root?.removeEventListener("keydown", unlock);
    };
  });
</script>

<div
  class="room"
  class:compact
  bind:this={root}
  data-testid="sketch-room"
  data-phase={view?.phase ?? "loading"}
  data-stage={turn?.stage ?? ""}
  data-drawer={drawing}
>
  <p class="sr-only" aria-live="polite" data-testid="sketch-announcer">{announcement}</p>

  {#if view === null || board === null || record === null}
    <p class="ui-hint state" role="status" data-testid="sketch-loading">
      {online ? "Chargement de la partie…" : "Partie indisponible hors ligne : elle reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="sketch-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : la partie continue sur le serveur et reprendra ici exactement où elle en est.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="sketch-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    {#if view.phase === "lobby"}
      <SketchLobby {session} {board} {options} {selfId} {hosting} interactive={online} {compact} {send} {nameOf} />
    {:else}
      <header class="bar" data-testid="sketch-bar">
        <div class="word" data-testid="sketch-word">
          {#if turn === null}
            <span class="ui-hint">Préparation…</span>
          {:else if turn.stage === "choosing"}
            <span>{turn.drawer === selfId ? "Choisissez un mot" : `${nameOf(turn.drawer)} choisit un mot…`}</span>
          {:else if turn.word !== null && (turn.drawer === selfId || turn.youFound || turn.stage === "recap" || view.phase === "match_over")}
            <span class="known" data-testid="sketch-word-known">{turn.word}</span>
          {:else}
            <span class="mask" aria-hidden="true" data-testid="sketch-mask">{maskText(turn.mask)}</span>
            <span class="sr-only">
              Mot de {maskLetters(turn.mask)} lettres{hintLetters(turn.mask).length > 0 ? `, indices : ${hintLetters(turn.mask).join(", ")}` : ""}
            </span>
            <span class="letters" aria-hidden="true">{maskLetters(turn.mask)} lettres</span>
          {/if}
        </div>
        <div class="meta">
          {#if !board.solo && turn !== null}
            <span class="round">Manche {turn.round} / {board.rounds}</span>
          {/if}
          {#if seconds !== null && view.phase === "playing"}
            <span class="timer" class:low={seconds <= 10} data-testid="sketch-timer">
              <Icon name="clock" size={14} />
              {seconds} s
            </span>
          {/if}
          <button
            type="button"
            class="icon-button"
            aria-pressed={$gameMuted}
            title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            aria-label={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            data-testid="sketch-mute"
            onclick={() => setGameMuted(!$gameMuted)}
          >
            <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
          </button>
        </div>
      </header>

      <div class="layout" class:solo={board.solo}>
        <div class="stagearea">
          {#if turn !== null && turn.stage === "choosing" && view.phase === "playing"}
            <div class="overlay" data-testid="sketch-choosing">
              {#if turn.drawer === selfId}
                <p class="lead">Choisissez le mot à dessiner</p>
                <div class="picks">
                  {#each turn.choices as choice, index (choice)}
                    <button type="button" class="button-primary" data-testid="sketch-choice" onclick={() => send({ type: "choose", index })}>
                      {choice}
                    </button>
                  {/each}
                </div>
                {#if seconds !== null}
                  <p class="ui-hint">Choix automatique dans {seconds} s.</p>
                {/if}
              {:else}
                <p class="lead">{nameOf(turn.drawer)} choisit un mot…</p>
              {/if}
            </div>
          {:else}
            <SketchCanvas
              bind:this={canvas}
              entries={record.journal}
              round={record.journalRound}
              author={selfId ?? "invite"}
              canDraw={drawing && turn?.stage === "drawing" && online}
              {compact}
              send={sendOps}
            />
          {/if}

          {#if turn !== null && turn.stage === "recap" && view.phase === "playing"}
            <section class="recap" aria-label="Fin du tour" data-testid="sketch-recap">
              <p class="lead">Le mot était « {turn.word} »</p>
              <p class="ui-hint">{ENDINGS[turn.ended ?? ""] ?? ""}</p>
              {#if !board.solo}
                <ul class="found">
                  {#each turn.found as entry (entry.userId)}
                    <li><span class="who">{nameOf(entry.userId)}</span> <span class="points">+{entry.points}</span></li>
                  {:else}
                    <li class="ui-hint">Personne n'a trouvé.</li>
                  {/each}
                  {#if turn.drawerPoints !== null}
                    <li><span class="who">{nameOf(turn.drawer)} (dessin)</span> <span class="points">+{turn.drawerPoints}</span></li>
                  {/if}
                </ul>
              {:else if turn.drawer === selfId}
                <div class="actions">
                  <button type="button" class="button-primary ui-compact" data-testid="sketch-next" onclick={() => send({ type: "next" })}>
                    <Icon name="play" size={14} /> Mot suivant
                  </button>
                  <button type="button" class="button-quiet ui-compact" data-testid="sketch-stop" onclick={() => send({ type: "stop" })}>
                    Terminer l'entraînement
                  </button>
                </div>
              {/if}
            </section>
          {/if}

          {#if view.phase === "playing" && turn !== null}
            <div class="controls">
              {#if board.solo && drawing && turn.stage === "drawing"}
                <button type="button" class="button-primary ui-compact" data-testid="sketch-finish" onclick={() => send({ type: "finish" })}>
                  <Icon name="check" size={14} /> Terminer le dessin
                </button>
              {/if}
              {#if !board.solo && !drawing && amPlayer && (turn.stage === "drawing" || turn.stage === "recap")}
                <div class="votes" role="group" aria-label="Votre avis sur le dessin">
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    aria-pressed={turn.yourVote === true}
                    data-testid="sketch-vote-up"
                    onclick={() => vote(true)}
                  >
                    J'aime · {turn.votes.up}
                  </button>
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    aria-pressed={turn.yourVote === false}
                    data-testid="sketch-vote-down"
                    onclick={() => vote(false)}
                  >
                    Bof · {turn.votes.down}
                  </button>
                </div>
              {/if}
              {#if hosting}
                <TwoStepButton
                  label={board.solo ? "Arrêter l'entraînement" : "Arrêter la partie"}
                  confirmLabel="Confirmer l'arrêt"
                  testid="sketch-host-stop"
                  disabled={!online}
                  onconfirm={() => send({ type: "stop" })}
                />
              {/if}
            </div>
          {/if}
        </div>

        {#if !board.solo}
          <aside class="side" aria-label="Propositions et scores">
            <ol class="scores" aria-label="Scores" data-testid="sketch-scores">
              {#each board.ranking as row (row.userId)}
                <li class:self={row.userId === selfId} class:drawer={turn?.drawer === row.userId} class:found={turn?.found.some((entry) => entry.userId === row.userId)}>
                  <span class="who">{nameOf(row.userId)}</span>
                  {#if turn?.drawer === row.userId}
                    <Icon name="pencil" size={12} />
                  {/if}
                  <span class="score">{row.score}</span>
                </li>
              {/each}
            </ol>
            <div class="feed" role="log" aria-label="Propositions" aria-live="off" bind:this={feedList} data-testid="sketch-feed">
              {#each feed as entry, index (index)}
                <p class={`line ${entry.kind}`} data-testid={`sketch-feed-${entry.kind}`}>
                  {#if entry.kind === "found"}
                    <Icon name="check" size={12} /> {nameOf(entry.userId)} a trouvé le mot ! <span class="points">+{entry.points}</span>
                  {:else if entry.kind === "close"}
                    « {entry.text} » : vous chauffez !
                  {:else if entry.kind === "finders"}
                    <span class="who">{nameOf(entry.userId)}</span> <span class="tag">(entre initiés)</span> {entry.text}
                  {:else}
                    <span class="who">{nameOf(entry.userId)}</span> {entry.text}
                  {/if}
                </p>
              {:else}
                <p class="ui-hint">Les propositions s'affichent ici, à part du salon textuel.</p>
              {/each}
            </div>
            {#if view.phase === "playing"}
              <form class="guess" data-rcord-protected="compose" onsubmit={submitGuess} data-testid="sketch-guess-form">
                <label class="sr-only" for="sketch-guess">{turn?.youFound ? "Message aux joueurs qui ont trouvé" : "Votre proposition"}</label>
                <input
                  id="sketch-guess"
                  class="ui-field"
                  maxlength={board.guessMax}
                  autocomplete="off"
                  enterkeyhint="send"
                  placeholder={drawing ? "Vous dessinez" : turn?.youFound ? "Message aux joueurs qui ont trouvé" : amPlayer ? "Votre proposition…" : "Les spectateurs regardent"}
                  disabled={!canGuess}
                  bind:value={guess}
                  data-testid="sketch-guess"
                />
                <button type="submit" class="icon-button" aria-label="Envoyer" title="Envoyer" disabled={!canGuess || guess.trim() === ""} data-testid="sketch-guess-send">
                  <Icon name="send" size={16} />
                </button>
              </form>
            {/if}
          </aside>
        {/if}
      </div>

      {#if view.phase === "match_over"}
        <section class="over" aria-label="Fin de la partie" data-testid="sketch-over">
          {#if board.solo}
            <p class="lead">Entraînement terminé : {board.words.length} dessin{board.words.length > 1 ? "s" : ""}.</p>
          {:else}
            <PartyPodium {rows} {selfId} {nameOf} testid="sketch-podium" />
          {/if}
          {#if board.words.length > 0}
            <p class="ui-hint words">Mots : {board.words.map((entry) => entry.word).join(", ")}</p>
          {/if}
          {#if hosting}
            <div class="actions">
              <button type="button" class="button-primary ui-compact" disabled={!online} data-testid="sketch-rematch" onclick={() => send({ type: "rematch" })}>
                <Icon name="replay" size={14} /> {board.solo ? "Recommencer" : "Revanche"}
              </button>
              <button type="button" class="button-quiet ui-compact" disabled={!online} data-testid="sketch-lobby-back" onclick={() => send({ type: "lobby" })}>
                Retour aux réglages
              </button>
            </div>
          {/if}
        </section>
      {/if}

      {#if gallery.length > 0 && (view.phase === "match_over" || board.solo)}
        <section class="gallery" aria-labelledby="sketch-gallery-title" data-testid="sketch-gallery">
          <div class="gallery-head">
            <h3 id="sketch-gallery-title">Galerie de cet appareil</h3>
            <button type="button" class="button-quiet ui-compact" data-testid="sketch-gallery-clear" onclick={clearGallery}>Vider la galerie</button>
          </div>
          <ul>
            {#each gallery as item (item.at)}
              <li>
                <img src={item.url} alt={`Dessin de ${nameOf(item.drawer)} : ${item.word}`} width="192" height="108" loading="lazy" />
                <span class="caption">{item.word}</span>
                <button type="button" class="icon-button" aria-label={`Télécharger le dessin « ${item.word} » en PNG`} title="Télécharger en PNG" data-testid="sketch-gallery-download" onclick={() => download(item)}>
                  <Icon name="download" size={14} />
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .room {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    padding: 8px;
    overflow: auto;
    box-sizing: border-box;
  }
  .state {
    margin: auto;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .word {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .mask {
    font-family: var(--rcord-font-mono);
    letter-spacing: 0.08em;
    white-space: pre-wrap;
  }
  .letters {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-regular);
  }
  .known {
    color: var(--rcord-text-accent);
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .timer {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 6ch;
  }
  .timer.low {
    color: var(--rcord-text-danger);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(220px, 300px);
    gap: 12px;
    min-width: 0;
    min-height: 0;
  }
  .layout.solo {
    grid-template-columns: minmax(0, 1fr);
  }
  .stagearea {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .overlay {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    aspect-ratio: 16 / 9;
    padding: 16px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    text-align: center;
  }
  .picks {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  .lead {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .recap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
  }
  .recap p {
    margin: 0;
  }
  .found {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .points {
    color: var(--rcord-text-success);
    font-variant-numeric: tabular-nums;
  }
  .controls,
  .actions,
  .votes {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    min-height: 0;
  }
  .scores {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .scores li {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 4px 8px;
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-normal);
  }
  .scores li.self {
    background-color: var(--rcord-bg-accent-faint);
  }
  .scores li.found {
    color: var(--rcord-text-success);
  }
  .scores .who {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .score {
    font-variant-numeric: tabular-nums;
  }
  .feed {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 120px;
    max-height: 320px;
    padding: 8px;
    overflow-y: auto;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .line {
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .line .who {
    font-weight: var(--rcord-font-weight-semibold);
  }
  .line.found {
    color: var(--rcord-text-success);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .line.close {
    color: var(--rcord-text-warning);
  }
  .line.finders {
    color: var(--rcord-text-accent);
  }
  .tag {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .guess {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .guess .ui-field {
    flex: 1;
    min-width: 0;
  }
  .over {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  .over p {
    margin: 0;
  }
  .words {
    overflow-wrap: anywhere;
  }
  .gallery {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .gallery-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .gallery h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
  }
  .gallery ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .gallery li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 4px;
  }
  .gallery img {
    grid-column: 1 / -1;
    width: 100%;
    height: auto;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
  }
  .caption {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .compact .layout,
  .compact .gallery {
    grid-template-columns: minmax(0, 1fr);
  }
  @media (max-width: 767px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
    }
    .feed {
      max-height: 180px;
    }
  }
</style>
