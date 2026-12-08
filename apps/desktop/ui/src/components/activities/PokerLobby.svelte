<script lang="ts">
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import type { BotLevel, PokerBoard, PokerOptions, Progression } from "../../lib/games/pokerView";
  import {
    BOT_LEVELS,
    ODD_CHIP_RULE,
    POKER_BOTS_MAX,
    POKER_EVERY_HANDS,
    POKER_EVERY_MINUTES,
    POKER_SMALL_BLINDS,
    POKER_STACKS,
    POKER_TURNS,
    VIRTUAL_CHIPS,
    blindsLabel,
    chips,
    levelName,
    pokerOptionsPayload,
  } from "../../lib/games/pokerView";
  import type { SelectOption } from "../../lib/selectModel";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = {
    session: ActivitySession;
    board: PokerBoard;
    options: PokerOptions;
    selfId: Id | null;
    hosting: boolean;
    interactive: boolean;
    compact: boolean;
    send: (payload: Record<string, unknown>) => boolean;
    nameOf: (userId: Id | null) => string;
  };

  let { session, board, options, selfId, hosting, interactive, compact, send, nameOf }: Props = $props();

  const editable = $derived(hosting && interactive);
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const spectators = $derived(session.participants.length - players.length);
  const seats = $derived(players.length + options.bots.length);
  const full = $derived(seats >= board.lobby.max || options.bots.length >= POKER_BOTS_MAX);
  const levels: SelectOption<BotLevel>[] = BOT_LEVELS.map((level) => ({ value: level.value, label: level.label, hint: level.hint }));
  const PROGRESSIONS: ReadonlyArray<{ value: Progression; label: string }> = [
    { value: "off", label: "Fixes" },
    { value: "minutes", label: "Selon le temps" },
    { value: "hands", label: "Selon les mains" },
  ];
  const blocker = $derived.by((): string | null => {
    if (players.length === 0) {
      return "Aucun joueur n'est installé à la table.";
    }
    if (seats < 2) {
      return players.length === 1
        ? "Ajoutez au moins un robot pour jouer seul, ou attendez un autre joueur : il faut deux places occupées."
        : "Il faut au moins deux places occupées.";
    }
    if (seats > board.lobby.max) {
      return `Trop de places occupées : ${board.lobby.max} au plus, robots compris. Retirez un robot.`;
    }
    return null;
  });

  function configure(patch: Partial<PokerOptions>): void {
    if (editable) {
      send({ type: "configure", options: pokerOptionsPayload(options, patch) });
    }
  }

  function addBot(): void {
    if (!full) {
      configure({ bots: [...options.bots, options.bots[options.bots.length - 1] ?? "intermediate"] });
    }
  }

  function setBot(index: number, level: BotLevel): void {
    configure({ bots: options.bots.map((entry, at) => (at === index ? level : entry)) });
  }

  function removeBot(index: number): void {
    configure({ bots: options.bots.filter((_, at) => at !== index) });
  }
</script>

<section class="lobby" class:compact aria-labelledby="poker-lobby-title" data-testid="poker-lobby" data-startable={editable && blocker === null}>
  <div class="head">
    <h3 id="poker-lobby-title">Préparer la table</h3>
    <p class="ui-hint" data-testid="poker-seat-count">
      {seats} place{seats > 1 ? "s" : ""} occupée{seats > 1 ? "s" : ""} sur {board.lobby.max} : {players.length} joueur{players.length > 1 ? "s" : ""}, {options.bots.length}
      robot{options.bots.length > 1 ? "s" : ""}.
    </p>
    <p class="chips-note"><Icon name="info" size={14} /> {VIRTUAL_CHIPS}</p>
  </div>

  <div class="columns">
    <div class="people">
      <h4>Joueurs</h4>
      <ul data-testid="poker-lobby-players">
        {#each players as entry (entry.user_id)}
          <li>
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

      <h4>Robots</h4>
      <ul class="bots" data-testid="poker-lobby-bots">
        {#each options.bots as level, index (index)}
          <li data-testid="poker-bot-row" data-level={level}>
            <span class="name"><span class="bot-mark"><Icon name="bot" size={14} /></span>Robot {index + 1}</span>
            {#if editable}
              <span class="pick">
                <RcordSelect
                  value={level}
                  options={levels}
                  label={`Niveau du robot ${index + 1}`}
                  compact
                  testid={`poker-bot-level-${index + 1}`}
                  onchange={(next: BotLevel) => setBot(index, next)}
                />
              </span>
              <button
                type="button"
                class="icon-button"
                title={`Retirer le robot ${index + 1}`}
                aria-label={`Retirer le robot ${index + 1}`}
                data-testid={`poker-bot-remove-${index + 1}`}
                onclick={() => removeBot(index)}
              >
                <Icon name="close" size={14} />
              </button>
            {:else}
              <span class="ui-badge">{levelName(level)}</span>
            {/if}
          </li>
        {:else}
          <li class="empty">Aucun robot.</li>
        {/each}
      </ul>
      {#if editable}
        <button type="button" class="button-quiet ui-compact add" disabled={full} data-testid="poker-bot-add" onclick={addBot}>
          <Icon name="plus" size={14} /> Ajouter un robot
        </button>
        {#if full}
          <p class="ui-hint">La table est complète : {board.lobby.max} places au plus.</p>
        {/if}
      {/if}

      {#if hosting}
        <button type="button" class="button-primary start" disabled={!editable || blocker !== null} data-testid="poker-start" onclick={() => send({ type: "start" })}>
          <Icon name="play" size={16} />
          Lancer la partie
        </button>
        {#if blocker !== null}
          <p class="ui-hint" data-testid="poker-start-blocker">{blocker}</p>
        {/if}
      {:else}
        <p class="ui-hint" role="status">En attente du lancement par l'hôte.</p>
      {/if}
    </div>

    <div class="options" data-testid="poker-options">
      <fieldset disabled={!editable}>
        <legend>Tapis de départ</legend>
        <div class="choices">
          {#each POKER_STACKS as stack (stack)}
            <label class="ui-choice">
              <input type="radio" name="poker-stack" checked={options.stack === stack} data-testid={`poker-stack-${stack}`} onchange={() => configure({ stack })} />
              {chips(stack)}
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Blindes de départ</legend>
        <div class="choices">
          {#each POKER_SMALL_BLINDS as small (small)}
            <label class="ui-choice">
              <input
                type="radio"
                name="poker-blinds"
                checked={options.small_blind === small}
                data-testid={`poker-blinds-${small}`}
                onchange={() => configure({ small_blind: small })}
              />
              {blindsLabel(small, small * 2)}
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Montée des blindes</legend>
        <div class="choices">
          {#each PROGRESSIONS as entry (entry.value)}
            <label class="ui-choice">
              <input
                type="radio"
                name="poker-progression"
                checked={options.progression === entry.value}
                data-testid={`poker-progression-${entry.value}`}
                onchange={() => configure({ progression: entry.value })}
              />
              {entry.label}
            </label>
          {/each}
        </div>
        {#if options.progression !== "off"}
          {@const every = options.progression === "minutes" ? POKER_EVERY_MINUTES : POKER_EVERY_HANDS}
          <div class="choices">
            {#each every as value (value)}
              <label class="ui-choice">
                <input type="radio" name="poker-every" checked={options.every === value} data-testid={`poker-every-${value}`} onchange={() => configure({ every: value })} />
                {options.progression === "minutes" ? `Toutes les ${value} min` : `Toutes les ${value} mains`}
              </label>
            {/each}
          </div>
          <p class="ui-hint">Le niveau suivant est annoncé à la table et s'applique à la main qui suit l'échéance.</p>
        {/if}
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Temps de parole</legend>
        <div class="choices">
          {#each POKER_TURNS as seconds (seconds)}
            <label class="ui-choice">
              <input type="radio" name="poker-turn" checked={options.turn_s === seconds} data-testid={`poker-turn-${seconds}`} onchange={() => configure({ turn_s: seconds })} />
              {seconds} s
            </label>
          {/each}
        </div>
        <p class="ui-hint">À l'échéance, la main checke si c'est gratuit, sinon elle se couche.</p>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Fin de partie</legend>
        <RcordSwitch
          checked={options.announce}
          label="Publier le classement dans le salon"
          hint="Une carte de résultat est postée quand il ne reste qu'un tapis."
          testid="poker-announce"
          disabled={!editable}
          onchange={(value) => configure({ announce: value })}
        />
      </fieldset>

      <p class="ui-hint rule">{ODD_CHIP_RULE}</p>
    </div>
  </div>
</section>

<style>
  .lobby {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    padding: 16px;
    overflow: auto;
  }
  .lobby.compact {
    gap: 8px;
    padding: 8px;
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .head h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
  }
  .chips-note {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(220px, 300px) minmax(0, 1fr);
    gap: 16px;
    min-width: 0;
  }
  .people,
  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  h4 {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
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
  }
  .bots li {
    flex-wrap: nowrap;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bot-mark {
    display: inline-flex;
    margin-right: 4px;
    color: var(--rcord-text-muted);
    vertical-align: -2px;
  }
  .bots .name {
    flex: none;
    width: 8ch;
  }
  .pick {
    flex: 1 1 auto;
    min-width: 0;
  }
  .empty {
    color: var(--rcord-text-muted);
  }
  .add,
  .start {
    align-self: flex-start;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  legend {
    padding: 0 4px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  p {
    margin: 0;
  }
  @media (max-width: 767px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
