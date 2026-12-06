<script lang="ts">
  import { untrack } from "svelte";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { timeControlFamily, timeControlLabel } from "../../lib/games/chessView";
  import { TURN_CHOICES } from "../../lib/games/connect4View";
  import { seriesLabel } from "../../lib/games/gameSync";
  import type { BotLevel, GameOptions, GameView, Opening, Series } from "../../lib/games/gameSync";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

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

  const SERIES: Series[] = ["single", "bo3", "bo5"];
  const PRESETS: ReadonlyArray<{ family: string; presets: Preset[] }> = [
    {
      family: "Bullet",
      presets: [
        { base: 60, increment: 0 },
        { base: 120, increment: 1 },
      ],
    },
    {
      family: "Blitz",
      presets: [
        { base: 180, increment: 0 },
        { base: 180, increment: 2 },
        { base: 300, increment: 0 },
        { base: 300, increment: 3 },
      ],
    },
    {
      family: "Rapide",
      presets: [
        { base: 600, increment: 0 },
        { base: 600, increment: 5 },
        { base: 900, increment: 10 },
      ],
    },
    { family: "Amicale", presets: [{ base: 0, increment: 0 }] },
  ];
  const MINUTES_MAX = 180;
  const INCREMENT_MAX = 60;

  let { session, view, selfId, hosting, interactive, compact, send, nameOf }: Props = $props();

  const chess = $derived(view.kind === "chess");
  const editable = $derived(hosting && interactive);
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const spectators = $derived(session.participants.length - players.length);
  const connected = $derived(players.filter((entry) => entry.connected !== false));
  const hostPlays = $derived(connected.some((entry) => entry.user_id === session.host_id));
  const solo = $derived(view.options.bot !== null);
  const chosenLevel = $derived(view.bot_levels.find((level) => level.key === view.options.bot) ?? null);
  const startable = $derived(
    editable && hostPlays && (solo ? chosenLevel?.available === true : connected.length === 2),
  );
  const rules = $derived(view.options.rules);
  const base = $derived(typeof rules.base_s === "number" ? rules.base_s : 600);
  const increment = $derived(typeof rules.increment_s === "number" ? rules.increment_s : 0);
  const turnSeconds = $derived(typeof rules.turn_s === "number" ? rules.turn_s : 30);
  const preset = $derived(PRESETS.some((group) => group.presets.some((entry) => entry.base === base && entry.increment === increment)));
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

  let minutesDraft = $state("");
  let incrementDraft = $state("");
  let customError = $state<string | null>(null);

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

  $effect(() => {
    const minutes = base;
    const extra = increment;
    untrack(() => {
      minutesDraft = minutes > 0 ? String(minutes / 60).replace(".", ",") : "";
      incrementDraft = minutes > 0 ? String(extra) : "";
    });
  });
</script>

<section class="lobby" class:compact aria-labelledby="game-lobby-title" data-testid="game-lobby" data-startable={startable}>
  <div class="head">
    <h3 id="game-lobby-title">{chess ? "Préparer la partie d'échecs" : "Préparer la partie de Puissance 4"}</h3>
    <p class="ui-hint">
      {#if solo}
        {hosting ? "Partie en solo contre un bot : les autres participants la regardent en spectateurs." : "L'hôte joue contre un bot : vous regarderez la partie en spectateur."}
      {:else}
        {hosting ? "Réglez la partie puis lancez-la quand vos deux joueurs sont là." : "Seul l'hôte règle et lance la partie : les options s'affichent ici en direct."}
      {/if}
    </p>
  </div>

  <div class="columns">
    <div class="people">
      <h4>Joueurs</h4>
      <ul data-testid="game-lobby-players">
        {#each players as entry (entry.user_id)}
          <li data-testid="game-lobby-player" data-user={entry.user_id}>
            <span class="name">{nameOf(entry.user_id)}{entry.user_id === selfId ? " (vous)" : ""}</span>
            {#if entry.user_id === session.host_id}
              <span class="ui-badge accent"><Icon name="crown" size={10} /> Hôte</span>
            {/if}
            {#if entry.connected === false}
              <span class="ui-badge warning">Connexion perdue</span>
            {/if}
          </li>
        {:else}
          <li class="empty">Aucun joueur pour l'instant.</li>
        {/each}
      </ul>
      <p class="ui-hint">{spectators} spectateur{spectators > 1 ? "s" : ""}</p>
      {#if hosting}
        <button
          type="button"
          class="button-primary start"
          disabled={!startable}
          data-testid="game-start"
          onclick={() => send({ type: "start" })}
        >
          <Icon name="play" size={16} />
          Lancer la partie
        </button>
        {#if blocker !== ""}
          <p class="ui-hint" data-testid="game-start-blocker">{blocker}</p>
        {/if}
      {:else}
        <p class="ui-hint waiting" role="status">En attente du lancement par l'hôte.</p>
      {/if}
    </div>

    <div class="options" data-testid="game-options">
      <fieldset disabled={!editable} data-testid="game-opponent">
        <legend>Adversaire</legend>
        <div class="choices">
          <label class="ui-choice">
            <input type="radio" name="game-opponent" checked={!solo} data-testid="game-opponent-human" onchange={() => pickOpponent(false)} />
            Humain contre humain
          </label>
          <label class="ui-choice">
            <input type="radio" name="game-opponent" checked={solo} data-testid="game-opponent-bot" onchange={() => pickOpponent(true)} />
            Solo contre un bot
          </label>
        </div>
        {#if solo}
          <div class="levels" role="radiogroup" aria-label="Niveau du bot" data-testid="game-bot-levels">
            {#each view.bot_levels as level (level.key)}
              <label class="ui-choice level" class:unavailable={!level.available} data-testid={`game-bot-${level.key}`} data-available={level.available}>
                <input
                  type="radio"
                  name="game-bot-level"
                  value={level.key}
                  checked={view.options.bot === level.key}
                  disabled={!editable || !level.available}
                  onchange={() => configure({ bot: level.key })}
                />
                <span class="level-name">{levelName(level)}</span>
                <span class="level-note">{levelNote(level)}</span>
              </label>
            {/each}
          </div>
        {/if}
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Format</legend>
        <div class="choices">
          {#each SERIES as series (series)}
            <label class="ui-choice">
              <input
                type="radio"
                name="game-series"
                value={series}
                checked={view.options.series === series}
                data-testid={`game-series-${series}`}
                onchange={() => configure({ series })}
              />
              {seriesLabel(series)}
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>{chess ? "Couleur de l'hôte" : "Premier joueur"}</legend>
        <div class="choices">
          {#each openings as opening (opening.value)}
            <label class="ui-choice">
              <input
                type="radio"
                name="game-opening"
                value={opening.value}
                checked={view.options.opening === opening.value}
                data-testid={`game-opening-${opening.value}`}
                onchange={() => configure({ opening: opening.value })}
              />
              {opening.label}
            </label>
          {/each}
        </div>
        <p class="ui-hint">
          {chess ? "Les couleurs s'inversent à chaque manche et à chaque revanche." : "Le premier joueur alterne à chaque manche et à chaque revanche."}
        </p>
      </fieldset>

      {#if chess}
        <fieldset disabled={!editable} data-testid="game-time-control">
          <legend>Cadence <span class="current">{timeControlLabel(base, increment)} · {timeControlFamily(base, increment)}</span></legend>
          {#each PRESETS as group (group.family)}
            <div class="family">
              <span class="family-name">{group.family}</span>
              <div class="choices">
                {#each group.presets as entry (`${entry.base}+${entry.increment}`)}
                  <label class="ui-choice">
                    <input
                      type="radio"
                      name="game-cadence"
                      checked={base === entry.base && increment === entry.increment}
                      data-testid={`game-cadence-${entry.base}-${entry.increment}`}
                      onchange={() => choose(entry)}
                    />
                    {entry.base === 0 ? "Sans pendule" : `${entry.base / 60}+${entry.increment}`}
                  </label>
                {/each}
              </div>
            </div>
          {/each}
          <form class="custom" class:active={!preset} onsubmit={applyCustom} data-testid="game-custom">
            <span class="family-name">Personnalisée</span>
            <div class="custom-row">
              <label class="ui-form-label" for="game-custom-minutes">Minutes</label>
              <input
                class="ui-field"
                id="game-custom-minutes"
                inputmode="decimal"
                bind:value={minutesDraft}
                data-testid="game-custom-minutes"
              />
              <label class="ui-form-label" for="game-custom-increment">Incrément (s)</label>
              <input
                class="ui-field"
                id="game-custom-increment"
                inputmode="numeric"
                bind:value={incrementDraft}
                data-testid="game-custom-increment"
              />
              <button type="submit" class="button-quiet ui-compact" data-testid="game-custom-apply">Appliquer</button>
            </div>
            {#if customError !== null}
              <p class="ui-hint error" role="alert" data-testid="game-custom-error">{customError}</p>
            {/if}
          </form>
        </fieldset>

        <fieldset disabled={!editable}>
          <legend>Options amicales</legend>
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
        </fieldset>
      {:else}
        <fieldset disabled={!editable}>
          <legend>Temps par coup</legend>
          <div class="choices">
            {#each TURN_CHOICES as choice (choice.value)}
              <label class="ui-choice">
                <input
                  type="radio"
                  name="game-turn"
                  checked={turnSeconds === choice.value}
                  data-testid={`game-turn-${choice.value}`}
                  onchange={() => configure({}, { turn_s: choice.value })}
                />
                {choice.label}
              </label>
            {/each}
          </div>
          <p class="ui-hint">Temps dépassé : le jeton tombe au centre d'office ; deux dépassements de suite font perdre la manche.</p>
        </fieldset>
      {/if}

      <fieldset disabled={!editable}>
        <legend>Salon</legend>
        <RcordSwitch
          checked={view.options.announce}
          label="Publier le résultat dans le salon"
          hint="Une carte de score est postée à la fin du match."
          testid="game-announce"
          disabled={!editable}
          onchange={(value) => configure({ announce: value })}
        />
      </fieldset>
    </div>
  </div>
</section>

<style>
  .lobby {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    padding: 16px;
    overflow-y: auto;
  }
  .lobby.compact {
    gap: 8px;
    padding: 8px;
  }
  .lobby.compact .options,
  .lobby.compact .head .ui-hint {
    display: none;
  }
  .head h3 {
    margin: 0 0 4px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-bold);
  }
  .head .ui-hint {
    margin: 0;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(220px, 280px) minmax(0, 1fr);
    gap: 16px;
    min-width: 0;
  }
  .lobby.compact .columns {
    grid-template-columns: minmax(0, 1fr);
  }
  .people {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  h4,
  legend {
    margin: 0 0 6px;
    padding: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 6px 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  li.empty {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .people .ui-hint {
    margin: 0;
  }
  .start {
    align-self: flex-start;
  }
  .options {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  fieldset .ui-hint {
    margin: 0;
  }
  .current {
    margin-left: 6px;
    color: var(--rcord-text-normal);
    letter-spacing: normal;
    text-transform: none;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .levels {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 6px;
    margin-top: 8px;
  }
  .level {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: 6px;
    min-width: 0;
  }
  .level-name {
    font-variant-numeric: tabular-nums;
  }
  .level-note {
    grid-column: 2;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .level.unavailable .level-name {
    color: var(--rcord-text-muted);
  }
  .family {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .family-name {
    flex: none;
    width: 86px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .custom {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  .custom.active {
    border-color: var(--rcord-border-strong);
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
    width: 72px;
    font-variant-numeric: tabular-nums;
  }
  .error {
    color: var(--rcord-text-danger);
  }
  fieldset:disabled .ui-choice {
    opacity: 0.85;
    cursor: default;
  }
  @media (max-width: 767px) {
    .lobby {
      padding: 12px;
    }
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
    .family {
      flex-direction: column;
      align-items: flex-start;
      gap: 4px;
    }
    .family-name {
      width: auto;
    }
    .start {
      align-self: stretch;
      min-height: 44px;
    }
  }
</style>
