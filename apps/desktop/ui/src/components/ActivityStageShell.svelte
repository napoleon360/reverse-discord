<script lang="ts">
  import { trapDepth } from "../lib/a11y";
  import { onMount, untrack } from "svelte";
  import {
    describeActivityError,
    endActivity,
    inviteToActivity,
    joinActivity,
    leaveActivity,
    updateActivity,
  } from "../lib/activities";
  import type { ActivityPatch } from "../lib/activities";
  import { activitySessions, activityStageLayout } from "../lib/activityState";
  import type { ActivityPhase, ActivitySession } from "../lib/activityState";
  import type { Id } from "../lib/api";
  import type { BridgeLayout } from "../lib/embeddedBridge";
  import {
    CODENAMES_ACTIVITY,
    GARTIC_ACTIVITY,
    PETITBAC_ACTIVITY,
    POKER_ACTIVITY,
    SKETCH_ACTIVITY,
    TRIVIA_ACTIVITY,
    gameRecords,
    isGameActivity,
    seatedIn,
  } from "../lib/games/gameSync";
  import { displayName } from "../lib/format";
  import { fetchStatsEnabled } from "../lib/activityStats";
  import { STATS_UPDATE_EVENT, rankedGame } from "../lib/activityStatsView";
  import { FullscreenSwitch } from "../lib/fullscreen";
  import { idleChrome } from "../lib/idleChrome";
  import { onDispatch } from "../lib/panels";
  import type { FullscreenMode } from "../lib/fullscreen";
  import type { BoardTarget } from "../lib/panels";
  import { MANAGE_CHANNELS, grantsAny } from "../lib/permissions";
  import { app, dmTitle, findUser, guildPermissions } from "../lib/store";
  import { playGameSound, preloadActivity } from "../lib/games/gameSounds";
  import { pushToast } from "../lib/toasts";
  import { gameIconOf } from "../lib/gameIcons";
  import GameIcon from "./GameIcon.svelte";
  import Icon from "./Icon.svelte";

  type Props = { sessionId: Id };

  const PLAYERS_CEILING = 25;
  const PHASES: Record<ActivityPhase, string> = {
    lobby: "Salon d'attente",
    playing: "En cours",
    finished: "Terminée",
  };

  const loadBoard = () => import("./WhiteboardRoom.svelte");
  const loadFrame = () => import("./EmbeddedActivityFrame.svelte");
  const loadGame = () => import("./activities/GameRoom.svelte");
  const loadSketch = () => import("./activities/SketchRoom.svelte");
  const loadTrivia = () => import("./activities/TriviaRoom.svelte");
  const loadPoker = () => import("./activities/PokerRoom.svelte");
  const loadLeaderboard = () => import("./activities/ActivityLeaderboard.svelte");
  const loadCodenames = () => import("./activities/CodenamesRoom.svelte");
  const loadGartic = () => import("./activities/GarticRoom.svelte");
  const loadPetitBac = () => import("./activities/PetitBacRoom.svelte");

  let { sessionId }: Props = $props();

  let root = $state<HTMLElement | null>(null);
  let layout = $state<BridgeLayout>($activityStageLayout);
  let rosterOpen = $state(false);
  let busy = $state(false);
  let notice = $state<string | null>(null);
  let origin = $state<string | null>(null);
  let seatsDraft = $state("");
  let screenMode = $state<FullscreenMode>("off");
  let tab = $state<"game" | "board">("game");
  let statsEnabled = $state<boolean | null>(null);
  let statsGuild: Id | null = null;
  const screen = new FullscreenSwitch((mode) => {
    screenMode = mode;
    if (mode === "off" && layout === "fullscreen") {
      layout = "focused";
    }
  });

  let kept: ActivitySession | null = null;

  const session = $derived.by((): ActivitySession | null => {
    const live = $activitySessions[sessionId] ?? null;
    if (live !== null) {
      kept = live;
    }
    return live ?? kept;
  });
  const selfId = $derived($app.user?.id ?? null);
  const seat = $derived(session?.participants.find((entry) => entry.user_id === selfId) ?? null);
  const players = $derived(session?.participants.filter((entry) => entry.role === "player").length ?? 0);
  const spectators = $derived((session?.participants.length ?? 0) - players);
  let seenPlayers: { id: Id; players: Set<Id> } | null = null;

  $effect(() => {
    const current = session;
    untrack(() => {
      if (current === null) {
        seenPlayers = null;
        return;
      }
      const present = new Set(current.participants.filter((entry) => entry.role === "player").map((entry) => entry.user_id));
      const arrived =
        seenPlayers !== null && seenPlayers.id === current.session_id
          ? [...present].filter((userId) => !seenPlayers?.players.has(userId) && userId !== selfId)
          : [];
      if (arrived.length > 0 && current.state === "lobby" && isGameActivity(current.activity_id)) {
        playGameSound("game.lobby_join");
      }
      seenPlayers = { id: current.session_id, players: present };
    });
  });

  $effect(() => {
    const activityId = session?.activity_id;
    if (activityId !== undefined) {
      untrack(() => preloadActivity(activityId));
    }
  });
  const hosting = $derived(session !== null && session.host_id === selfId);
  const moderating = $derived(
    session !== null &&
      typeof session.guild_id === "string" &&
      session.guild_id === $app.activeGuildId &&
      grantsAny(guildPermissions($app), MANAGE_CHANNELS),
  );
  const board = $derived(session?.activity_id === "rcord:whiteboard");
  const gameGlyph = $derived(session === null ? null : gameIconOf(session.activity_id));
  const embedded = $derived(session?.activity_id.startsWith("app:") === true);
  const game = $derived(session !== null && isGameActivity(session.activity_id));
  const gamePhase = $derived(session === null ? null : ($gameRecords[session.session_id]?.view.phase ?? null));
  const seatLocked = $derived(game && seat?.role === "player" && (gamePhase === "playing" || gamePhase === "round_over"));
  const forfeits = $derived(
    seatLocked && session !== null && seatedIn($gameRecords[session.session_id]?.view, selfId),
  );
  const gameLive = $derived(game && (gamePhase === "playing" || gamePhase === "round_over"));
  let armed = $state<"leave" | "end" | null>(null);
  const rankedGuild = $derived(
    game && session !== null && typeof session.guild_id === "string" && rankedGame(session.activity_id) ? session.guild_id : null,
  );
  const boardTab = $derived(
    rankedGuild !== null && statsEnabled === true && layout !== "pip" && (gamePhase === "lobby" || gamePhase === "match_over"),
  );

  async function loadStats(guildId: Id): Promise<void> {
    try {
      const enabled = await fetchStatsEnabled(guildId);
      if (statsGuild === guildId) {
        statsEnabled = enabled;
      }
    } catch {
      if (statsGuild === guildId) {
        statsEnabled = false;
      }
    }
  }

  $effect(() => {
    const guildId = rankedGuild;
    if (guildId !== statsGuild) {
      statsGuild = guildId;
      statsEnabled = null;
      if (guildId !== null) {
        void loadStats(guildId);
      }
    }
  });

  $effect(() => {
    if (!boardTab && tab === "board") {
      tab = "game";
    }
  });
  const boardTarget = $derived.by((): BoardTarget | null => {
    if (session === null) {
      return null;
    }
    return {
      channelId: session.channel_id,
      dmId: session.guild_id ? null : session.channel_id,
      guildId: session.guild_id ?? null,
      title: placeTitle,
    };
  });
  const placeTitle = $derived.by(() => {
    if (session === null) {
      return "";
    }
    const channel = $app.channels.find((entry) => entry.id === session.channel_id);
    if (channel !== undefined) {
      return channel.kind === "text" ? `#${channel.name}` : channel.name;
    }
    const dm = $app.dms.find((entry) => entry.id === session.channel_id);
    return dm === undefined ? "Conversation" : dmTitle($app, dm);
  });

  function nameOf(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  async function act(work: () => Promise<string | null | void>, fallback: string): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    notice = null;
    try {
      notice = (await work()) ?? null;
    } catch (failure) {
      notice = describeActivityError(failure, fallback);
    } finally {
      busy = false;
    }
  }

  function invite(): Promise<void> {
    return act(async () => {
      const posted = await inviteToActivity(sessionId);
      return posted
        ? `Invitation publiée dans ${placeTitle}.`
        : "L'invitation n'a pas pu être publiée dans ce salon : vérifiez que vous pouvez y écrire.";
    }, "Invitation impossible pour le moment.");
  }

  function switchRole(): Promise<void> {
    return act(async () => {
      if (seat !== null) {
        await joinActivity(sessionId, seat.role === "player" ? "spectator" : "player");
      }
    }, "Changement de rôle impossible.");
  }

  function leave(confirmed = false): Promise<void> {
    if (forfeits && !confirmed) {
      armed = "leave";
      return Promise.resolve();
    }
    armed = null;
    return act(async () => {
      await exitFullscreen();
      await leaveActivity(sessionId);
    }, "Impossible de quitter l'activité : réessayez.");
  }

  function end(confirmed = false): Promise<void> {
    if (gameLive && !confirmed) {
      armed = "end";
      return Promise.resolve();
    }
    armed = null;
    return act(async () => {
      await exitFullscreen();
      await endActivity(sessionId);
    }, "Impossible de terminer l'activité.");
  }

  function change(patch: ActivityPatch, fallback: string): Promise<void> {
    return act(() => updateActivity(sessionId, patch), fallback);
  }

  function stepSeats(delta: number): void {
    const floor = Math.max(1, players);
    const base = Number.isInteger(Number(seatsDraft)) && seatsDraft !== "" ? Number(seatsDraft) : (session?.max_players ?? floor);
    seatsDraft = String(Math.min(PLAYERS_CEILING, Math.max(floor, base + delta)));
  }

  function applySeats(event: SubmitEvent): void {
    event.preventDefault();
    const wanted = Number(seatsDraft);
    if (!Number.isInteger(wanted) || wanted < Math.max(1, players) || wanted > PLAYERS_CEILING) {
      notice = `Indiquez un nombre de joueurs entre ${Math.max(1, players)} et ${PLAYERS_CEILING}.`;
      return;
    }
    void change({ max_players: wanted }, "Ce nombre de joueurs est refusé pour cette activité.");
  }

  async function exitFullscreen(): Promise<void> {
    await screen.exit();
  }

  async function toggleFullscreen(): Promise<void> {
    if (layout === "fullscreen") {
      await exitFullscreen();
      layout = "focused";
      return;
    }
    layout = "fullscreen";
    rosterOpen = false;
    if (root !== null) {
      await screen.enter(root);
    }
  }

  async function togglePip(): Promise<void> {
    if (layout === "pip") {
      layout = "focused";
      return;
    }
    await exitFullscreen();
    rosterOpen = false;
    layout = "pip";
  }

  function onFullscreenChange(): void {
    screen.sync();
  }

  function onEscape(event: KeyboardEvent): void {
    if (trapDepth() === 0) {
      screen.escape(event);
    }
  }

  $effect(() => {
    if (session !== null && seatsDraft === "") {
      seatsDraft = String(session.max_players);
    }
  });

  onMount(() => {
    document.addEventListener("fullscreenchange", onFullscreenChange);
    window.addEventListener("keydown", onEscape);
    const stopStats = onDispatch((event, payload) => {
      if (event === STATS_UPDATE_EVENT && statsGuild !== null && payload.guild_id === statsGuild && typeof payload.enabled === "boolean") {
        statsEnabled = payload.enabled;
      }
    });
    return () => {
      stopStats();
      document.removeEventListener("fullscreenchange", onFullscreenChange);
      window.removeEventListener("keydown", onEscape);
      void screen.exit();
    };
  });

  function leftBy(reason: string): void {
    pushToast({ title: session?.name ?? "Activité", body: reason, tone: "info", action: null });
    void leave();
  }
</script>

{#if session !== null && seat !== null}
  {#if layout === "focused"}
    <div class="scrim" aria-hidden="true"></div>
  {/if}
  <section
    class="stage"
    class:game
    class:pip={layout === "pip"}
    class:full={layout === "fullscreen"}
    class:window={screenMode === "window"}
    aria-label={`Activité ${session.name}`}
    data-fullscreen={layout === "fullscreen" ? screenMode : "off"}
    use:idleChrome={{ active: layout === "fullscreen" }}
    data-testid="activity-stage"
    data-layout={layout}
    data-session={session.session_id}
    data-activity={session.activity_id}
    data-role={seat.role}
    data-players={players}
    data-spectators={spectators}
    data-host={session.host_id}
    data-phase={session.state}
    bind:this={root}
  >
    <header class="bar" data-fullscreen-bar={layout === "fullscreen" ? "" : undefined}>
      <span class="mark" aria-hidden="true">{#if gameGlyph !== null}<GameIcon name={gameGlyph} size={18} />{:else}<Icon name={board ? "pencil" : "gamepad"} size={18} />{/if}</span>
      <div class="titles">
        <h2 data-testid="activity-stage-title">{session.name}</h2>
        <p>
          <span>{placeTitle}</span>
          {#if !board}
            <span class="dot" aria-hidden="true">·</span>
            <span data-testid="activity-stage-phase">{PHASES[session.state]}</span>
          {/if}
        </p>
      </div>
      {#if origin !== null}
        <span
          class="origin"
          title="Application approuvée par l'administrateur de l'instance"
          data-testid="activity-stage-origin"
        >
          <Icon name="verified" size={14} />
          <span class="sr-only">Origine vérifiée :</span>
          <span class="host">{origin.replace("https://", "")}</span>
        </span>
      {/if}
      <button
        type="button"
        class="counts"
        aria-expanded={rosterOpen}
        aria-controls="activity-roster"
        title="Participants"
        data-testid="activity-stage-roster-toggle"
        onclick={() => (rosterOpen = !rosterOpen)}
      >
        <span class="count" aria-label={`${players} joueur${players > 1 ? "s" : ""} sur ${session.max_players}`}>
          <Icon name="users" size={14} />
          <span aria-hidden="true" data-testid="activity-stage-players">{players}/{session.max_players}</span>
        </span>
        <span class="count" aria-label={`${spectators} spectateur${spectators > 1 ? "s" : ""}`}>
          <GameIcon name="spectator" size={14} />
          <span aria-hidden="true" data-testid="activity-stage-spectators">{spectators}</span>
        </span>
      </button>
      <div class="tools">
        <button type="button" class="tool" title="Inviter" disabled={busy} data-testid="activity-stage-invite" onclick={() => void invite()}>
          <Icon name="user-plus" size={16} />
          <span class="text">Inviter</span>
        </button>
        <button
          type="button"
          class="tool"
          title={seatLocked ? "Une partie est en cours : abandonnez-la d'abord pour passer en spectateur" : seat.role === "player" ? "Passer en spectateur" : "Rejoindre comme joueur"}
          disabled={busy || seatLocked}
          data-testid="activity-stage-role"
          onclick={() => void switchRole()}
        >
          {#if seat.role === "player"}<GameIcon name="spectator" size={16} />{:else}<Icon name="gamepad" size={16} />{/if}
          <span class="text">{seat.role === "player" ? "Passer en spectateur" : "Rejoindre comme joueur"}</span>
        </button>
        <button
          type="button"
          class="tool icon"
          title="Plein écran"
          aria-pressed={layout === "fullscreen"}
          data-testid="activity-stage-fullscreen"
          onclick={() => void toggleFullscreen()}
        >
          <Icon name={layout === "fullscreen" ? "fullscreen-exit" : "fullscreen"} size={16} />
          <span class="sr-only">{layout === "fullscreen" ? "Quitter le plein écran" : "Plein écran"}</span>
        </button>
      </div>
      <button
        type="button"
        class="tool icon keep"
        title={layout === "pip" ? "Agrandir l'activité" : "Mode réduit (PiP)"}
        aria-pressed={layout === "pip"}
        data-testid="activity-stage-pip"
        onclick={() => void togglePip()}
      >
        <Icon name={layout === "pip" ? "layout" : "pip"} size={16} />
        <span class="sr-only">{layout === "pip" ? "Agrandir l'activité" : "Mode réduit (PiP)"}</span>
      </button>
      <button type="button" class="tool leave keep" title="Quitter l'activité" disabled={busy} data-testid="activity-stage-leave" onclick={() => void leave()}>
        <Icon name="logout" size={16} />
        <span class="text">Quitter</span>
      </button>
    </header>

    {#if notice !== null}
      <p class="notice" role="status" data-testid="activity-stage-notice">{notice}</p>
    {/if}
    {#if armed !== null}
      <div class="notice confirm" role="alert" data-testid="activity-stage-confirm">
        <span>
          {armed === "leave"
            ? "Quitter maintenant compte comme un abandon de la manche en cours."
            : "Terminer pour tous arrête la partie en cours sans publier de résultat."}
        </span>
        <span class="confirm-actions">
          <button
            type="button"
            class="button-danger ui-compact"
            disabled={busy}
            data-testid="activity-stage-confirm-yes"
            onclick={() => void (armed === "leave" ? leave(true) : end(true))}
          >
            {armed === "leave" ? "Quitter et abandonner" : "Terminer pour tous"}
          </button>
          <button type="button" class="button-quiet ui-compact" data-testid="activity-stage-confirm-no" onclick={() => (armed = null)}>
            Rester
          </button>
        </span>
      </div>
    {/if}

    {#if boardTab && rankedGuild !== null}
      <div class="tabs" role="tablist" aria-label="Vues de l'activité">
        <button
          type="button"
          role="tab"
          id="activity-tab-game"
          aria-selected={tab === "game"}
          aria-controls="activity-panel"
          data-testid="activity-tab-game"
          onclick={() => (tab = "game")}
        >
          Partie
        </button>
        <button
          type="button"
          role="tab"
          id="activity-tab-board"
          aria-selected={tab === "board"}
          aria-controls="activity-panel"
          data-testid="activity-tab-board"
          onclick={() => (tab = "board")}
        >
          <GameIcon name="trophy" size={14} /> Classement
        </button>
      </div>
    {/if}
    <div class="body">
      <div class="surface" id="activity-panel" role={boardTab ? "tabpanel" : undefined} aria-labelledby={boardTab ? (tab === "board" ? "activity-tab-board" : "activity-tab-game") : undefined}>
        {#if boardTab && rankedGuild !== null && tab === "board"}
          {#await loadLeaderboard() then loaded}
            {@const Leaderboard = loaded.default}
            <Leaderboard guildId={rankedGuild} gameId={session.activity_id} ondisabled={() => (statsEnabled = false)} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Classement indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if board && boardTarget !== null}
          {#await loadBoard() then loaded}
            {@const WhiteboardRoom = loaded.default}
            <WhiteboardRoom target={boardTarget} embedded compact={layout === "pip"} seat={seat.role} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Tableau blanc indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game && session.activity_id === SKETCH_ACTIVITY}
          {#await loadSketch() then loaded}
            {@const SketchRoom = loaded.default}
            <SketchRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game && session.activity_id === TRIVIA_ACTIVITY}
          {#await loadTrivia() then loaded}
            {@const TriviaRoom = loaded.default}
            <TriviaRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game && session.activity_id === CODENAMES_ACTIVITY}
          {#await loadCodenames() then loaded}
            {@const CodenamesRoom = loaded.default}
            <CodenamesRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game && session.activity_id === GARTIC_ACTIVITY}
          {#await loadGartic() then loaded}
            {@const GarticRoom = loaded.default}
            <GarticRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game && session.activity_id === PETITBAC_ACTIVITY}
          {#await loadPetitBac() then loaded}
            {@const PetitBacRoom = loaded.default}
            <PetitBacRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game && session.activity_id === POKER_ACTIVITY}
          {#await loadPoker() then loaded}
            {@const PokerRoom = loaded.default}
            <PokerRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if game}
          {#await loadGame() then loaded}
            {@const GameRoom = loaded.default}
            <GameRoom {session} compact={layout === "pip"} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Jeu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if embedded}
          {#await loadFrame() then loaded}
            {@const EmbeddedActivityFrame = loaded.default}
            <EmbeddedActivityFrame
              {session}
              {layout}
              onverified={(verified: string | null) => (origin = verified)}
              onleave={() => leftBy("L'application a demandé à quitter l'activité.")}
            />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Application indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else}
          <p class="unknown" role="status" data-testid="activity-stage-unknown">
            Cette activité n'est pas prise en charge par cette version du client. Rechargez rcord pour la mettre à jour.
          </p>
        {/if}
      </div>

      {#if rosterOpen}
        <aside class="roster" id="activity-roster" aria-label="Participants de l'activité" data-testid="activity-stage-roster">
          <h3>Participants</h3>
          <ul>
            {#each session.participants as entry (entry.user_id)}
              <li data-testid="activity-seat" data-user={entry.user_id} data-role={entry.role} data-connected={entry.connected === true}>
                <span class="who">
                  <span class="name">{nameOf(entry.user_id)}</span>
                  <span class="tags">
                    {#if entry.user_id === session.host_id}
                      <span class="ui-badge accent"><Icon name="crown" size={10} /> Hôte</span>
                    {/if}
                    <span class="ui-badge">{entry.role === "player" ? "Joueur" : "Spectateur"}</span>
                    {#if entry.ready === true}
                      <span class="ui-badge success">Prêt</span>
                    {/if}
                    {#if entry.connected !== true}
                      <span class="ui-badge warning">Connexion perdue</span>
                    {/if}
                  </span>
                </span>
                {#if hosting && entry.user_id !== selfId && entry.connected === true}
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    disabled={busy}
                    data-testid="activity-seat-promote"
                    onclick={() => void change({ host_id: entry.user_id }, "Transfert de l'hôte impossible.")}
                  >
                    Nommer hôte
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
          {#if hosting && !game}
            <form class="hosting" onsubmit={applySeats} data-testid="activity-host-settings">
              <label class="ui-form-label" for="activity-seats">Nombre maximal de joueurs</label>
              <div class="row">
                <span class="stepper">
                  <button
                    type="button"
                    class="icon-button"
                    aria-label="Un joueur de moins"
                    disabled={busy || Number(seatsDraft) <= Math.max(1, players)}
                    data-testid="activity-host-seats-less"
                    onclick={() => stepSeats(-1)}>−</button
                  >
                  <input
                    class="ui-field seats"
                    id="activity-seats"
                    type="text"
                    inputmode="numeric"
                    autocomplete="off"
                    maxlength="2"
                    bind:value={seatsDraft}
                    data-testid="activity-host-seats"
                  />
                  <button
                    type="button"
                    class="icon-button"
                    aria-label="Un joueur de plus"
                    disabled={busy || Number(seatsDraft) >= PLAYERS_CEILING}
                    data-testid="activity-host-seats-more"
                    onclick={() => stepSeats(1)}>+</button
                  >
                </span>
                <button type="submit" class="button-quiet" disabled={busy} data-testid="activity-host-seats-save">Appliquer</button>
              </div>
              {#if !board}
                <div class="row">
                  {#if session.state === "lobby"}
                    <button type="button" class="button-primary" disabled={busy} data-testid="activity-host-start" onclick={() => void change({ state: "playing" }, "Démarrage impossible.")}>
                      Démarrer la partie
                    </button>
                  {:else if session.state === "playing"}
                    <button type="button" class="button-quiet" disabled={busy} data-testid="activity-host-finish" onclick={() => void change({ state: "finished" }, "Changement d'état impossible.")}>
                      Terminer la partie
                    </button>
                  {:else}
                    <button type="button" class="button-quiet" disabled={busy} data-testid="activity-host-restart" onclick={() => void change({ state: "lobby" }, "Changement d'état impossible.")}>
                      Revenir au salon d'attente
                    </button>
                  {/if}
                </div>
              {/if}
            </form>
          {/if}
          {#if hosting || moderating}
            <button type="button" class="button-danger" disabled={busy} data-testid="activity-stage-end" onclick={() => void end()}>
              Terminer pour tous
            </button>
          {/if}
        </aside>
      {/if}
    </div>
  </section>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-stage) - 1);
    background-color: var(--rcord-overlay);
  }
  .stage {
    position: fixed;
    inset: 24px;
    z-index: var(--z-stage);
    display: flex;
    flex-direction: column;
    max-width: 1320px;
    margin: 0 auto;
    overflow: hidden;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-xl);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-normal);
    box-shadow: var(--rcord-shadow-lg);
  }
  .stage.full {
    inset: 0;
    max-width: none;
    border: 0;
    border-radius: 0;
    background-color: var(--rcord-surface-main);
  }
  .stage.full.window {
    z-index: var(--z-fullscreen);
  }
  .stage.full .bar {
    position: absolute;
    top: 12px;
    right: 12px;
    left: 12px;
    z-index: 2;
    max-width: 1080px;
    margin: 0 auto;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    box-shadow: var(--rcord-shadow-lg);
  }
  .stage.full .body {
    height: 100%;
    overflow: hidden;
  }
  .stage.full .surface {
    padding-top: 76px;
  }
  .stage.pip {
    inset: calc(var(--rcord-header-height) + 12px) 16px auto auto;
    width: min(380px, calc(100vw - 32px));
    height: 260px;
    margin: 0;
    border-radius: var(--rcord-radius-lg);
  }
  .stage.pip.game {
    width: min(320px, calc(100vw - 32px));
    height: 380px;
  }
  .bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    min-height: 52px;
    padding: 6px 10px 6px 12px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-glass);
  }
  .mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-accent);
  }
  .titles {
    display: flex;
    flex: 1 1 120px;
    flex-direction: column;
    min-width: 0;
  }
  .titles h2 {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
    line-height: 1.25;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .titles p {
    display: flex;
    gap: 4px;
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    white-space: nowrap;
  }
  .titles p span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .origin {
    display: inline-flex;
    flex: 0 1 auto;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 3px 8px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-bg-success-tint);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .origin .host {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .counts {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 10px;
    min-height: 32px;
    padding: 4px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-pill);
    background-color: transparent;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .counts:hover,
  .counts[aria-expanded="true"] {
    background-color: var(--rcord-state-hover);
  }
  .count {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }
  .tool {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 32px;
    min-height: 32px;
    padding: 4px 10px;
    border: 0;
    border-radius: var(--rcord-radius-md);
    background-color: transparent;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .tool.icon {
    padding: 4px;
  }
  .tool:hover:not(:disabled),
  .tool[aria-pressed="true"] {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .tool:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: not-allowed;
  }
  .tool.leave {
    background-color: var(--rcord-bg-danger-tint);
    color: var(--rcord-text-danger);
  }
  .tool.leave:hover:not(:disabled) {
    background-color: var(--rcord-bg-danger-soft);
    color: var(--rcord-text-danger);
  }
  .notice {
    flex: none;
    margin: 0;
    padding: 6px 14px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-accent-faint);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    background-color: var(--rcord-bg-danger-tint);
  }
  .confirm-actions {
    display: flex;
    gap: 6px;
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .tabs {
    display: flex;
    flex: none;
    gap: 4px;
    padding: 6px 12px 0;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 4px 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
  }
  .tabs button[aria-selected="true"] {
    border-bottom-color: var(--rcord-accent);
    color: var(--rcord-text-strong);
  }
  .tabs button:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .stage.full .tabs {
    margin-top: 76px;
  }
  .stage.full .tabs + .body {
    height: auto;
  }
  .stage.full .tabs + .body .surface {
    padding-top: 0;
  }
  .surface {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  .unknown {
    margin: auto;
    padding: 24px;
    max-width: 46ch;
    color: var(--rcord-text-muted);
    text-align: center;
  }
  .roster {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 12px;
    width: 280px;
    padding: 12px;
    overflow-y: auto;
    border-left: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-sidebar);
  }
  .roster h3 {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .roster ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .roster li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .hosting {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .stepper {
    display: inline-flex;
    flex: 1;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .stepper .icon-button {
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-bold);
  }
  .seats {
    width: 4rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .stage.pip .titles p,
  .stage.pip .origin,
  .stage.pip .counts,
  .stage.pip .tools,
  .stage.pip .leave .text,
  .stage.pip .roster,
  .stage.pip .mark {
    display: none;
  }
  .stage.pip .bar {
    min-height: 40px;
    padding: 4px 6px 4px 10px;
  }
  .stage.pip .leave {
    padding: 4px;
  }
  @media (max-width: 1180px) {
    .tool .text {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
    .tool {
      position: relative;
      padding: 4px;
    }
  }
  @media (max-width: 767px) {
    .stage {
      inset: 0;
      border: 0;
      border-radius: 0;
    }
    .stage.pip,
    .stage.pip.game {
      inset: auto 8px calc(76px + env(safe-area-inset-bottom, 0px)) 8px;
      width: auto;
      height: auto;
    }
    .titles {
      flex: 1 1 calc(100% - 130px);
    }
    .stage.pip .titles {
      flex: 1 1 0;
    }
    .tools {
      flex: 1 1 auto;
    }
    .stage.pip .body {
      display: none;
    }
    .bar {
      flex-wrap: wrap;
      gap: 6px;
      padding: 6px 8px;
    }
    .origin {
      order: 5;
      flex-basis: 100%;
    }
    .tool,
    .counts {
      min-width: 44px;
      min-height: 44px;
    }
    .mark {
      display: none;
    }
    .roster {
      position: absolute;
      inset: auto 0 0 0;
      width: auto;
      max-height: 60%;
      border-top: 1px solid var(--rcord-border-subtle);
      border-left: 0;
      box-shadow: var(--rcord-shadow-lg);
    }
    .body {
      position: relative;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tool,
    .counts {
      transition: none;
    }
  }
</style>
