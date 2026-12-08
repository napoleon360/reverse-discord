<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { sendGameAction } from "../../lib/activities";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { displayName } from "../../lib/format";
  import { gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import { describeRejection, gameRecords, gameRejection } from "../../lib/games/gameSync";
  import {
    ANSWER_MAX_CHARS,
    CATEGORY_MAX_CHARS,
    PER_ROUND,
    RARE_LETTERS,
    ROUND_CHOICES,
    TIMER_CHOICES,
    categoryProblem,
    cleanCategory,
    foldKey,
    sharedAnswer,
    gridFull,
    moveCategory,
    parsePetitBac,
    pointsClass,
    secondsLeft,
    startsRight,
  } from "../../lib/games/petitbacView";
  import type { PetitBacOptions, PetitBacRow } from "../../lib/games/petitbacView";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import PartyPodium from "./PartyPodium.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = { session: ActivitySession; compact: boolean };

  const SAVE_DELAY_MS = 350;

  const SPIN_MS = 900;
  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let inputs = $state<(HTMLInputElement | undefined)[]>([]);
  let stopButton = $state<HTMLButtonElement | null>(null);
  let now = $state(Date.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  let texts = $state<string[]>([]);
  let focused = $state<number | null>(null);
  let draft = $state<string[] | null>(null);
  let customDraft = $state("");
  let bankPick = $state("");
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let touched = new Set<number>();
  let roundKey: string | null = null;
  let roundSeen = false;
  let spinRound = $state<number | null>(null);
  let stageKey: string | null = null;
  let lastBeep = -1;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view.kind === "petitbac" ? parsePetitBac(record.view.raw) : null);
  const round = $derived(view?.round ?? null);
  const options = $derived<PetitBacOptions>(view?.options ?? { rounds: 5, timer_s: 75, rare_letters: false, categories: [], announce: true });
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const seated = $derived(selfId !== null && (view?.players ?? []).includes(selfId));
  const writing = $derived(view?.phase === "playing" && round !== null && round.stage !== "review" && seated);
  const seconds = $derived(round === null || view === null || record === null ? null : secondsLeft(round.deadlineMs, view.serverNow, now - record.receivedAt));
  const full = $derived(round !== null && gridFull(texts, round.categories.length));
  const categories = $derived(draft ?? options.categories);
  const problem = $derived(view === null ? null : categoryProblem(categories, view.bank));
  const unused = $derived(view === null ? [] : view.bank.filter((name) => !categories.some((entry) => foldKey(entry) === foldKey(name))));
  const changed = $derived(draft !== null && JSON.stringify(draft) !== JSON.stringify(options.categories));
  const podium = $derived(
    (view?.ranking ?? []).map((row, index, rows) => ({
      userId: row.userId,
      score: row.score,
      rank: rows.findIndex((other) => other.score === row.score) + 1,
      detail: `${view?.history.length ?? 0} manche${(view?.history.length ?? 0) > 1 ? "s" : ""}`,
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

  function configure(patch: Partial<PetitBacOptions>): void {
    send({ type: "configure", options: { ...options, ...patch } });
  }

  function flush(): void {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (writing && round !== null && JSON.stringify(texts) !== JSON.stringify(round.mine)) {
      send({ type: "answer", texts });
    }
  }

  function onAnswer(index: number, value: string): void {
    const next = [...texts];
    while (next.length <= index) {
      next.push("");
    }
    next[index] = value.slice(0, ANSWER_MAX_CHARS);
    texts = next;
    touched.add(index);
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
    }
    saveTimer = setTimeout(flush, SAVE_DELAY_MS);
  }

  function onKey(event: KeyboardEvent, index: number): void {
    if (event.key !== "Enter") {
      return;
    }
    event.preventDefault();
    const next = inputs[index + 1];
    if (next !== undefined) {
      next.focus();
    } else {
      flush();
      stopButton?.focus();
    }
  }

  function vote(contest: number, keep: boolean): void {
    if (send({ type: "vote", contest, keep })) {
      playGameSound("petitbac.vote");
    }
  }

  function callStop(): void {
    flush();
    send({ type: "bac" });
  }

  function setDraft(next: string[]): void {
    draft = next;
  }

  function addCategory(label: string): void {
    const clean = cleanCategory(label);
    if (clean === null) {
      notice = `Une catégorie fait de 2 à ${CATEGORY_MAX_CHARS} caractères.`;
      return;
    }
    if (categories.some((entry) => foldKey(entry) === foldKey(clean))) {
      notice = "Cette catégorie est déjà dans la liste.";
      return;
    }
    setDraft([...categories, clean]);
    customDraft = "";
    bankPick = "";
  }

  function applyCategories(): void {
    if (draft !== null && problem === null && send({ type: "configure", options: { ...options, categories: draft } })) {
      draft = null;
    }
  }

  function rowOf(userId: Id | null): PetitBacRow | null {
    return round?.answers?.find((row) => row.userId === userId) ?? null;
  }

  function contestOf(category: number, text: string) {
    return round?.contests.find((contest) => contest.category === category && foldKey(contest.text) === foldKey(text)) ?? null;
  }

  $effect(() => {
    const current = round;
    const key = current === null ? null : `${view?.match ?? 0}:${current.number}`;
    untrack(() => {
      if (key !== null && key !== roundKey && current !== null) {
        touched = new Set<number>();
        texts = current.categories.map((_, index) => current.mine[index] ?? "");
        if (roundSeen) {
          spinRound = current.number;
          announce(`Manche ${current.number} : lettre ${current.letter}.`);
          playGameSound(current.number === 1 ? "game.start" : "petitbac.letter_spin");
          setTimeout(() => playGameSound("petitbac.letter_lock"), SPIN_MS);
        }
        void tick().then(() => inputs[0]?.focus());
      }
      roundKey = key;
      roundSeen = roundSeen || view !== null;
    });
  });

  $effect(() => {
    const mine = round?.mine ?? [];
    untrack(() => {
      if (saveTimer !== null || round === null) {
        return;
      }
      const next = round.categories.map((_, index) =>
        focused === index || touched.has(index) ? (texts[index] ?? "") : (mine[index] ?? texts[index] ?? ""),
      );
      if (JSON.stringify(next) !== JSON.stringify(texts)) {
        texts = next;
      }
    });
  });

  $effect(() => {
    const stage = round?.stage ?? null;
    const key = `${view?.match ?? 0}:${round?.number ?? 0}:${stage ?? ""}:${view?.phase ?? ""}`;
    untrack(() => {
      if (stageKey !== null && key !== stageKey) {
        if (stage === "countdown") {
          flush();
          announce(`Stop ! ${nameOf(round?.stopBy ?? null)} a rempli sa grille : plus que 10 secondes.`);
          playGameSound("petitbac.stop_alert");
        } else if (stage === "review") {
          flush();
          announce("Correction de la manche : vérifiez les réponses et contestez si besoin.");
          playGameSound("petitbac.round_score");
        } else if (view?.phase === "match_over") {
          const top = view.ranking[0]?.userId ?? null;
          announce(view.solo ? "Contre-la-montre terminé." : `Partie terminée : ${nameOf(top)} remporte la partie.`);
          playGameSound(top === selfId && !view.solo ? "game.win" : "game.podium");
        }
      }
      stageKey = key;
    });
  });

  $effect(() => {
    const left = seconds;
    if (left === null || round?.stage !== "countdown" || left === lastBeep || left <= 0) {
      return;
    }
    untrack(() => {
      lastBeep = left;
      playGameSound("game.countdown_tick");
    });
  });

  $effect(() => {
    const left = seconds;
    untrack(() => {
      if (left !== null && left <= 1 && writing) {
        flush();
      }
    });
  });

  $effect(() => {
    if (view?.phase !== "playing") {
      return;
    }
    const timer = setInterval(() => {
      now = Date.now();
    }, 250);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (record !== null) {
      now = Date.now();
    }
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
    const unlock = () => unlockGameAudio();
    root?.addEventListener("pointerdown", unlock);
    return () => root?.removeEventListener("pointerdown", unlock);
  });

  onDestroy(() => {
    flush();
  });
</script>

<div class="room" class:compact bind:this={root} data-testid="petitbac-room" data-phase={view?.phase ?? "loading"} data-stage={round?.stage ?? ""}>
  <p class="sr-only" aria-live="polite" data-testid="petitbac-announcer">{announcement}</p>

  {#if view === null || record === null}
    <p class="ui-hint state" role="status" data-testid="petitbac-loading">
      {online ? "Chargement de la partie…" : "Partie indisponible hors ligne : elle reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="petitbac-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : vos réponses déjà envoyées sont gardées sur le serveur.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="petitbac-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    <header class="bar">
      <span class="title"><Icon name="file" size={16} /> Petit Bac</span>
      {#if round !== null && view.phase === "playing"}
        <span class="round" data-testid="petitbac-round">Manche {round.number}/{round.rounds}</span>
        <span class="clock" class:low={(seconds ?? 99) <= 10} role="timer" aria-label={`${seconds ?? 0} secondes restantes`} data-testid="petitbac-clock">
          <Icon name="clock" size={14} />
          {seconds ?? 0} s
        </span>
      {/if}
      <button
        type="button"
        class="icon-button"
        aria-pressed={$gameMuted}
        title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
        aria-label={$gameMuted ? "Rétablir les sons du jeu" : "Couper les sons du jeu"}
        data-testid="petitbac-mute"
        onclick={() => setGameMuted(!$gameMuted)}
      >
        <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
      </button>
      {#if hosting && view.phase === "playing"}
        <TwoStepButton label="Arrêter" confirmLabel="Confirmer l'arrêt" testid="petitbac-stop-game" onconfirm={() => send({ type: "stop" })} />
      {/if}
    </header>

    {#if view.phase === "lobby"}
      <section class="sheet lobby" aria-labelledby="petitbac-lobby-title" data-testid="petitbac-lobby">
        <h3 id="petitbac-lobby-title" class="masthead">Le Petit Bac</h3>
        <p class="lede">
          {view.players.length <= 1
            ? "Contre-la-montre en solo : remplissez la grille au plus vite, chaque seconde restante rapporte un point."
            : "Une lettre, sept catégories : 10 points pour une réponse unique, 5 si quelqu'un a eu la même idée. Le premier qui remplit sa grille peut crier « Stop ! »."}
        </p>
        {#if hosting}
          <div class="settings" role="group" aria-label="Réglages de l'hôte">
            <label class="field">
              <span>Manches</span>
              <select value={String(options.rounds)} data-testid="petitbac-rounds" onchange={(event) => configure({ rounds: Number((event.currentTarget as HTMLSelectElement).value) })}>
                {#each ROUND_CHOICES as value (value)}
                  <option value={String(value)}>{value}</option>
                {/each}
              </select>
            </label>
            <label class="field">
              <span>Temps par manche</span>
              <select value={String(options.timer_s)} data-testid="petitbac-timer" onchange={(event) => configure({ timer_s: Number((event.currentTarget as HTMLSelectElement).value) })}>
                {#each TIMER_CHOICES as value (value)}
                  <option value={String(value)}>{value} s</option>
                {/each}
              </select>
            </label>
            <label class="toggle">
              <input type="checkbox" checked={options.rare_letters} data-testid="petitbac-rare" onchange={(event) => configure({ rare_letters: (event.currentTarget as HTMLInputElement).checked })} />
              <span>Lettres rares ({RARE_LETTERS.split("").join(", ")})</span>
            </label>
            <label class="toggle">
              <input type="checkbox" checked={options.announce} data-testid="petitbac-announce" onchange={(event) => configure({ announce: (event.currentTarget as HTMLInputElement).checked })} />
              <span>Publier le résultat dans le salon</span>
            </label>
          </div>
        {/if}

        <section class="categories" aria-labelledby="petitbac-categories-title" data-testid="petitbac-categories">
          <h4 id="petitbac-categories-title">Catégories ({categories.length}) · {PER_ROUND} tirées à chaque manche</h4>
          <ol class="category-list">
            {#each categories as category, index (category)}
              <li>
                <span class="category-name">{category}</span>
                {#if hosting}
                  <span class="category-actions">
                    <button type="button" class="icon-button" aria-label={`Monter ${category}`} disabled={index === 0} onclick={() => setDraft(moveCategory(categories, index, -1))}>
                      <Icon name="chevron-up" size={14} />
                    </button>
                    <button type="button" class="icon-button" aria-label={`Descendre ${category}`} disabled={index === categories.length - 1} onclick={() => setDraft(moveCategory(categories, index, 1))}>
                      <Icon name="chevron-down" size={14} />
                    </button>
                    <button type="button" class="icon-button" aria-label={`Retirer ${category}`} data-testid="petitbac-category-remove" onclick={() => setDraft(categories.filter((_, at) => at !== index))}>
                      <Icon name="close" size={14} />
                    </button>
                  </span>
                {/if}
              </li>
            {/each}
          </ol>
          {#if hosting}
            <div class="category-add">
              {#if unused.length > 0}
                <label class="sr-only" for="petitbac-bank">Ajouter une catégorie de la liste</label>
                <select id="petitbac-bank" bind:value={bankPick} data-testid="petitbac-bank">
                  <option value="">Catégorie de la liste…</option>
                  {#each unused as name (name)}
                    <option value={name}>{name}</option>
                  {/each}
                </select>
                <button type="button" class="button-quiet ui-compact" disabled={bankPick === ""} onclick={() => addCategory(bankPick)}>Ajouter</button>
              {/if}
              <form
                class="custom"
                onsubmit={(event) => {
                  event.preventDefault();
                  addCategory(customDraft);
                }}
              >
                <label class="sr-only" for="petitbac-custom">Catégorie personnalisée</label>
                <input id="petitbac-custom" type="text" maxlength={CATEGORY_MAX_CHARS} placeholder="Catégorie personnalisée" bind:value={customDraft} data-testid="petitbac-custom" />
                <button type="submit" class="button-quiet ui-compact" disabled={cleanCategory(customDraft) === null} data-testid="petitbac-custom-add">Créer</button>
              </form>
            </div>
            {#if problem !== null}
              <p class="ui-hint warn" role="status" data-testid="petitbac-category-problem">{problem}</p>
            {/if}
            {#if changed}
              <div class="apply">
                <button type="button" class="button-primary ui-compact" disabled={problem !== null} data-testid="petitbac-categories-apply" onclick={applyCategories}>
                  Enregistrer les catégories
                </button>
                <button type="button" class="button-quiet ui-compact" onclick={() => (draft = null)}>Annuler</button>
              </div>
            {/if}
          {/if}
        </section>

        {#if hosting}
          <button type="button" class="button-primary start" disabled={changed} data-testid="petitbac-start" onclick={() => send({ type: "start" })}>
            <Icon name="play" size={14} /> Tirer la première lettre
          </button>
        {:else}
          <p class="ui-hint" role="status">L'hôte règle la partie puis tire la première lettre.</p>
        {/if}
      </section>
    {:else if view.phase === "playing" && round !== null && round.stage !== "review"}
      <section class="sheet play" aria-label={`Manche ${round.number}, lettre ${round.letter}`} data-testid="petitbac-play">
        <div class="letter-row">
          <span class="letter" class:spin={spinRound === round.number} aria-hidden="true" data-testid="petitbac-letter">{round.letter}</span>
          <div class="letter-text">
            <p class="kicker">Lettre de la manche</p>
            <p class="sr-only">Lettre {round.letter}</p>
            {#if round.stage === "countdown"}
              <p class="countdown" role="alert" data-testid="petitbac-countdown">
                <Icon name="alert" size={16} />
                Stop ! {nameOf(round.stopBy)} a fini : plus que <strong>{seconds ?? 0} s</strong>
              </p>
            {:else}
              <p class="lede">Une réponse par catégorie, qui commence par {round.letter}. Entrée passe à la ligne suivante.</p>
            {/if}
          </div>
        </div>

        {#if seated}
          <ol class="grid" data-testid="petitbac-grid">
            {#each round.categories as category, index (index)}
              {@const value = texts[index] ?? ""}
              {@const ok = value.trim() === "" || startsRight(value, round.letter)}
              <li class="line" class:warn={!ok}>
                <label for={`petitbac-answer-${index}`}>{category}</label>
                <input
                  id={`petitbac-answer-${index}`}
                  bind:this={inputs[index]}
                  type="text"
                  autocomplete="off"
                  spellcheck="false"
                  maxlength={ANSWER_MAX_CHARS}
                  {value}
                  aria-invalid={!ok}
                  aria-describedby={ok ? undefined : `petitbac-answer-warn-${index}`}
                  data-testid="petitbac-answer"
                  oninput={(event) => onAnswer(index, (event.currentTarget as HTMLInputElement).value)}
                  onfocus={() => (focused = index)}
                  onblur={() => {
                    focused = null;
                    flush();
                  }}
                  onkeydown={(event) => onKey(event, index)}
                />
                {#if !ok}
                  <span id={`petitbac-answer-warn-${index}`} class="hint">Ne commence pas par {round.letter}</span>
                {/if}
              </li>
            {/each}
          </ol>
          <div class="stop-row">
            <button
              type="button"
              class="stop"
              bind:this={stopButton}
              disabled={!full || round.stage === "countdown"}
              title={full ? "Tout le monde a encore 10 secondes" : "Remplissez toutes les catégories pour crier « Stop ! »"}
              data-testid="petitbac-bac"
              onclick={callStop}
            >
              Stop !
            </button>
            <p class="ui-hint">{full ? (view.solo ? "Validez pour arrêter le chrono." : "Les autres auront encore 10 secondes.") : "Remplissez toute la grille pour débloquer « Stop ! »."}</p>
          </div>
        {:else}
          <p class="ui-hint" role="status">Les joueurs remplissent leur grille. Les réponses apparaîtront à la correction.</p>
        {/if}

        {#if !view.solo}
          <ul class="progress" aria-label="Avancement des joueurs" data-testid="petitbac-progress">
            {#each view.players as player (player)}
              <li class:self={player === selfId}>
                <span class="who">{nameOf(player)}</span>
                <span class="filled">{round.filled[player] ?? 0}/{round.categories.length}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if round !== null && round.answers !== null && view.phase === "playing"}
      <section class="sheet review" aria-label={`Correction de la manche ${round.number}`} data-testid="petitbac-review">
        <div class="review-head">
          <span class="letter small" aria-hidden="true">{round.letter}</span>
          <div>
            <h3>Correction · manche {round.number}/{round.rounds}</h3>
            <p class="ui-hint">10 points : réponse unique · 5 : partagée · 0 : vide, hors lettre ou refusée. Contestez une réponse douteuse : la majorité tranche, l'égalité la garde.</p>
          </div>
          <span class="clock" role="timer" aria-label={`${seconds ?? 0} secondes de correction restantes`}>{seconds ?? 0} s</span>
        </div>
        <div class="table-wrap">
          <table class="answers" data-testid="petitbac-answers">
            <thead>
              <tr>
                <th scope="col">Catégorie</th>
                {#each round.answers as row (row.userId)}
                  <th scope="col">{nameOf(row.userId)}{row.userId === selfId ? " (vous)" : ""}</th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each round.categories as category, index (index)}
                <tr>
                  <th scope="row">{category}</th>
                  {#each round.answers as row (row.userId)}
                    {@const text = row.texts[index] ?? ""}
                    {@const points = row.points[index] ?? 0}
                    {@const contest = text === "" ? null : contestOf(index, text)}
                    <td class={pointsClass(points)} data-testid="petitbac-cell" data-points={points}>
                      <span class="answer">{text === "" ? "—" : text}</span>
                      <span class="points" aria-label={`${points} points`}>{points}</span>
                      {#if contest !== null}
                        <span class="flag" class:refused={contest.refused}>{contest.refused ? "refusée" : "contestée"}</span>
                      {:else if text !== "" && row.userId !== selfId && seated && points > 0 && !sharedAnswer(rowOf(selfId)?.texts[index], text)}
                        <button
                          type="button"
                          class="contest"
                          aria-label={`Contester « ${text} » de ${nameOf(row.userId)}`}
                          data-testid="petitbac-contest"
                          onclick={() => {
                            if (send({ type: "contest", category: index, user_id: row.userId })) {
                              playGameSound("petitbac.contest");
                            }
                          }}
                        >
                          Contester
                        </button>
                      {/if}
                    </td>
                  {/each}
                </tr>
              {/each}
              <tr class="totals">
                <th scope="row">Total</th>
                {#each round.answers as row (row.userId)}
                  <td>
                    <strong>{row.total}</strong>
                    {#if row.bonus > 0}
                      <span class="bonus">dont {row.bonus} de bonus</span>
                    {/if}
                  </td>
                {/each}
              </tr>
            </tbody>
          </table>
        </div>
        {#if round.contests.length > 0}
          <ul class="contests" aria-label="Contestations" data-testid="petitbac-contests">
            {#each round.contests as contest (contest.index)}
              {@const voter = selfId !== null && contest.voters.includes(selfId)}
              <li class:refused={contest.refused}>
                <span class="what">« {contest.text} » en {round.categories[contest.category] ?? "?"} · contestée par {nameOf(contest.by)}</span>
                <span class="tally">{contest.keep} pour · {contest.refuse} contre</span>
                {#if voter}
                  <span class="vote" role="group" aria-label="Votre vote">
                    <button type="button" class="button-quiet ui-compact" aria-pressed={contest.mine === true} data-testid="petitbac-vote-keep" onclick={() => vote(contest.index, true)}>
                      Valable
                    </button>
                    <button type="button" class="button-quiet ui-compact" aria-pressed={contest.mine === false} data-testid="petitbac-vote-refuse" onclick={() => vote(contest.index, false)}>
                      Refusée
                    </button>
                  </span>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
        {#if hosting}
          <button type="button" class="button-primary next" data-testid="petitbac-next" onclick={() => send({ type: "next" })}>
            {round.number >= round.rounds ? "Voir le classement" : "Manche suivante"}
          </button>
        {:else}
          <p class="ui-hint" role="status">{nameOf(session.host_id)} passe à la suite quand tout le monde a vérifié.</p>
        {/if}
      </section>
    {:else if view.phase === "match_over"}
      <section class="sheet over" aria-label="Résultats" data-testid="petitbac-over">
        <h3 class="masthead">Résultats</h3>
        <PartyPodium rows={podium} {selfId} {nameOf} testid="petitbac-podium" />
        {#if view.history.length > 0}
          <div class="table-wrap">
            <table class="answers history" data-testid="petitbac-history">
              <thead>
                <tr>
                  <th scope="col">Lettre</th>
                  {#each view.ranking as row (row.userId)}
                    <th scope="col">{nameOf(row.userId)}</th>
                  {/each}
                </tr>
              </thead>
              <tbody>
                {#each view.history as entry, index (index)}
                  <tr>
                    <th scope="row">{entry.letter}</th>
                    {#each view.ranking as row (row.userId)}
                      <td>{entry.points[row.userId] ?? 0}</td>
                    {/each}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
        {#if hosting}
          <div class="over-actions">
            <button type="button" class="button-primary" data-testid="petitbac-rematch" onclick={() => send({ type: "rematch" })}>
              <Icon name="replay" size={14} /> Rejouer
            </button>
            <button type="button" class="button-quiet" data-testid="petitbac-lobby-back" onclick={() => send({ type: "lobby" })}>Retour au salon d'attente</button>
          </div>
        {/if}
      </section>
    {/if}
  {/if}
</div>

<style>
  .room {
    --pb-paper: color-mix(in srgb, var(--rcord-surface-raised) 95%, var(--rcord-amber));
    --pb-paper-edge: var(--rcord-border-subtle);
    --pb-rule: var(--rcord-text-strong);
    --pb-ink: var(--rcord-text-strong);
    --pb-ink-soft: var(--rcord-text-muted);
    --pb-accent: var(--rcord-danger);
    --pb-accent-text: var(--rcord-text-danger);
    --pb-accent-ink: var(--rcord-text-on-accent);
    --pb-unique: var(--rcord-text-success);
    --pb-unique-bg: var(--rcord-bg-success-soft);
    --pb-shared: var(--rcord-text-warning);
    --pb-shared-bg: var(--rcord-bg-warning-soft);
    --pb-zero: var(--rcord-text-muted);
    --pb-zero-bg: var(--rcord-surface-inset);
    --pb-shadow: var(--rcord-scrim-soft);
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  .state {
    margin: auto;
    padding: 24px;
    text-align: center;
  }
  .banner {
    flex: none;
    margin: 8px 12px 0;
  }
  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .title {
    display: inline-flex;
    flex: 1 1 auto;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .round,
  .clock {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .clock.low {
    color: var(--rcord-text-danger);
    font-weight: var(--rcord-font-weight-bold);
  }
  .sheet {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: min(920px, calc(100% - 24px));
    margin: 12px auto;
    padding: 20px 24px;
    border: 1px solid var(--pb-paper-edge);
    border-top: 6px double var(--pb-rule);
    border-radius: 2px;
    background-color: var(--pb-paper);
    color: var(--pb-ink);
    box-shadow: 0 6px 20px var(--pb-shadow);
    box-sizing: border-box;
  }
  .masthead {
    margin: 0;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--pb-rule);
    font-family: Georgia, "Times New Roman", serif;
    font-size: 1.75rem;
    letter-spacing: 0.02em;
    text-align: center;
  }
  .lede {
    margin: 0;
    color: var(--pb-ink-soft);
    font-size: var(--rcord-font-size-sm);
  }
  .settings {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--pb-ink-soft);
    font-size: var(--rcord-font-size-xs);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--rcord-font-size-sm);
  }
  .categories h4 {
    margin: 0 0 8px;
    font-size: var(--rcord-font-size-sm);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .category-list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    counter-reset: category;
  }
  .category-list li {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 2px 0;
    border-bottom: 1px dotted var(--pb-paper-edge);
  }
  .category-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .category-actions {
    display: inline-flex;
  }
  .category-actions .icon-button {
    color: var(--pb-ink-soft);
  }
  .category-add,
  .custom,
  .apply,
  .over-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }
  .warn {
    color: var(--pb-accent-text);
  }
  .start {
    align-self: flex-start;
  }
  .letter-row,
  .review-head {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .review-head h3 {
    margin: 0 0 4px;
  }
  .review-head > div {
    flex: 1;
    min-width: 0;
  }
  .review-head .ui-hint {
    margin: 0;
    color: var(--pb-ink-soft);
  }
  .letter {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 84px;
    height: 84px;
    border: 3px solid var(--pb-rule);
    border-radius: 4px;
    background-color: var(--pb-ink);
    color: var(--pb-paper);
    font-family: Georgia, "Times New Roman", serif;
    font-size: 3.5rem;
    font-weight: var(--rcord-font-weight-bold);
    line-height: 1;
    animation: stamp 200ms cubic-bezier(0.2, 0, 0, 1);
  }
  .letter.spin {
    animation-delay: 900ms;
    animation-fill-mode: backwards;
  }
  .letter.small {
    width: 48px;
    height: 48px;
    font-size: 2rem;
  }
  .kicker {
    margin: 0;
    color: var(--pb-ink-soft);
    font-size: var(--rcord-font-size-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .countdown {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 4px 0 0;
    padding: 4px 10px;
    border-radius: 2px;
    background-color: var(--pb-accent);
    color: var(--pb-accent-ink);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
    animation: pulse 1s ease-in-out infinite;
  }
  .grid {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .line {
    display: grid;
    grid-template-columns: minmax(120px, 220px) minmax(0, 1fr);
    align-items: center;
    gap: 4px 12px;
    padding: 6px 0;
    border-bottom: 1px solid var(--pb-paper-edge);
  }
  .line label {
    font-family: Georgia, "Times New Roman", serif;
    font-weight: var(--rcord-font-weight-semibold);
  }
  .line input {
    min-width: 0;
    padding: 6px 8px;
    border: 0;
    border-bottom: 2px solid var(--pb-ink-soft);
    border-radius: 0;
    background-color: transparent;
    color: var(--pb-ink);
    font: inherit;
    font-size: var(--rcord-font-size-md);
  }
  .line input:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .line.warn input {
    border-bottom-color: var(--pb-accent);
  }
  .line .hint {
    grid-column: 2;
    color: var(--pb-accent-text);
    font-size: var(--rcord-font-size-xs);
  }
  .stop-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }
  .stop-row .ui-hint {
    margin: 0;
    color: var(--pb-ink-soft);
  }
  .stop {
    min-width: 120px;
    min-height: 44px;
    padding: 8px 20px;
    border: 2px solid var(--pb-rule);
    border-radius: 2px;
    background-color: var(--pb-accent);
    color: var(--pb-accent-ink);
    font-family: Georgia, "Times New Roman", serif;
    font-size: 1.25rem;
    font-weight: var(--rcord-font-weight-bold);
    cursor: pointer;
  }
  .stop:disabled {
    border-color: var(--pb-paper-edge);
    background-color: var(--pb-zero-bg);
    color: var(--pb-zero);
    cursor: not-allowed;
  }
  .stop:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .progress {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .progress li {
    display: inline-flex;
    gap: 6px;
    padding: 2px 8px;
    border: 1px solid var(--pb-paper-edge);
    border-radius: 2px;
    font-size: var(--rcord-font-size-xs);
  }
  .progress li.self {
    border-color: var(--pb-ink-soft);
  }
  .filled {
    font-variant-numeric: tabular-nums;
  }
  .table-wrap {
    max-width: 100%;
    overflow-x: auto;
  }
  .answers {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--rcord-font-size-sm);
  }
  .answers th,
  .answers td {
    padding: 6px 8px;
    border-bottom: 1px solid var(--pb-paper-edge);
    text-align: left;
    vertical-align: top;
  }
  .answers thead th {
    border-bottom: 2px solid var(--pb-rule);
    font-family: Georgia, "Times New Roman", serif;
  }
  .answers tbody th {
    font-weight: var(--rcord-font-weight-semibold);
    white-space: nowrap;
  }
  .answers td {
    min-width: 120px;
  }
  .answer {
    display: block;
    overflow-wrap: anywhere;
  }
  .points {
    display: inline-block;
    min-width: 24px;
    margin-top: 2px;
    padding: 0 6px;
    border-radius: 2px;
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  td.unique .points {
    background-color: var(--pb-unique-bg);
    color: var(--pb-unique);
  }
  td.shared .points {
    background-color: var(--pb-shared-bg);
    color: var(--pb-shared);
  }
  td.zero .points {
    background-color: var(--pb-zero-bg);
    color: var(--pb-zero);
  }
  .flag {
    margin-left: 6px;
    color: var(--pb-shared);
    font-size: var(--rcord-font-size-xs);
    font-style: italic;
  }
  .flag.refused {
    color: var(--pb-accent-text);
  }
  .contest {
    margin-left: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--pb-accent-text);
    font-size: var(--rcord-font-size-xs);
    text-decoration: underline;
    cursor: pointer;
  }
  .contest:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .totals td,
  .totals th {
    border-top: 2px solid var(--pb-rule);
    font-variant-numeric: tabular-nums;
  }
  .bonus {
    display: block;
    color: var(--pb-ink-soft);
    font-size: var(--rcord-font-size-xs);
  }
  .contests {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .contests li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-left: 3px solid var(--pb-shared);
    background-color: var(--pb-zero-bg);
  }
  .contests li.refused {
    border-left-color: var(--pb-accent);
  }
  .what {
    flex: 1 1 240px;
    min-width: 0;
  }
  .tally {
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .vote {
    display: inline-flex;
    gap: 6px;
  }
  .next {
    align-self: flex-end;
  }
  .history td {
    font-variant-numeric: tabular-nums;
  }
  @keyframes stamp {
    from {
      opacity: 0;
      transform: scale(1.25) rotate(-6deg);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @keyframes pulse {
    50% {
      opacity: 0.78;
    }
  }
  @media (max-width: 767px) {
    .sheet {
      padding: 14px 12px;
    }
    .line {
      grid-template-columns: minmax(0, 1fr);
    }
    .line .hint {
      grid-column: 1;
    }
    .letter {
      width: 64px;
      height: 64px;
      font-size: 2.6rem;
    }
  }
  .compact .sheet {
    width: calc(100% - 12px);
    padding: 10px;
  }
  @media (prefers-reduced-motion: reduce) {
    .letter,
    .countdown {
      animation: none;
    }
  }
</style>
