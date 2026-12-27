<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { sendGameAction } from "../../lib/activities";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { displayName } from "../../lib/format";
  import {
    CLUE_MAX_CHARS,
    CLUE_NUMBERS,
    CODENAMES_TIMERS,
    COLOR_LABELS,
    COOP_TURNS,
    TEAM_LABELS,
    canGiveClue,
    canGuess,
    cleanClue,
    clueNumberLabel,
    clueNumberValue,
    endingLine,
    lobbyProblem,
    parseCodenames,
    remainingSeconds,
    teamOf,
  } from "../../lib/games/codenamesView";
  import type { CodenamesCard, CodenamesOptions, Role, Team } from "../../lib/games/codenamesView";
  import { gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import { describeRejection, gameRecords, gameRejection } from "../../lib/games/gameSync";
  import { pickOptions, playersBadge } from "../../lib/games/lobbyKit";
  import type { PresetSpec } from "../../lib/games/lobbyKit";
  import { rememberLast } from "../../lib/games/lobbyStore";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ActivityLobbyShell from "./lobby/ActivityLobbyShell.svelte";
  import LobbyField from "./lobby/LobbyField.svelte";
  import LobbyPresets from "./lobby/LobbyPresets.svelte";
  import LobbyRoster from "./lobby/LobbyRoster.svelte";
  import LobbyStart from "./lobby/LobbyStart.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = { session: ActivitySession; compact: boolean };

  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let now = $state(Date.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  let clueWord = $state("");
  let clueNumber = $state("1");
  let seenReveals = -1;
  let seenKey: string | null = null;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view.kind === "codenames" ? parseCodenames(record.view.raw) : null);
  const board = $derived(view?.board ?? null);
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const amPlayer = $derived(session.participants.some((entry) => entry.user_id === selfId && entry.role === "player"));
  const present = $derived(session.participants.filter((entry) => entry.role === "player").length);
  const options = $derived<CodenamesOptions>(view?.options ?? { timer_s: 0, coop_turns: 9, announce: true });
  const giving = $derived(view !== null && canGiveClue(view));
  const guessing = $derived(view !== null && canGuess(view));
  const seconds = $derived(
    board === null || view === null || record === null ? null : remainingSeconds(board.deadlineMs, view.serverNow, now - record.receivedAt),
  );
  const problem = $derived(view === null ? null : lobbyProblem(view, present));
  const unseated = $derived(
    session.participants
      .filter((entry) => entry.role === "player" && !(view?.seats ?? []).some((seat) => seat.userId === entry.user_id && seat.team !== null))
      .map((entry) => entry.user_id),
  );
  const CODENAMES_SPEC: PresetSpec = {
    timer_s: { kind: "one", values: CODENAMES_TIMERS },
    coop_turns: { kind: "one", values: COOP_TURNS },
    announce: { kind: "flag" },
  };
  const lobbyRecap = $derived(
    `${view?.modeHint === "versus" ? "Deux équipes" : `Coopération en ${options.coop_turns} tours`} · ${options.timer_s === 0 ? "sans minuteur" : `${options.timer_s} s par étape`} · ${present} joueur${present > 1 ? "s" : ""}`,
  );
  const revealCount = $derived(board?.cards.filter((card) => card.revealed).length ?? 0);
  const clueError = $derived.by(() => {
    if (clueWord.trim() === "") {
      return null;
    }
    const word = cleanClue(clueWord);
    if (word === null) {
      return "Un seul mot de 2 à 24 lettres (trait d'union et apostrophe acceptés).";
    }
    const folded = fold(word);
    const clash = board?.cards.find((card) => !card.revealed && (fold(card.word) === folded || fold(card.word).includes(folded) || folded.includes(fold(card.word))));
    return clash === undefined ? null : `Trop proche de « ${clash.word} », encore caché sur la grille.`;
  });

  function fold(text: string): string {
    return text.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase("fr");
  }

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

  function configure(patch: Partial<CodenamesOptions>): void {
    send({ type: "configure", options: { ...options, ...patch } });
  }

  function startGame(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, "codenames", pickOptions({ ...options }, CODENAMES_SPEC));
    }
  }

  function seat(team: Team | null, role: Role): void {
    send({ type: "seat", team, role });
  }

  function submitClue(event: SubmitEvent): void {
    event.preventDefault();
    const word = cleanClue(clueWord);
    if (word === null || clueError !== null || !giving) {
      return;
    }
    if (send({ type: "clue", word, number: clueNumberValue(clueNumber) })) {
      clueWord = "";
    }
  }

  function picked(card: CodenamesCard): boolean {
    return selfId !== null && (board?.picks.get(card.index) ?? []).includes(selfId);
  }

  function cardDetail(card: CodenamesCard): string {
    const pickers = board?.picks.get(card.index) ?? [];
    const identity = card.color === null ? "" : `, ${card.revealed ? "" : "clé : "}${COLOR_LABELS[card.color]}`;
    const state = card.revealed ? ", révélée" : pickers.length > 0 ? `, ${pickers.length} pastille${pickers.length > 1 ? "s" : ""}` : "";
    return `${identity}${state}`;
  }

  function clueLine(): string {
    const clue = board?.clue ?? null;
    if (clue === null) {
      return "";
    }
    const left = clue.left === null ? "essais libres" : `${clue.left} essai${clue.left > 1 ? "s" : ""} restant${clue.left > 1 ? "s" : ""}`;
    return `« ${clue.word} » · ${clueNumberLabel(clue.number)} · ${left}`;
  }

  function turnLine(): string {
    if (board === null) {
      return "";
    }
    if (board.mode === "coop") {
      return board.stage === "clue" ? "Le robot Maître-Espion prépare un indice…" : "À vous de trouver les agents rouges.";
    }
    const side = TEAM_LABELS[board.turn];
    return board.stage === "clue" ? `Équipe ${side} : le Maître-Espion cherche un indice.` : `Équipe ${side} : les agents devinent.`;
  }

  $effect(() => {
    const count = revealCount;
    const current = board;
    untrack(() => {
      if (current === null) {
        seenReveals = -1;
        return;
      }
      if (seenReveals >= 0 && count > seenReveals) {
        const entry = current.history.at(-1) ?? null;
        const last = entry?.reveals.at(-1) ?? null;
        if (entry !== null && last !== null) {
          const word = current.cards[last.card]?.word ?? "";
          announce(`${nameOf(last.by)} révèle « ${word} » : ${COLOR_LABELS[last.color]}.`);
          playGameSound(
            last.color === "assassin"
              ? "codenames.assassin"
              : last.color === "neutral"
                ? "codenames.neutral"
                : last.color === entry.team
                  ? "codenames.ally"
                  : "codenames.enemy",
          );
        }
      }
      seenReveals = count;
    });
  });

  $effect(() => {
    const phase = view?.phase ?? "loading";
    const key = `${view?.match ?? 0}:${phase}:${board?.turn ?? ""}:${board?.stage ?? ""}`;
    untrack(() => {
      if (seenKey !== null && seenKey !== key && view !== null) {
        if (phase === "match_over" && board !== null) {
          const won = board.winner !== null && view.you?.team === board.winner;
          announce(board.winner === null ? `Partie terminée. ${endingLine(board.reason)}` : `L'équipe ${TEAM_LABELS[board.winner]} gagne. ${endingLine(board.reason)}`);
          playGameSound(won ? "game.win" : board.winner === null ? "game.draw" : "game.lose");
        } else if (phase === "playing" && board !== null) {
          announce(turnLine());
          const [, previousPhase, previousTurn, previousStage] = seenKey.split(":");
          if (previousPhase !== "playing") {
            playGameSound("game.start");
          } else if (previousTurn !== board.turn || previousStage !== board.stage) {
            const acting =
              view.you?.team === board.turn &&
              ((board.stage === "clue" && view.you.role === "spymaster") || (board.stage === "guess" && view.you.role === "agent"));
            playGameSound(
              acting ? "game.your_turn" : previousTurn !== board.turn ? "codenames.turn_end" : "codenames.clue",
            );
          }
        }
      }
      seenKey = key;
    });
  });

  $effect(() => {
    if (board?.deadlineMs === null || board?.deadlineMs === undefined || view?.phase !== "playing") {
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
</script>

<div class="room" class:compact bind:this={root} data-testid="codenames-room" data-phase={view?.phase ?? "loading"} data-mode={board?.mode ?? view?.modeHint ?? ""}>
  <p class="sr-only" aria-live="polite" data-testid="codenames-announcer">{announcement}</p>

  {#if view === null || record === null}
    <p class="ui-hint state" role="status" data-testid="codenames-loading">
      {online ? "Chargement de la partie…" : "Partie indisponible hors ligne : elle reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="codenames-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : la partie continue sur le serveur et reprendra ici exactement où elle en est.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="codenames-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    {#if view.phase === "lobby"}
      <ActivityLobbyShell
        game="codenames"
        title="Mots Codés"
        subtitle={view.modeHint === "versus"
          ? "Mode équipes : deux Maîtres-Espions guident leurs agents. Le premier camp qui retrouve tous ses agents gagne."
          : "Mode coopération (1 à 3 joueurs) : un robot Maître-Espion vous donne les indices, trouvez les 9 agents rouges avant la fin des tours."}
        badges={[
          { icon: "users", text: playersBadge(1, session.max_players) },
          { icon: view.modeHint === "versus" ? "flag" : "bot", text: view.modeHint === "versus" ? "Deux équipes" : "Coopération contre le robot", testid: "codenames-mode-hint" },
          { icon: "clock", text: options.timer_s === 0 ? "Sans minuteur" : `${options.timer_s} s par étape` },
        ]}
        testid="codenames-lobby"
        {compact}
        startable={hosting && online && problem === null}
        recap={lobbyRecap}
        salonTitle={view.modeHint === "versus" ? "Équipes" : "Agents"}
      >
        {#snippet tools()}
          <button
            type="button"
            class="icon-button"
            aria-pressed={$gameMuted}
            title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            aria-label={$gameMuted ? "Rétablir les sons du jeu" : "Couper les sons du jeu"}
            data-testid="codenames-mute"
            onclick={() => setGameMuted(!$gameMuted)}
          >
            <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
          </button>
        {/snippet}

        {#snippet presets()}
          <LobbyPresets game="codenames" current={{ ...options }} spec={CODENAMES_SPEC} editable={hosting && online} {selfId} apply={(patch) => configure(patch as Partial<CodenamesOptions>)} />
        {/snippet}

        {#snippet settings()}
          <div class="lobby-options" data-testid="codenames-options">
            <LobbyField label="Minuteur par étape" hint="Le temps de chaque indice puis de chaque série d'essais.">
              {#snippet children(labelId, hintId)}
                <RcordSegmented
                  value={options.timer_s}
                  options={CODENAMES_TIMERS.map((value) => ({ value, label: value === 0 ? "Illimité" : `${value} s`, testid: `codenames-timer-${value}` }))}
                  labelledby={labelId}
                  describedby={hintId}
                  disabled={!hosting || !online}
                  testid="codenames-timer"
                  onchange={(value: number) => configure({ timer_s: value })}
                />
              {/snippet}
            </LobbyField>
            {#if view.modeHint === "coop"}
              <LobbyField label="Tours en coopération">
                {#snippet children(labelId)}
                  <RcordSelect
                    value={options.coop_turns}
                    options={COOP_TURNS.map((value) => ({ value, label: `${value} tours` }))}
                    labelledby={labelId}
                    testid="codenames-coop-turns"
                    disabled={!hosting || !online}
                    onchange={(value: number) => configure({ coop_turns: value })}
                  />
                {/snippet}
              </LobbyField>
            {/if}
            <RcordSwitch
              checked={options.announce}
              label="Publier le résultat dans le salon"
              hint="Une carte de score est postée à la fin de la partie."
              testid="codenames-announce"
              disabled={!hosting || !online}
              onchange={(value) => configure({ announce: value })}
            />
          </div>
        {/snippet}

        {#snippet salon()}
          {#if view.modeHint === "versus"}
            <div class="teams">
              {#each ["red", "blue"] as const as team (team)}
                {@const side = teamOf(view, team)}
                <article class={`team ${team}`} aria-label={`Équipe ${TEAM_LABELS[team]}`} data-testid={`codenames-team-${team}`}>
                  <h4><span class={`badge ${team}`} aria-hidden="true"></span>Équipe {TEAM_LABELS[team]}</h4>
                  <p class="slot" data-testid={`codenames-spymaster-${team}`}>
                    <Icon name="key" size={14} />
                    <span class="role">Maître-Espion</span>
                    <span class="who">{side.spymaster === null ? "à désigner" : nameOf(side.spymaster.userId)}</span>
                  </p>
                  <ul class="agents" aria-label="Agents">
                    {#each side.agents as agent (agent.userId)}
                      <li>{nameOf(agent.userId)}{agent.userId === selfId ? " (vous)" : ""}</li>
                    {:else}
                      <li class="empty">Aucun agent pour l'instant</li>
                    {/each}
                  </ul>
                  {#if amPlayer}
                    <div class="seat-actions">
                      <button
                        type="button"
                        class="button-quiet ui-compact"
                        disabled={side.spymaster !== null && side.spymaster.userId !== selfId}
                        aria-pressed={view.you?.team === team && view.you.role === "spymaster"}
                        data-testid={`codenames-seat-${team}-spymaster`}
                        onclick={() => seat(team, "spymaster")}
                      >
                        Maître-Espion
                      </button>
                      <button
                        type="button"
                        class="button-quiet ui-compact"
                        aria-pressed={view.you?.team === team && view.you.role === "agent"}
                        data-testid={`codenames-seat-${team}-agent`}
                        onclick={() => seat(team, "agent")}
                      >
                        Agent
                      </button>
                    </div>
                  {/if}
                </article>
              {/each}
            </div>
            {#if unseated.length > 0}
              <p class="ui-hint" data-testid="codenames-unseated">
                Sans équipe : {unseated.map((userId) => nameOf(userId)).join(", ")}. Ils seront répartis au lancement.
              </p>
            {/if}
            {#if hosting}
              <div class="host-actions">
                <button type="button" class="button-secondary ui-compact" disabled={!online} data-testid="codenames-balance" onclick={() => send({ type: "balance" })}>
                  <Icon name="users" size={14} /> Équilibrer
                </button>
                <button
                  type="button"
                  class="button-secondary ui-compact"
                  title="Nouvelles équipes : ceux qui ont le moins souvent été Maîtres-Espions le deviennent."
                  disabled={!online}
                  data-testid="codenames-shuffle"
                  onclick={() => send({ type: "shuffle" })}
                >
                  <Icon name="refresh" size={14} /> Mélanger les équipes
                </button>
              </div>
            {/if}
          {:else}
            <p class="ui-hint coop" data-testid="codenames-coop-intro">
              <Icon name="bot" size={16} />
              Le robot choisit un indice par thème : retrouvez les agents rouges, évitez les passants et surtout l'assassin.
            </p>
            <LobbyRoster {session} {selfId} {nameOf} testid="codenames-lobby-players" heading="Agents" />
          {/if}
        {/snippet}

        {#snippet actions()}
          {#if hosting}
            {#if problem !== null}
              <p class="lobby-blocker" id="codenames-problem" role="status" data-testid="codenames-problem">{problem}</p>
            {/if}
            <LobbyStart
              label="Lancer la partie"
              disabled={!online}
              describedby={problem === null ? undefined : "codenames-problem"}
              testid="codenames-start"
              onclick={startGame}
            />
          {:else}
            <p class="lobby-blocker" role="status"><Icon name="hourglass" size={14} /> L'hôte lance la partie quand les équipes sont prêtes.</p>
          {/if}
        {/snippet}
      </ActivityLobbyShell>
    {:else if board !== null}
      <div class="table" data-turn={board.turn} data-stage={board.stage}>
        <header class="status">
          {#if board.mode === "versus"}
            {#each ["red", "blue"] as const as team (team)}
              <span class={`score ${team}`} class:active={board.turn === team && view.phase === "playing"} data-testid={`codenames-remaining-${team}`}>
                <span class={`badge ${team}`} aria-hidden="true"></span>
                <span class="label">{TEAM_LABELS[team]}</span>
                <span class="count">{board.remaining[team]}</span>
                <span class="sr-only">agents restants</span>
              </span>
            {/each}
          {:else}
            <span class="score red active" data-testid="codenames-remaining-red">
              <span class="badge red" aria-hidden="true"></span>
              <span class="label">Agents</span>
              <span class="count">{board.remaining.red}</span>
              <span class="sr-only">à trouver</span>
            </span>
            <span class="score turns" data-testid="codenames-turns-left">
              <Icon name="hourglass" size={14} />
              <span class="count">{board.turnsLeft ?? 0}</span>
              <span class="label">tour{(board.turnsLeft ?? 0) > 1 ? "s" : ""}</span>
            </span>
          {/if}
          <p class="turn" data-testid="codenames-turn">
            {view.phase === "match_over" ? (board.winner === null ? "Partie terminée" : `Victoire de l'équipe ${TEAM_LABELS[board.winner]}`) : turnLine()}
          </p>
          {#if seconds !== null && view.phase === "playing"}
            <span class="clock" class:low={seconds <= 10} role="timer" aria-label={`${seconds} secondes restantes`} data-testid="codenames-clock">
              <Icon name="clock" size={14} />
              {seconds} s
            </span>
          {/if}
          <button
            type="button"
            class="icon-button"
            aria-pressed={$gameMuted}
            title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            aria-label={$gameMuted ? "Rétablir les sons du jeu" : "Couper les sons du jeu"}
            onclick={() => setGameMuted(!$gameMuted)}
          >
            <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
          </button>
        </header>

        {#if view.phase === "playing"}
          <div class="clue-zone">
            {#if board.clue !== null}
              <p class="clue" data-testid="codenames-clue">
                <span class="clue-word">{board.clue.word}</span>
                <span class="clue-number">{clueNumberLabel(board.clue.number)}</span>
                <span class="clue-left">{clueLine()}</span>
              </p>
            {:else if giving}
              <form class="clue-form" data-rcord-protected="compose" onsubmit={submitClue} data-testid="codenames-clue-form">
                <label class="sr-only" for="codenames-clue-word">Indice</label>
                <input
                  id="codenames-clue-word"
                  type="text"
                  maxlength={CLUE_MAX_CHARS}
                  autocomplete="off"
                  spellcheck="false"
                  placeholder="Votre indice en un mot"
                  bind:value={clueWord}
                  aria-invalid={clueError !== null}
                  aria-describedby="codenames-clue-help"
                  data-testid="codenames-clue-word"
                />
                <RcordSelect
                  id="codenames-clue-number"
                  bind:value={clueNumber}
                  options={CLUE_NUMBERS.map((choice) => ({ value: choice, label: choice === "inf" ? "∞" : choice }))}
                  label="Nombre de mots liés"
                  compact
                  testid="codenames-clue-number"
                />
                <button type="submit" class="button-primary" disabled={cleanClue(clueWord) === null || clueError !== null} data-testid="codenames-clue-send">
                  Donner l'indice
                </button>
                <p id="codenames-clue-help" class="clue-help" class:error={clueError !== null}>
                  {clueError ?? "Un mot et un nombre : vos agents auront ce nombre d'essais, plus un. 0 et ∞ laissent les essais libres."}
                </p>
              </form>
            {:else}
              <p class="ui-hint waiting" role="status">{turnLine()}</p>
            {/if}
          </div>
        {:else}
          <div class="ending" role="status" data-testid="codenames-ending">
            <p class="ending-title">
              {board.winner === null ? "Partie terminée" : `L'équipe ${TEAM_LABELS[board.winner]} l'emporte`}
            </p>
            <p class="ui-hint">{endingLine(board.reason)} La clé complète est maintenant visible.</p>
          </div>
        {/if}

        <div class="layout">
          <div class="grid" role="group" aria-label="Grille des 25 mots" data-testid="codenames-grid" data-key={board.key ? "true" : "false"}>
            {#each board.cards as card (card.index)}
              {@const pickers = board.picks.get(card.index) ?? []}
              <div class="cell">
                <button
                  type="button"
                  class={`card ${card.color ?? "hidden"}`}
                  class:revealed={card.revealed}
                  class:keyed={!card.revealed && card.color !== null}
                  class:mine={picked(card)}
                  disabled={!guessing || card.revealed}
                  aria-pressed={guessing && !card.revealed ? picked(card) : undefined}
                  data-testid="codenames-card"
                  data-index={card.index}
                  data-color={card.color ?? ""}
                  data-revealed={card.revealed ? "true" : "false"}
                  onclick={() => {
                    if (send({ type: "pick", card: card.index })) {
                      playGameSound("codenames.mark");
                    }
                  }}
                >
                  <span class="face front">
                    {#if card.color !== null && !card.revealed}
                      <span class={`tab ${card.color}`} aria-hidden="true">
                        <svg viewBox="0 0 12 12" width="12" height="12">
                          {#if card.color === "red"}
                            <circle cx="6" cy="6" r="4.2" />
                          {:else if card.color === "blue"}
                            <path d="M6 1.2 10.8 6 6 10.8 1.2 6z" />
                          {:else if card.color === "assassin"}
                            <path d="M2.2 2.2 9.8 9.8M9.8 2.2 2.2 9.8" />
                          {:else}
                            <path d="M2 6h8" />
                          {/if}
                        </svg>
                      </span>
                    {/if}
                    <span class="word">{card.word}</span>
                    <span class="sr-only">{cardDetail(card)}</span>
                    {#if pickers.length > 0}
                      <span class="pips" aria-hidden="true">
                        {#each pickers.slice(0, 4) as picker (picker)}
                          <span class="pip" class:self={picker === selfId} title={nameOf(picker)}>{nameOf(picker).slice(0, 1).toUpperCase()}</span>
                        {/each}
                      </span>
                    {/if}
                  </span>
                  <span class={`face back ${card.color ?? "neutral"}`} aria-hidden="true">
                    <svg class="mark" viewBox="0 0 12 12" width="22" height="22">
                      {#if card.color === "red"}
                        <circle cx="6" cy="6" r="4.2" />
                      {:else if card.color === "blue"}
                        <path d="M6 1.2 10.8 6 6 10.8 1.2 6z" />
                      {:else if card.color === "assassin"}
                        <path d="M2.2 2.2 9.8 9.8M9.8 2.2 2.2 9.8" />
                      {:else}
                        <path d="M2 6h8" />
                      {/if}
                    </svg>
                    <span class="word">{card.word}</span>
                  </span>
                </button>
                {#if guessing && picked(card) && !card.revealed}
                  <button
                    type="button"
                    class="confirm"
                    aria-label={`Révéler « ${card.word} »`}
                    data-testid="codenames-reveal"
                    onclick={() => send({ type: "reveal", card: card.index })}
                  >
                    Révéler
                  </button>
                {/if}
              </div>
            {/each}
          </div>

          <aside class="side" aria-label="Historique des indices">
            {#if guessing}
              <button type="button" class="button-quiet end-turn" data-testid="codenames-pass" onclick={() => send({ type: "pass" })}>
                Terminer le tour
              </button>
            {/if}
            <h3>Indices</h3>
            <ol class="history" data-testid="codenames-history">
              {#each [...board.history].reverse() as entry, index (board.history.length - index)}
                <li class={entry.team}>
                  <span class={`badge ${entry.team}`} aria-hidden="true"></span>
                  <span class="entry-clue">{entry.word} · {clueNumberLabel(entry.number)}</span>
                  {#if entry.reveals.length > 0}
                    <span class="entry-reveals">
                      {entry.reveals.map((reveal) => `${board.cards[reveal.card]?.word ?? ""} (${COLOR_LABELS[reveal.color]})`).join(", ")}
                    </span>
                  {/if}
                </li>
              {:else}
                <li class="empty">Aucun indice pour l'instant.</li>
              {/each}
            </ol>
            {#if hosting}
              <div class="host-end">
                {#if view.phase === "playing"}
                  <TwoStepButton label="Arrêter la partie" confirmLabel="Confirmer l'arrêt" testid="codenames-stop" onconfirm={() => send({ type: "stop" })} />
                {:else}
                  <button type="button" class="button-primary ui-compact" data-testid="codenames-rematch" onclick={() => send({ type: "rematch" })}>
                    <Icon name="replay" size={14} /> Rejouer
                  </button>
                  {#if board.mode === "versus"}
                    <button type="button" class="button-quiet ui-compact" data-testid="codenames-reshuffle" onclick={() => send({ type: "shuffle" })}>
                      <Icon name="refresh" size={14} /> Mélanger les équipes
                    </button>
                  {/if}
                  <button type="button" class="button-quiet ui-compact" data-testid="codenames-lobby-back" onclick={() => send({ type: "lobby" })}>
                    Retour au salon d'attente
                  </button>
                {/if}
              </div>
            {/if}
          </aside>
        </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .room {
    --cn-desk: color-mix(in srgb, var(--rcord-surface-inset) 82%, var(--rcord-amber));
    --cn-card: color-mix(in srgb, var(--rcord-surface-raised) 88%, var(--rcord-amber));
    --cn-card-edge: color-mix(in srgb, var(--rcord-border-strong) 65%, var(--rcord-amber));
    --cn-card-shade: color-mix(in srgb, var(--rcord-surface-raised) 74%, var(--rcord-amber));
    --cn-ink: var(--rcord-text-strong);
    --cn-ink-reverse: var(--rcord-surface-raised);
    --cn-red: #b83a33;
    --cn-red-edge: #7f231e;
    --cn-blue: #2c5fb3;
    --cn-blue-edge: #1b3d78;
    --cn-neutral: color-mix(in srgb, var(--rcord-surface-inset) 68%, var(--rcord-amber));
    --cn-neutral-edge: color-mix(in srgb, var(--rcord-text-muted) 75%, var(--rcord-amber));
    --cn-assassin: #1f1d1a;
    --cn-assassin-edge: #000000;
    --cn-light-ink: #fbf7ee;
    --cn-shadow: var(--rcord-scrim-soft);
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
  .teams {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .team {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-top: 4px solid var(--cn-red);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .team.blue {
    border-top-color: var(--cn-blue);
  }
  .team h4 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--rcord-text-strong);
  }
  .badge {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background-color: var(--cn-red);
    box-shadow: inset 0 0 0 2px var(--cn-red-edge);
  }
  .badge.blue {
    border-radius: 2px;
    background-color: var(--cn-blue);
    box-shadow: inset 0 0 0 2px var(--cn-blue-edge);
    transform: rotate(45deg) scale(0.85);
  }
  .slot {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-normal);
  }
  .slot .role {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .slot .who {
    overflow: hidden;
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .agents {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .agents li {
    padding: 2px 8px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
  }
  .agents li.empty {
    background-color: transparent;
    color: var(--rcord-text-muted);
  }
  .seat-actions,
  .host-actions,
  .host-end {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .coop {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .lobby-options {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .lobby-blocker {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 420px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  .table {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 10px 12px 14px;
  }
  .status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .score {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-pill);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .score.active {
    border-color: var(--rcord-border-strong);
    background-color: var(--rcord-state-hover);
  }
  .score .count {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
  }
  .turn {
    flex: 1 1 200px;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .clock {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
  }
  .clock.low {
    color: var(--rcord-text-danger);
    font-weight: var(--rcord-font-weight-bold);
  }
  .clue-zone,
  .ending {
    flex: none;
  }
  .clue {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 10px;
    margin: 0;
    padding: 8px 12px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--cn-card);
    color: var(--cn-ink);
    box-shadow: 0 1px 0 var(--cn-card-edge);
  }
  .clue-word {
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .clue-number {
    min-width: 28px;
    padding: 0 8px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--cn-ink);
    color: var(--cn-ink-reverse);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .clue-left {
    font-size: var(--rcord-font-size-sm);
  }
  .clue-form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .clue-form input {
    flex: 1 1 200px;
    min-width: 0;
  }
  .clue-help {
    flex-basis: 100%;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .clue-help.error {
    color: var(--rcord-text-danger);
  }
  .waiting {
    margin: 0;
  }
  .ending-title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-bold);
  }
  .ending .ui-hint {
    margin: 2px 0 0;
  }
  .layout {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(0, 1fr) 240px;
    gap: 12px;
    min-height: 0;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    align-content: start;
    gap: 8px;
    padding: 12px;
    border-radius: var(--rcord-radius-lg);
    background-color: var(--cn-desk);
    background-image: repeating-linear-gradient(90deg, color-mix(in srgb, var(--rcord-text-strong) 4%, transparent) 0 2px, transparent 2px 9px);
    perspective: 900px;
  }
  .cell {
    position: relative;
    min-width: 0;
  }
  .card {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 8 / 5;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--cn-ink);
    cursor: pointer;
    transform-style: preserve-3d;
    transition: transform 240ms cubic-bezier(0.2, 0, 0, 1);
  }
  .card:disabled {
    cursor: default;
  }
  .card:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .card.revealed {
    transform: rotateY(180deg);
  }
  .face {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px 6px;
    overflow: hidden;
    border-radius: inherit;
    backface-visibility: hidden;
    box-sizing: border-box;
  }
  .front {
    border: 1px solid var(--cn-card-edge);
    background-color: var(--cn-card);
    background-image: linear-gradient(180deg, transparent 58%, var(--cn-card-shade) 58% 60%, transparent 60%);
    box-shadow: 0 2px 0 var(--cn-card-edge), 0 4px 10px var(--cn-shadow);
  }
  .card:not(:disabled):hover .front {
    box-shadow: 0 3px 0 var(--cn-card-edge), 0 8px 16px var(--cn-shadow);
    transform: translateY(-1px);
  }
  .card.mine .front {
    outline: 3px solid var(--rcord-accent);
    outline-offset: -3px;
  }
  .card.keyed.red .front {
    box-shadow: inset 6px 0 0 var(--cn-red), 0 2px 0 var(--cn-card-edge);
  }
  .card.keyed.blue .front {
    box-shadow: inset 6px 0 0 var(--cn-blue), 0 2px 0 var(--cn-card-edge);
  }
  .card.keyed.assassin .front {
    box-shadow: inset 6px 0 0 var(--cn-assassin), 0 2px 0 var(--cn-card-edge);
  }
  .word {
    max-width: 100%;
    overflow: hidden;
    font-size: clamp(0.66rem, 1.15vw, 0.95rem);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: 0.04em;
    text-overflow: ellipsis;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .tab {
    position: absolute;
    top: 4px;
    right: 4px;
    display: flex;
  }
  .tab svg,
  .mark {
    fill: currentColor;
    stroke: currentColor;
    stroke-width: 2;
  }
  .tab svg {
    stroke: var(--cn-ink);
    stroke-width: 1.5;
    paint-order: stroke;
  }
  .tab.red {
    color: var(--cn-red);
  }
  .tab.blue {
    color: var(--cn-blue);
  }
  .tab.neutral {
    color: var(--cn-neutral-edge);
  }
  .tab.assassin {
    color: var(--cn-assassin);
  }
  .back {
    flex-direction: column;
    gap: 2px;
    border: 1px solid var(--cn-neutral-edge);
    background-color: var(--cn-neutral);
    color: var(--cn-ink);
    transform: rotateY(180deg);
  }
  .back.red {
    border-color: var(--cn-red-edge);
    background-color: var(--cn-red);
    background-image: repeating-linear-gradient(45deg, color-mix(in srgb, var(--cn-light-ink) 12%, transparent) 0 4px, transparent 4px 9px);
    color: var(--cn-light-ink);
  }
  .back.blue {
    border-color: var(--cn-blue-edge);
    background-color: var(--cn-blue);
    background-image: radial-gradient(color-mix(in srgb, var(--cn-light-ink) 16%, transparent) 1.4px, transparent 1.6px);
    background-size: 8px 8px;
    color: var(--cn-light-ink);
  }
  .back.assassin {
    border-color: var(--cn-assassin-edge);
    background-color: var(--cn-assassin);
    background-image: repeating-linear-gradient(45deg, color-mix(in srgb, var(--cn-light-ink) 8%, transparent) 0 2px, transparent 2px 6px), repeating-linear-gradient(-45deg, color-mix(in srgb, var(--cn-light-ink) 8%, transparent) 0 2px, transparent 2px 6px);
    color: var(--cn-light-ink);
  }
  .back .word {
    font-size: clamp(0.58rem, 0.9vw, 0.78rem);
    opacity: 0.92;
  }
  .mark {
    fill: none;
    stroke-width: 1.6;
  }
  .back.red .mark,
  .back.blue .mark {
    fill: currentColor;
  }
  .pips {
    position: absolute;
    bottom: 4px;
    left: 4px;
    display: flex;
    gap: 2px;
  }
  .pip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background-color: var(--cn-ink);
    color: var(--cn-ink-reverse);
    font-size: 0.6rem;
    font-weight: var(--rcord-font-weight-bold);
  }
  .pip.self {
    background-color: var(--rcord-accent);
    color: var(--rcord-text-on-accent);
  }
  .confirm {
    position: absolute;
    right: 4px;
    bottom: 4px;
    z-index: 1;
    padding: 2px 8px;
    border: 0;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-accent);
    color: var(--rcord-text-on-accent);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
  }
  .confirm:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    min-height: 0;
  }
  .side h3 {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .history {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .history li {
    display: grid;
    grid-template-columns: 12px minmax(0, 1fr);
    align-items: center;
    gap: 2px 8px;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .history li.empty {
    display: block;
    color: var(--rcord-text-muted);
  }
  .entry-clue {
    font-weight: var(--rcord-font-weight-semibold);
    text-transform: uppercase;
  }
  .entry-reveals {
    grid-column: 2;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .end-turn {
    align-self: stretch;
  }
  @media (max-width: 767px) {
    .teams,
    .layout {
      grid-template-columns: minmax(0, 1fr);
    }
    .grid {
      gap: 5px;
      padding: 6px;
    }
    .card {
      aspect-ratio: 5 / 4;
    }
    .word {
      font-size: 0.58rem;
      letter-spacing: 0;
    }
  }
  .compact .layout {
    grid-template-columns: minmax(0, 1fr);
  }
  .compact .side {
    display: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .card,
    .front {
      transition: none;
    }
    .card:not(:disabled):hover .front {
      transform: none;
    }
  }
</style>
