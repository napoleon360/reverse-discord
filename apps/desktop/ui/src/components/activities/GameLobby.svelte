<script lang="ts">
  import { untrack } from "svelte";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { timeControlFamily, timeControlLabel } from "../../lib/games/chessView";
  import { TURN_CHOICES } from "../../lib/games/connect4View";
  import { seriesLabel } from "../../lib/games/gameSync";
  import type { BotLevel, GameOptions, GameView, Opening, Series } from "../../lib/games/gameSync";
  import { pickOptions } from "../../lib/games/lobbyKit";
  import type { PresetSpec } from "../../lib/games/lobbyKit";
  import { rememberLast } from "../../lib/games/lobbyStore";
  import type { Segment } from "../../lib/segmented";
  import type { SelectOption } from "../../lib/selectModel";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ActivityLobbyShell from "./lobby/ActivityLobbyShell.svelte";
  import LobbyField from "./lobby/LobbyField.svelte";
  import LobbyPresets from "./lobby/LobbyPresets.svelte";
  import LobbyRoster from "./lobby/LobbyRoster.svelte";
  import LobbySeat from "./lobby/LobbySeat.svelte";
  import LobbyStart from "./lobby/LobbyStart.svelte";

  type Props = {
    session: ActivitySession;
    view: GameView;
    selfId: Id | null;
    hosting: boolean;
    interactive: boolean;
    compact: boolean;
    send: (payload: Record<string, unknown>) => boolean;
    nameOf: (userId: Id | null) => string;
  };

  type Preset = { base: number; increment: number };
  type Family = "bullet" | "blitz" | "rapid" | "friendly" | "custom";

  const SERIES: Series[] = ["single", "bo3", "bo5"];
  const FAMILIES: ReadonlyArray<{ value: Exclude<Family, "custom">; label: string; presets: Preset[] }> = [
    {
      value: "bullet",
      label: "Bullet",
      presets: [
        { base: 60, increment: 0 },
        { base: 120, increment: 1 },
      ],
    },
    {
      value: "blitz",
      label: "Blitz",
      presets: [
        { base: 180, increment: 0 },
        { base: 180, increment: 2 },
        { base: 300, increment: 0 },
        { base: 300, increment: 3 },
      ],
    },
    {
      value: "rapid",
      label: "Rapide",
      presets: [
        { base: 600, increment: 0 },
        { base: 600, increment: 5 },
        { base: 900, increment: 10 },
      ],
    },
    { value: "friendly", label: "Amicale", presets: [{ base: 0, increment: 0 }] },
  ];
  const MINUTES_MAX = 180;
  const INCREMENT_MAX = 60;

  let { session, view, selfId, hosting, interactive, compact, send, nameOf }: Props = $props();

  const uid = $props.id();
  const chess = $derived(view.kind === "chess");
  const game = $derived(chess ? "chess" : "connect4");
  const editable = $derived(hosting && interactive);
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const connected = $derived(players.filter((entry) => entry.connected !== false));
  const hostPlays = $derived(connected.some((entry) => entry.user_id === session.host_id));
  const solo = $derived(view.options.bot !== null);
  const chosenLevel = $derived(view.bot_levels.find((level) => level.key === view.options.bot) ?? null);
  const startable = $derived(editable && hostPlays && (solo ? chosenLevel?.available === true : connected.length === 2));
  const rules = $derived(view.options.rules);
  const base = $derived(typeof rules.base_s === "number" ? rules.base_s : 600);
  const increment = $derived(typeof rules.increment_s === "number" ? rules.increment_s : 0);
  const turnSeconds = $derived(typeof rules.turn_s === "number" ? rules.turn_s : 30);
  const presetFamily = $derived(
    FAMILIES.find((group) => group.presets.some((entry) => entry.base === base && entry.increment === increment))?.value ?? null,
  );
  const openings = $derived<ReadonlyArray<{ value: Opening; label: string }>>(
    chess
      ? [
          { value: "random", label: "Aléatoire" },
          { value: "host", label: "Blancs" },
          { value: "guest", label: "Noirs" },
        ]
      : [
          { value: "random", label: "Aléatoire" },
          { value: "host", label: "Hôte" },
          { value: "guest", label: "Invité" },
        ],
  );
  const spec = $derived<PresetSpec>(
    chess
      ? {
          series: { kind: "one", values: SERIES },
          opening: { kind: "one", values: ["random", "host", "guest"] },
          announce: { kind: "flag" },
          rules: {
            kind: "group",
            fields: {
              base_s: { kind: "int", min: 0, max: MINUTES_MAX * 60 },
              increment_s: { kind: "int", min: 0, max: INCREMENT_MAX },
              takeback: { kind: "flag" },
              auto_draw: { kind: "flag" },
            },
          },
        }
      : {
          series: { kind: "one", values: SERIES },
          opening: { kind: "one", values: ["random", "host", "guest"] },
          announce: { kind: "flag" },
          rules: { kind: "group", fields: { turn_s: { kind: "one", values: TURN_CHOICES.map((choice) => choice.value) } } },
        },
  );
  const current = $derived<Record<string, unknown>>({
    series: view.options.series,
    opening: view.options.opening,
    announce: view.options.announce,
    rules: { ...view.options.rules },
  });
  const blocker = $derived.by((): string => {
    if (!hostPlays) {
      return "L'hôte doit être installé comme joueur pour lancer la partie.";
    }
    if (solo) {
      return chosenLevel?.available === true ? "" : "Choisissez un niveau de bot disponible.";
    }
    if (connected.length < 2) {
      return "Il manque un adversaire : invitez quelqu'un, ou un spectateur peut rejoindre comme joueur.";
    }
    if (connected.length > 2) {
      return "Trois joueurs ou plus sont installés : ce jeu se joue à deux, un joueur doit passer en spectateur.";
    }
    return "";
  });
  const levelOptions = $derived<SelectOption<string>[]>(
    view.bot_levels.map((level) => ({ value: level.key, label: levelName(level), hint: levelNote(level), disabled: !level.available })),
  );
  const levelSegments = $derived<Segment<string>[]>(
    view.bot_levels.map((level) => ({
      value: level.key,
      label: levelName(level),
      hint: levelNote(level),
      disabled: !level.available,
      testid: `game-bot-${level.key}`,
    })),
  );
  const timing = $derived(chess ? `${timeControlLabel(base, increment)} (${timeControlFamily(base, increment)})` : `${TURN_CHOICES.find((choice) => choice.value === turnSeconds)?.label ?? `${turnSeconds} s`} par coup`);
  const recap = $derived(
    `${timing} · ${seriesLabel(view.options.series)} · ${solo ? `contre le bot ${chosenLevel === null ? "" : levelName(chosenLevel)}`.trim() : "à deux joueurs"}`,
  );
  const badges = $derived([
    { icon: "users" as const, text: "2 joueurs" },
    { icon: "bot" as const, text: "Solo contre un bot possible" },
    { icon: "clock" as const, text: chess ? timeControlLabel(base, increment) : "Coups chronométrés" },
  ]);

  let minutesDraft = $state("");
  let incrementDraft = $state("");
  let customError = $state<string | null>(null);
  let customOpen = $state(false);

  const family = $derived<Family>(customOpen || presetFamily === null ? "custom" : presetFamily);
  const familyPresets = $derived(FAMILIES.find((group) => group.value === family)?.presets ?? []);

  function configure(patch: Partial<Omit<GameOptions, "rules">>, rulesPatch: Record<string, unknown> = {}): void {
    if (!editable) {
      return;
    }
    const options = {
      series: view.options.series,
      opening: view.options.opening,
      announce: view.options.announce,
      bot: view.options.bot,
      ...patch,
      rules: { ...view.options.rules, ...rulesPatch },
    };
    send({ type: "configure", options });
  }

  function applyPreset(patch: Record<string, unknown>): void {
    const { rules: rulesPatch, ...rest } = patch;
    customOpen = false;
    configure(rest as Partial<Omit<GameOptions, "rules">>, (rulesPatch ?? {}) as Record<string, unknown>);
  }

  function levelNote(level: BotLevel): string {
    if (level.available) {
      return level.engine === "stockfish" ? "Stockfish" : "Moteur rcord";
    }
    return level.note === "out_of_range" ? "Hors de la plage du moteur installé" : "Nécessite Stockfish sur le serveur";
  }

  function levelName(level: BotLevel): string {
    return chess ? `${level.key} Elo` : level.label.replace(/^Bot rcord \((.*)\)$/, "$1");
  }

  function pickOpponent(useBot: boolean): void {
    if (!useBot) {
      configure({ bot: null });
      return;
    }
    const preferred = chess ? "800" : "medium";
    const level = view.bot_levels.find((entry) => entry.key === preferred && entry.available) ?? view.bot_levels.find((entry) => entry.available);
    if (level !== undefined) {
      configure({ bot: level.key });
    }
  }

  function pickFamily(next: Family): void {
    customError = null;
    if (next === "custom") {
      customOpen = true;
      return;
    }
    customOpen = false;
    const first = FAMILIES.find((group) => group.value === next)?.presets[0];
    if (first !== undefined) {
      choose(first);
    }
  }

  function applyCustom(event: SubmitEvent): void {
    event.preventDefault();
    const minutes = Number(minutesDraft.replace(",", "."));
    const extra = Number(incrementDraft === "" ? "0" : incrementDraft);
    if (!Number.isFinite(minutes) || minutes < 1 || minutes > MINUTES_MAX || !Number.isInteger(minutes * 2)) {
      customError = `Indiquez une durée entre 1 et ${MINUTES_MAX} minutes, par demi-minute.`;
      return;
    }
    if (!Number.isInteger(extra) || extra < 0 || extra > INCREMENT_MAX) {
      customError = `Indiquez un incrément entier entre 0 et ${INCREMENT_MAX} secondes.`;
      return;
    }
    customError = null;
    configure({}, { base_s: Math.round(minutes * 60), increment_s: extra });
  }

  function choose(value: Preset): void {
    customError = null;
    configure({}, { base_s: value.base, increment_s: value.increment });
  }

  function start(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, game, pickOptions(current, spec));
    }
  }

  $effect(() => {
    const minutes = base;
    const extra = increment;
    untrack(() => {
      minutesDraft = minutes > 0 ? String(minutes / 60).replace(".", ",") : "";
      incrementDraft = minutes > 0 ? String(extra) : "";
    });
  });
</script>

<ActivityLobbyShell
  {game}
  title={chess ? "Échecs" : "Puissance 4"}
  subtitle={solo
    ? hosting
      ? "Partie en solo contre un bot : les autres participants la regardent en spectateurs."
      : "L'hôte joue contre un bot : vous regarderez la partie en spectateur."
    : hosting
      ? "Réglez la partie puis lancez-la quand vos deux joueurs sont là."
      : "Seul l'hôte règle et lance la partie : les options s'affichent ici en direct."}
  {badges}
  testid="game-lobby"
  {compact}
  {startable}
  {recap}
>
  {#snippet presets()}
    <LobbyPresets {game} {current} {spec} {editable} {selfId} apply={applyPreset} />
  {/snippet}

  {#snippet settings()}
    <div class="options" data-testid="game-options">
      <LobbyField label="Adversaire" testid="game-opponent">
        {#snippet children(labelId)}
          <RcordSegmented
            value={solo}
            options={[
              { value: false, label: "Humain contre humain", testid: "game-opponent-human" },
              { value: true, label: "Solo contre un bot", testid: "game-opponent-bot" },
            ]}
            labelledby={labelId}
            disabled={!editable}
            onchange={(useBot: boolean) => pickOpponent(useBot)}
          />
          {#if solo}
            <div class="levels" data-testid="game-bot-levels">
              {#if view.bot_levels.length <= 5}
                <RcordSegmented
                  value={view.options.bot ?? ""}
                  options={levelSegments}
                  label="Niveau du bot"
                  compact
                  disabled={!editable}
                  onchange={(key: string) => configure({ bot: key })}
                />
              {:else}
                <RcordSelect
                  value={view.options.bot ?? ""}
                  options={levelOptions}
                  label="Niveau du bot"
                  testid="game-bot-level"
                  disabled={!editable}
                  onchange={(key: string) => configure({ bot: key })}
                />
              {/if}
              {#if chosenLevel !== null}
                <p class="hint">{levelNote(chosenLevel)}</p>
              {/if}
            </div>
          {/if}
        {/snippet}
      </LobbyField>

      <LobbyField label="Format">
        {#snippet children(labelId)}
          <RcordSegmented
            value={view.options.series}
            options={SERIES.map((series) => ({ value: series, label: seriesLabel(series), testid: `game-series-${series}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(series: Series) => configure({ series })}
          />
        {/snippet}
      </LobbyField>

      <LobbyField
        label={chess ? "Couleur de l'hôte" : "Premier joueur"}
        hint={chess ? "Les couleurs s'inversent à chaque manche et à chaque revanche." : "Le premier joueur alterne à chaque manche et à chaque revanche."}
      >
        {#snippet children(labelId, hintId)}
          <RcordSegmented
            value={view.options.opening}
            options={openings.map((opening) => ({ value: opening.value, label: opening.label, testid: `game-opening-${opening.value}` }))}
            labelledby={labelId}
            describedby={hintId}
            disabled={!editable}
            onchange={(opening: Opening) => configure({ opening })}
          />
        {/snippet}
      </LobbyField>

      {#if chess}
        <LobbyField label="Cadence" testid="game-time-control">
          {#snippet children(labelId)}
            <p class="current">{timeControlLabel(base, increment)} · {timeControlFamily(base, increment)}</p>
            <RcordSegmented
              value={family}
              options={[
                ...FAMILIES.map((group) => ({ value: group.value, label: group.label, testid: `game-family-${group.value}` })),
                { value: "custom" as const, label: "Personnalisée", testid: "game-family-custom" },
              ]}
              labelledby={labelId}
              disabled={!editable}
              onchange={(next: Family) => pickFamily(next)}
            />
            {#if family !== "custom"}
              <RcordSegmented
                value={`${base}+${increment}`}
                options={familyPresets.map((entry) => ({
                  value: `${entry.base}+${entry.increment}`,
                  label: entry.base === 0 ? "Sans pendule" : `${entry.base / 60}+${entry.increment}`,
                  testid: `game-cadence-${entry.base}-${entry.increment}`,
                }))}
                label="Cadence de la famille"
                compact
                disabled={!editable}
                onchange={(key: string) => {
                  const [nextBase, nextIncrement] = key.split("+").map(Number);
                  choose({ base: nextBase ?? 0, increment: nextIncrement ?? 0 });
                }}
              />
            {:else}
              <form class="custom" onsubmit={applyCustom} data-testid="game-custom">
                <div class="custom-row">
                  <label class="ui-form-label" for={`${uid}-minutes`}>Minutes</label>
                  <input
                    class="ui-field"
                    id={`${uid}-minutes`}
                    inputmode="decimal"
                    autocomplete="off"
                    disabled={!editable}
                    bind:value={minutesDraft}
                    data-testid="game-custom-minutes"
                  />
                  <label class="ui-form-label" for={`${uid}-increment`}>Incrément (s)</label>
                  <input
                    class="ui-field"
                    id={`${uid}-increment`}
                    inputmode="numeric"
                    autocomplete="off"
                    disabled={!editable}
                    bind:value={incrementDraft}
                    data-testid="game-custom-increment"
                  />
                  <button type="submit" class="button-secondary ui-compact" disabled={!editable} data-testid="game-custom-apply">Appliquer</button>
                </div>
                {#if customError !== null}
                  <p class="hint error" role="alert" data-testid="game-custom-error">{customError}</p>
                {/if}
              </form>
            {/if}
          {/snippet}
        </LobbyField>

        <div class="switches">
          <RcordSwitch
            checked={rules.takeback === true}
            label="Reprise de coup"
            hint="Chaque joueur peut demander d'annuler son dernier coup ; l'adversaire accepte ou refuse."
            testid="game-takeback"
            disabled={!editable}
            onchange={(value) => configure({}, { takeback: value })}
          />
          <RcordSwitch
            checked={rules.auto_draw !== false}
            label="Nulles automatiques"
            hint="Triple répétition et 50 coups terminent la partie d'office. Désactivées : la nulle se réclame, et elle devient automatique à 5 répétitions ou 75 coups."
            testid="game-auto-draw"
            disabled={!editable}
            onchange={(value) => configure({}, { auto_draw: value })}
          />
        </div>
      {:else}
        <LobbyField label="Temps par coup" hint="Temps dépassé : le jeton tombe au centre d'office ; deux dépassements de suite font perdre la manche.">
          {#snippet children(labelId, hintId)}
            <RcordSegmented
              value={turnSeconds}
              options={TURN_CHOICES.map((choice) => ({ value: choice.value, label: choice.label, testid: `game-turn-${choice.value}` }))}
              labelledby={labelId}
              describedby={hintId}
              disabled={!editable}
              onchange={(seconds: number) => configure({}, { turn_s: seconds })}
            />
          {/snippet}
        </LobbyField>
      {/if}

      <RcordSwitch
        checked={view.options.announce}
        label="Publier le résultat dans le salon"
        hint="Une carte de score est postée à la fin du match."
        testid="game-announce"
        disabled={!editable}
        onchange={(value) => configure({ announce: value })}
      />
    </div>
  {/snippet}

  {#snippet salon()}
    <LobbyRoster {session} {selfId} {nameOf} testid="game-lobby-players" seatTestid="game-lobby-player">
      {#snippet bots()}
        {#if solo && chosenLevel !== null}
          <LobbySeat name={`Bot ${levelName(chosenLevel)}`} bot level={chosenLevel.key} testid="game-lobby-bot" state={chosenLevel.available ? "ready" : null} />
        {/if}
      {/snippet}
    </LobbyRoster>
  {/snippet}

  {#snippet actions()}
    {#if hosting}
      {#if blocker !== ""}
        <p class="blocker" id={`${uid}-blocker`} data-testid="game-start-blocker">{blocker}</p>
      {/if}
      <LobbyStart
        label="Lancer la partie"
        disabled={!startable}
        describedby={blocker !== "" ? `${uid}-blocker` : undefined}
        testid="game-start"
        onclick={start}
      />
    {:else}
      <p class="blocker waiting" role="status"><Icon name="hourglass" size={14} /> En attente du lancement par l'hôte.</p>
    {/if}
  {/snippet}
</ActivityLobbyShell>

<style>
  .options {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .levels,
  .switches {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .current {
    margin: 0;
    color: var(--rcord-text-accent);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
  }
  .custom {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    border: 1px solid var(--rcord-brand);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-faint);
  }
  .custom-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .custom-row .ui-form-label {
    margin: 0;
  }
  .custom-row .ui-field {
    width: 6rem;
  }
  .hint,
  .blocker {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  .hint.error {
    color: var(--rcord-text-danger);
  }
  .blocker {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 420px;
  }
</style>
