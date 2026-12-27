<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { sendGameAction } from "../../lib/activities";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { displayName } from "../../lib/format";
  import { countdownTick, gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import { describeRejection, gameRecords, gameRejection } from "../../lib/games/gameSync";
  import {
    DRAW_CHOICES,
    PACES,
    REACTIONS,
    TEXT_MAX,
    WRITE_CHOICES,
    composeNotebook,
    notebookFileName,
    pageEntries,
    paceSeconds,
    parseGartic,
    playersNeeded,
    stepLabel,
  } from "../../lib/games/garticView";
  import type { ExportPage, GarticOptions, GarticPace } from "../../lib/games/garticView";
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
  import SketchCanvas from "./SketchCanvas.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = { session: ActivitySession; compact: boolean };

  const SAVE_DELAY_MS = 400;

  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let albumList = $state<HTMLElement | null>(null);
  let now = $state(Date.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  let sentence = $state("");
  let typing = $state(false);
  let exporting = $state(false);
  let canvases = $state<Record<number, SketchCanvas | undefined>>({});
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let stepKey: string | null = null;
  let stepSeen = false;
  let lowWarned = "";
  const STEP_CHIME_MS = 380;
  const LOW_S = 10;
  let pageKey: string | null = null;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view.kind === "gartic" ? parseGartic(record.view.raw) : null);
  const play = $derived(view?.play ?? null);
  const album = $derived(view?.album ?? null);
  const options = $derived<GarticOptions>(view?.options ?? { pace: "classic", write_s: 45, draw_s: 90, post_summary: false, announce: true });
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const seated = $derived(selfId !== null && (view?.players ?? []).includes(selfId));
  const GARTIC_SPEC: PresetSpec = {
    pace: { kind: "one", values: PACES.map((pace) => pace.value) },
    write_s: { kind: "one", values: WRITE_CHOICES },
    draw_s: { kind: "one", values: DRAW_CHOICES },
    post_summary: { kind: "flag" },
    announce: { kind: "flag" },
  };
  const lobbyPlayers = $derived(session.participants.filter((entry) => entry.role === "player").length);
  const seconds = $derived(
    play === null || view === null || record === null || play.deadlineMs === null
      ? null
      : Math.max(0, Math.ceil((play.deadlineMs - view.serverNow - (now - record.receivedAt)) / 1000)),
  );
  const locked = $derived(play?.draft?.done === true);
  const albumKey = $derived(record?.journalRound ?? 0);
  const owner = $derived(album === null ? null : (album.notebooks[album.notebook]?.owner ?? null));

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

  function configure(patch: Partial<GarticOptions>): void {
    send({ type: "configure", options: { ...options, ...patch } });
  }

  function startGame(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, "gartic", pickOptions({ ...options }, GARTIC_SPEC));
    }
  }

  function choosePace(pace: GarticPace): void {
    const preset = PACES.find((entry) => entry.value === pace);
    configure(pace === "custom" || preset === undefined ? { pace } : { pace, write_s: preset.write, draw_s: preset.draw });
  }

  function flushSentence(): void {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (play?.task === "write" && !locked && sentence !== (play.draft?.text ?? "")) {
      send({ type: "write", text: sentence });
    }
  }

  function onSentence(event: Event): void {
    sentence = (event.currentTarget as HTMLTextAreaElement).value.slice(0, TEXT_MAX);
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
    }
    saveTimer = setTimeout(flushSentence, SAVE_DELAY_MS);
  }

  function finish(done: boolean): void {
    if (done && play?.task === "write") {
      if (sentence.trim() === "") {
        notice = "Écrivez au moins quelques mots avant de valider.";
        return;
      }
      flushSentence();
    }
    if (send({ type: "done", done }) && done) {
      playGameSound("gartic.ready");
    }
  }

  function sendOps(ops: Record<string, unknown>[]): boolean {
    return send({ type: "draw", ops });
  }

  function react(page: number, reaction: string): void {
    if (send({ type: "react", page, reaction })) {
      playGameSound("gartic.react");
    }
  }

  function move(step: string): void {
    send({ type: "album", move: step });
  }

  async function exportNotebook(): Promise<void> {
    if (album === null || exporting) {
      return;
    }
    exporting = true;
    notice = null;
    const pages: ExportPage[] = album.pages.map((page) => {
      const author = page.author === null ? "" : nameOf(page.author);
      const url = page.task === "draw" ? (canvases[page.index]?.snapshot() ?? null) : null;
      return url === null ? { kind: "text", text: page.blank ? "(page restée blanche)" : page.text, author } : { kind: "image", url, author };
    });
    const title = `Carnet de ${nameOf(owner)}`;
    const blob = await composeNotebook(title, pages);
    exporting = false;
    if (blob === null) {
      notice = "L'export du carnet a échoué sur cet appareil.";
      return;
    }
    saveBlob(blob, notebookFileName(nameOf(owner), new Date()));
    announce("Carnet téléchargé sur cet appareil.");
  }

  $effect(() => {
    const current = play;
    const key = current === null ? null : `${view?.match ?? 0}:${current.step}`;
    untrack(() => {
      if (key !== null && key !== stepKey) {
        sentence = current?.draft?.text ?? "";
        if (current !== null && stepSeen) {
          announce(current.task === "draw" ? `${stepLabel(current)} : à vous de dessiner.` : `${stepLabel(current)} : à vous d'écrire.`);
          if (current.step === 0) {
            playGameSound("game.start");
          } else {
            playGameSound("gartic.pass_book");
            setTimeout(() => playGameSound("gartic.step_start"), STEP_CHIME_MS);
          }
        }
      }
      stepKey = key;
      stepSeen = stepSeen || view !== null;
    });
  });

  $effect(() => {
    const draft = play?.draft?.text;
    untrack(() => {
      if (!typing && draft !== undefined && saveTimer === null && draft !== sentence && play?.draft?.done === true) {
        sentence = draft;
      }
    });
  });

  $effect(() => {
    const key = album === null ? null : `${album.notebook}:${album.cursor}`;
    untrack(() => {
      if (key !== null && pageKey !== null && key !== pageKey && album !== null) {
        const page = album.pages[album.cursor - 1];
        if (page !== undefined) {
          announce(`Page ${page.index + 1} par ${nameOf(page.author)}${page.task === "write" ? ` : « ${page.text} »` : " : un dessin"}.`);
          playGameSound("gartic.album_next");
        }
        void tick().then(() => albumList?.lastElementChild?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
      }
      pageKey = key;
    });
  });

  $effect(() => {
    const left = seconds;
    untrack(() => {
      if (left !== null && left <= 1 && play?.task === "write" && !locked) {
        flushSentence();
      }
      if (left !== null && play !== null && !locked) {
        const key = `${view?.match ?? 0}:${play.step}`;
        countdownTick(`gartic:${key}`, left * 1000);
        if (left <= LOW_S && lowWarned !== key) {
          lowWarned = key;
          playGameSound("game.timer_low");
        }
      }
    });
  });

  $effect(() => {
    if (play === null || play.deadlineMs === null) {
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
    flushSentence();
  });
</script>

<div class="room" class:compact bind:this={root} data-testid="gartic-room" data-phase={view?.phase ?? "loading"} data-task={play?.task ?? ""}>
  <p class="sr-only" aria-live="polite" data-testid="gartic-announcer">{announcement}</p>

  {#if view === null || record === null}
    <p class="ui-hint state" role="status" data-testid="gartic-loading">
      {online ? "Chargement de la partie…" : "Partie indisponible hors ligne : elle reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="gartic-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : votre carnet est gardé sur le serveur et reprendra ici.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="gartic-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    <header class="bar">
      <span class="title"><Icon name="notebook" size={16} /> Téléphone Arabe Dessiné</span>
      {#if play !== null}
        <span class="step" data-testid="gartic-step">{stepLabel(play)}</span>
        <span class="ready" data-testid="gartic-ready">
          <Icon name="check" size={14} />
          <span aria-hidden="true">{play.ready}/{play.total}</span>
          <span class="sr-only">{`${play.ready} joueur${play.ready > 1 ? "s" : ""} prêt${play.ready > 1 ? "s" : ""} sur ${play.total}`}</span>
        </span>
        {#if seconds !== null}
          <span class="clock" class:low={seconds <= 5} role="timer" aria-label={`${seconds} secondes restantes`} data-testid="gartic-clock">
            <Icon name="clock" size={14} />
            {seconds} s
          </span>
        {/if}
      {/if}
      <button
        type="button"
        class="icon-button"
        aria-pressed={$gameMuted}
        title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
        aria-label={$gameMuted ? "Rétablir les sons du jeu" : "Couper les sons du jeu"}
        data-testid="gartic-mute"
        onclick={() => setGameMuted(!$gameMuted)}
      >
        <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
      </button>
      {#if hosting && view.phase === "playing"}
        <TwoStepButton label="Arrêter" confirmLabel="Confirmer l'arrêt" testid="gartic-stop" onconfirm={() => send({ type: "stop" })} />
      {/if}
    </header>

    {#if view.phase === "lobby"}
      <ActivityLobbyShell
        game="gartic"
        title="Téléphone Arabe Dessiné"
        subtitle="Chacun écrit une phrase, le voisin la dessine, le suivant devine… jusqu'à l'album final."
        badges={[
          { icon: "users", text: playersBadge(1, session.max_players) },
          { icon: "clock", text: `${options.write_s} s pour écrire, ${options.draw_s} s pour dessiner` },
          { icon: "notebook", text: "Album à la fin" },
        ]}
        testid="gartic-lobby"
        {compact}
        startable={hosting && online}
        recap={`${PACES.find((pace) => pace.value === options.pace)?.label ?? "Rythme"} · écriture ${options.write_s} s · dessin ${options.draw_s} s · ${lobbyPlayers} joueur${lobbyPlayers > 1 ? "s" : ""}`}
        salonTitle="Carnets et joueurs"
      >
        {#snippet presets()}
          <LobbyPresets game="gartic" current={{ ...options }} spec={GARTIC_SPEC} editable={hosting && online} {selfId} apply={(patch) => configure(patch as Partial<GarticOptions>)} />
        {/snippet}

        {#snippet settings()}
          <div class="lobby-options" data-testid="gartic-options">
            <LobbyField label="Rythme">
              {#snippet children(labelId)}
                <RcordSegmented
                  value={options.pace}
                  options={PACES.map((pace) => ({
                    value: pace.value,
                    label: pace.value === "custom" ? pace.label : `${pace.label} · ${pace.write}/${pace.draw} s`,
                    testid: `gartic-pace-${pace.value}`,
                  }))}
                  labelledby={labelId}
                  disabled={!hosting || !online}
                  testid="gartic-pace"
                  onchange={(pace: GarticPace) => choosePace(pace)}
                />
              {/snippet}
            </LobbyField>
            {#if options.pace === "custom"}
              <div class="lobby-pair">
                <LobbyField label="Écriture">
                  {#snippet children(labelId)}
                    <RcordSelect
                      value={options.write_s}
                      options={WRITE_CHOICES.map((value) => ({ value, label: `${value} s` }))}
                      labelledby={labelId}
                      testid="gartic-write-s"
                      disabled={!hosting || !online}
                      onchange={(value: number) => configure({ write_s: value })}
                    />
                  {/snippet}
                </LobbyField>
                <LobbyField label="Dessin">
                  {#snippet children(labelId)}
                    <RcordSelect
                      value={options.draw_s}
                      options={DRAW_CHOICES.map((value) => ({ value, label: `${value} s` }))}
                      labelledby={labelId}
                      testid="gartic-draw-s"
                      disabled={!hosting || !online}
                      onchange={(value: number) => configure({ draw_s: value })}
                    />
                  {/snippet}
                </LobbyField>
              </div>
            {/if}
            <RcordSwitch
              checked={options.post_summary}
              label="Publier le carnet le plus applaudi"
              hint="Un aperçu allégé est posté dans le salon à la fin."
              testid="gartic-post-summary"
              disabled={!hosting || !online}
              onchange={(value) => configure({ post_summary: value })}
            />
            <RcordSwitch
              checked={options.announce}
              label="Publier le résultat dans le salon"
              testid="gartic-announce"
              disabled={!hosting || !online}
              onchange={(value) => configure({ announce: value })}
            />
          </div>
        {/snippet}

        {#snippet salon()}
          <div class="notebook cover">
            <p data-testid="gartic-mode">{playersNeeded(lobbyPlayers)}</p>
            <p class="fine">Les pages restent secrètes jusqu'à l'album final, que l'hôte fait défiler pour tout le monde.</p>
          </div>
          <LobbyRoster {session} {selfId} {nameOf} testid="gartic-lobby-players" />
        {/snippet}

        {#snippet actions()}
          {#if hosting}
            <LobbyStart label="Ouvrir les carnets" icon="notebook" disabled={!online} testid="gartic-start" onclick={startGame} />
          {:else}
            <p class="lobby-waiting" role="status"><Icon name="hourglass" size={14} /> L'hôte règle le rythme puis ouvre les carnets.</p>
          {/if}
        {/snippet}
      </ActivityLobbyShell>
    {:else if view.phase === "playing" && play !== null}
      {#if !seated || play.task === null}
        <div class="notebook waiting" role="status" data-testid="gartic-spectating">
          <p>Les carnets circulent en secret. Vous verrez tout pendant l'album.</p>
          <p class="fine">{play.ready} sur {play.total} ont terminé cette étape.</p>
        </div>
      {:else}
        <div class="notebook page" data-testid="gartic-page">
          <div class="prompt" data-testid="gartic-prompt">
            {#if play.prompt === null}
              <p class="instruction">Écrivez une phrase de départ, drôle ou étrange : le joueur suivant devra la dessiner.</p>
            {:else if play.task === "draw"}
              <p class="instruction">Dessinez :</p>
              <p class="quote" data-testid="gartic-prompt-text">{play.prompt.blank || play.prompt.text === null || play.prompt.text === "" ? "(page blanche : dessinez ce qui vous passe par la tête)" : `« ${play.prompt.text} »`}</p>
            {:else}
              <p class="instruction">Décrivez ce dessin en une phrase :</p>
            {/if}
          </div>

          {#if play.task === "draw"}
            <div class="canvas-wrap" class:locked>
              <SketchCanvas
                entries={record.journal}
                round={record.journalRound}
                author={selfId ?? "moi"}
                canDraw={!locked && online}
                {compact}
                send={sendOps}
              />
            </div>
          {:else}
            {#if play.prompt !== null && play.prompt.task === "draw"}
              <div class="canvas-wrap readonly" data-testid="gartic-prompt-drawing">
                {#if play.prompt.blank}
                  <p class="blank">Le joueur précédent n'a rien dessiné : inventez une phrase.</p>
                {:else}
                  <SketchCanvas entries={record.journal} round={record.journalRound} author="" canDraw={false} {compact} send={sendOps} />
                {/if}
              </div>
            {/if}
            <label class="sr-only" for="gartic-sentence">Votre phrase</label>
            <textarea
              id="gartic-sentence"
              data-rcord-protected="compose"
              class="sentence"
              rows="2"
              maxlength={TEXT_MAX}
              placeholder={play.prompt === null ? "Un hérisson qui fait du ski nautique…" : "Ce dessin représente…"}
              value={sentence}
              disabled={locked}
              data-testid="gartic-sentence"
              oninput={onSentence}
              onfocus={() => (typing = true)}
              onblur={() => {
                typing = false;
                flushSentence();
              }}
              onkeydown={(event) => {
                if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  finish(true);
                }
              }}
            ></textarea>
            <p class="counter" aria-live="off">{sentence.length}/{TEXT_MAX}</p>
          {/if}

          <div class="actions">
            {#if locked}
              <p class="ui-hint" role="status" data-testid="gartic-locked">
                Page validée. Vous pouvez la modifier tant que tout le monde n'a pas terminé.
              </p>
              <button type="button" class="button-quiet" data-testid="gartic-edit" onclick={() => finish(false)}>Modifier</button>
            {:else}
              <p class="ui-hint">
                {play.task === "draw"
                  ? `Vous avez ${paceSeconds(options, "draw")} s : la page est rendue telle quelle à la fin du temps.`
                  : "Entrée pour valider. Sans validation, votre brouillon est envoyé à la fin du temps."}
              </p>
              <button type="button" class="button-primary" data-testid="gartic-done" onclick={() => finish(true)}>
                <Icon name="check" size={14} /> Terminé
              </button>
            {/if}
          </div>
        </div>
      {/if}
    {:else if album !== null}
      <section class="album" aria-label="Album des carnets" data-testid="gartic-album" data-notebook={album.notebook} data-cursor={album.cursor}>
        <nav class="tabs" aria-label="Carnets">
          {#each album.notebooks as notebook, index (index)}
            <span class="tab" class:current={index === album.notebook} aria-current={index === album.notebook ? "true" : undefined}>
              {nameOf(notebook.owner)}
            </span>
          {/each}
        </nav>
        <div class="notebook spread">
          <h3 class="owner" data-testid="gartic-owner">Carnet de {nameOf(owner)}</h3>
          <ol class="pages" bind:this={albumList}>
            {#each album.pages.slice(0, album.cursor) as page (page.index)}
              <li class="album-page" class:drawing={page.task === "draw"} data-testid="gartic-album-page" data-task={page.task}>
                <p class="by">{page.index + 1}. {nameOf(page.author)}{page.task === "draw" ? " a dessiné :" : " a écrit :"}</p>
                {#if page.blank}
                  <p class="blank">(page restée blanche)</p>
                {:else if page.task === "draw"}
                  <div class="canvas-wrap readonly">
                    <SketchCanvas
                      bind:this={canvases[page.index]}
                      entries={pageEntries(record.journal, page.index)}
                      round={albumKey * 64 + page.index}
                      author=""
                      canDraw={false}
                      {compact}
                      send={sendOps}
                    />
                  </div>
                {:else}
                  <p class="quote">« {page.text} »</p>
                {/if}
                <div class="reactions" role="group" aria-label={`Réactions à la page ${page.index + 1}`}>
                  {#each REACTIONS as reaction (reaction.key)}
                    {@const count = page.reactions[reaction.key] ?? 0}
                    <button
                      type="button"
                      class="reaction"
                      aria-pressed={page.mine === reaction.key}
                      title={reaction.label}
                      data-testid={`gartic-react-${reaction.key}`}
                      onclick={() => react(page.index, reaction.key)}
                    >
                      <span class="sr-only">{`${reaction.label}${count > 0 ? "," : ", aucune réaction"}`}</span>
                      <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
                        {#if reaction.key === "rire" || reaction.key === "surprise"}
                          <circle cx="12" cy="12" r="9" />
                        {/if}
                        <path d={reaction.glyph} />
                      </svg>
                      {#if count > 0}
                        <span class="count">{count}</span>
                      {/if}
                    </button>
                  {/each}
                </div>
              </li>
            {/each}
          </ol>
        </div>
        <div class="album-actions">
          {#if hosting}
            <div class="host-controls" role="group" aria-label="Défilement de l'album">
              <button type="button" class="button-quiet ui-compact" data-testid="gartic-prev" onclick={() => move("prev")}>
                <Icon name="chevron-left" size={14} /> Précédent
              </button>
              <button type="button" class="button-primary ui-compact" data-testid="gartic-next" onclick={() => move("next")}>
                Suivant <Icon name="chevron-right" size={14} />
              </button>
              <button type="button" class="button-quiet ui-compact" data-testid="gartic-next-notebook" onclick={() => move("notebook")}>
                Carnet suivant
              </button>
              <button type="button" class="button-quiet ui-compact" aria-pressed={album.auto} data-testid="gartic-auto" onclick={() => move("auto")}>
                <Icon name={album.auto ? "pause" : "play"} size={14} /> Lecture auto
              </button>
              {#if view.phase === "reveal"}
                <button type="button" class="button-quiet ui-compact" data-testid="gartic-finish" onclick={() => move("finish")}>Terminer l'album</button>
              {/if}
            </div>
          {:else}
            <p class="ui-hint" role="status">{nameOf(session.host_id)} fait défiler l'album pour tout le monde.</p>
          {/if}
          <button type="button" class="button-quiet ui-compact" disabled={exporting} data-testid="gartic-export" onclick={() => void exportNotebook()}>
            <Icon name="download" size={14} /> {exporting ? "Préparation…" : "Télécharger ce carnet"}
          </button>
          {#if view.phase === "match_over" && hosting}
            <button type="button" class="button-primary ui-compact" data-testid="gartic-rematch" onclick={() => send({ type: "rematch" })}>
              <Icon name="replay" size={14} /> Rejouer
            </button>
            <button type="button" class="button-quiet ui-compact" data-testid="gartic-lobby-back" onclick={() => send({ type: "lobby" })}>
              Retour au salon d'attente
            </button>
          {/if}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .room {
    --gp-paper: var(--rcord-surface-raised);
    --gp-paper-edge: var(--rcord-border-subtle);
    --gp-line: color-mix(in srgb, var(--rcord-text-link) 28%, transparent);
    --gp-margin: color-mix(in srgb, var(--rcord-text-danger) 60%, transparent);
    --gp-ring: var(--rcord-text-muted);
    --gp-ring-hole: var(--rcord-surface-stage);
    --gp-ink: var(--rcord-text-strong);
    --gp-ink-soft: var(--rcord-text-muted);
    --gp-shadow: var(--rcord-scrim-soft);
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
    min-width: 0;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .step,
  .ready,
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
  .notebook {
    position: relative;
    margin: 0 auto;
    padding: 20px 20px 20px 52px;
    border: 1px solid var(--gp-paper-edge);
    border-radius: 4px 10px 10px 4px;
    background-color: var(--gp-paper);
    background-image:
      radial-gradient(circle at 22px 50%, var(--gp-ring-hole) 0 4px, var(--gp-ring) 4.5px 6.5px, transparent 7px),
      linear-gradient(90deg, transparent 40px, var(--gp-margin) 40px 41px, transparent 41px);
    background-repeat: repeat-y, no-repeat;
    background-size: 44px 28px, 100% 100%;
    color: var(--gp-ink);
    box-shadow: 0 6px 18px var(--gp-shadow);
    box-sizing: border-box;
  }
  .cover {
    width: 100%;
  }
  .cover p {
    margin: 0 0 6px;
  }
  .fine {
    color: var(--gp-ink-soft);
    font-size: var(--rcord-font-size-sm);
  }
  .lobby-options {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .lobby-pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 12px;
  }
  .lobby-waiting {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .waiting {
    width: min(560px, calc(100% - 24px));
    margin-top: 24px;
  }
  .waiting p {
    margin: 0 0 6px;
  }
  .page {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(960px, calc(100% - 24px));
    margin-top: 12px;
    margin-bottom: 12px;
  }
  .instruction {
    margin: 0;
    color: var(--gp-ink-soft);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    letter-spacing: 0.02em;
  }
  .quote {
    margin: 4px 0 0;
    color: var(--gp-ink);
    font-size: var(--rcord-font-size-lg);
    font-style: italic;
    font-weight: var(--rcord-font-weight-semibold);
    overflow-wrap: anywhere;
  }
  .canvas-wrap {
    min-width: 0;
  }
  .canvas-wrap.locked {
    opacity: 0.82;
  }
  .sentence {
    width: 100%;
    min-height: 72px;
    padding: 10px 12px;
    border: 1px solid var(--gp-paper-edge);
    border-radius: 6px;
    background-color: transparent;
    background-image: repeating-linear-gradient(180deg, transparent 0 31px, var(--gp-line) 31px 32px);
    color: var(--gp-ink);
    font: inherit;
    font-size: var(--rcord-font-size-lg);
    line-height: 32px;
    resize: vertical;
    box-sizing: border-box;
  }
  .sentence:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .sentence:disabled {
    color: var(--gp-ink-soft);
  }
  .counter {
    margin: -8px 0 0;
    color: var(--gp-ink-soft);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .actions .ui-hint {
    flex: 1 1 240px;
    margin: 0;
    color: var(--gp-ink-soft);
  }
  .blank {
    margin: 0;
    padding: 24px;
    border: 1px dashed var(--gp-paper-edge);
    border-radius: 6px;
    color: var(--gp-ink-soft);
    text-align: center;
  }
  .album {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 12px;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tab {
    padding: 3px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-pill);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .tab.current {
    border-color: var(--rcord-border-strong);
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .spread {
    flex: 1;
    width: min(960px, 100%);
    min-height: 0;
    overflow-y: auto;
  }
  .owner {
    margin: 0 0 12px;
    font-size: var(--rcord-font-size-lg);
  }
  .pages {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .album-page {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-bottom: 12px;
    border-bottom: 1px dashed var(--gp-paper-edge);
    animation: turn 200ms cubic-bezier(0.2, 0, 0, 1);
  }
  .by {
    margin: 0;
    color: var(--gp-ink-soft);
    font-size: var(--rcord-font-size-sm);
  }
  .reactions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .reaction {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 28px;
    padding: 2px 8px;
    border: 1px solid var(--gp-paper-edge);
    border-radius: var(--rcord-radius-pill);
    background-color: transparent;
    color: var(--gp-ink-soft);
    cursor: pointer;
  }
  .reaction svg {
    fill: none;
    stroke: currentColor;
    stroke-width: var(--rcord-icon-stroke);
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .reaction[aria-pressed="true"] {
    border-color: var(--gp-ink);
    color: var(--gp-ink);
    font-weight: var(--rcord-font-weight-bold);
  }
  .reaction:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .count {
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .album-actions,
  .host-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .album-actions .ui-hint {
    margin: 0;
  }
  @keyframes turn {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @media (max-width: 767px) {
    .notebook {
      padding: 14px 12px 14px 40px;
      background-size: 34px 26px, 100% 100%;
      background-image:
        radial-gradient(circle at 16px 50%, var(--gp-ring-hole) 0 3px, var(--gp-ring) 3.5px 5px, transparent 5.5px),
        linear-gradient(90deg, transparent 30px, var(--gp-margin) 30px 31px, transparent 31px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .album-page {
      animation: none;
    }
  }
</style>
