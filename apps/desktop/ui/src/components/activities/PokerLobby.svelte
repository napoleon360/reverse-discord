<script lang="ts">
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { pickOptions, playersBadge } from "../../lib/games/lobbyKit";
  import type { PresetSpec } from "../../lib/games/lobbyKit";
  import { rememberLast } from "../../lib/games/lobbyStore";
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

  const uid = $props.id();
  const editable = $derived(hosting && interactive);
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const seats = $derived(players.length + options.bots.length);
  const full = $derived(seats >= board.lobby.max || options.bots.length >= POKER_BOTS_MAX);
  const levels: SelectOption<BotLevel>[] = BOT_LEVELS.map((level) => ({ value: level.value, label: level.label, hint: level.hint }));
  const PROGRESSIONS: ReadonlyArray<{ value: Progression; label: string }> = [
    { value: "off", label: "Fixes" },
    { value: "minutes", label: "Selon le temps" },
    { value: "hands", label: "Selon les mains" },
  ];
  const SPEC: PresetSpec = {
    stack: { kind: "one", values: POKER_STACKS },
    small_blind: { kind: "one", values: POKER_SMALL_BLINDS },
    progression: { kind: "one", values: ["off", "minutes", "hands"] },
    every: { kind: "one", values: [0, ...POKER_EVERY_MINUTES, ...POKER_EVERY_HANDS] },
    turn_s: { kind: "one", values: POKER_TURNS },
    bots: { kind: "many", values: BOT_LEVELS.map((level) => level.value), max: POKER_BOTS_MAX },
    announce: { kind: "flag" },
  };
  const current = $derived<Record<string, unknown>>({ ...options, bots: [...options.bots] });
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
  const progressionText = $derived(
    options.progression === "off"
      ? "blindes fixes"
      : options.progression === "minutes"
        ? `blindes qui montent toutes les ${options.every} min`
        : `blindes qui montent toutes les ${options.every} mains`,
  );
  const recap = $derived(
    `Tapis de ${chips(options.stack)} · blindes ${blindsLabel(options.small_blind, options.small_blind * 2)}, ${progressionText} · ${options.turn_s} s pour décider · ${seats}/${board.lobby.max} places`,
  );
  const badges = $derived([
    { icon: "users" as const, text: playersBadge(2, board.lobby.max) },
    { icon: "clock" as const, text: `${options.turn_s} s pour décider`, testid: "poker-lobby-pace" },
    { icon: "bot" as const, text: "Robots disponibles" },
    { icon: "cards" as const, text: "Texas Hold'em sans limite" },
  ]);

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

  function start(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, "poker", pickOptions(current, SPEC));
    }
  }
</script>

<ActivityLobbyShell
  game="poker"
  title="Poker Texas Hold'em"
  subtitle="Réglez la table, installez des robots si besoin, puis distribuez la première main."
  {badges}
  testid="poker-lobby"
  {compact}
  startable={editable && blocker === null}
  {recap}
  notice={VIRTUAL_CHIPS}
>
  {#snippet presets()}
    <LobbyPresets game="poker" {current} spec={SPEC} {editable} {selfId} apply={(patch) => configure(patch as Partial<PokerOptions>)} />
  {/snippet}

  {#snippet settings()}
    <div class="options" data-testid="poker-options">
      <LobbyField label="Tapis de départ">
        {#snippet children(labelId)}
          <RcordSegmented
            value={options.stack}
            options={POKER_STACKS.map((stack) => ({ value: stack, label: chips(stack), testid: `poker-stack-${stack}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(stack: number) => configure({ stack })}
          />
        {/snippet}
      </LobbyField>

      <LobbyField label="Blindes de départ">
        {#snippet children(labelId)}
          <RcordSegmented
            value={options.small_blind}
            options={POKER_SMALL_BLINDS.map((small) => ({ value: small, label: blindsLabel(small, small * 2), testid: `poker-blinds-${small}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(small: number) => configure({ small_blind: small })}
          />
        {/snippet}
      </LobbyField>

      <LobbyField
        label="Montée des blindes"
        hint={options.progression === "off" ? undefined : "Le niveau suivant est annoncé à la table et s'applique à la main qui suit l'échéance."}
      >
        {#snippet children(labelId, hintId)}
          <RcordSegmented
            value={options.progression}
            options={PROGRESSIONS.map((entry) => ({ value: entry.value, label: entry.label, testid: `poker-progression-${entry.value}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(progression: Progression) => configure({ progression })}
          />
          {#if options.progression !== "off"}
            {@const every = options.progression === "minutes" ? POKER_EVERY_MINUTES : POKER_EVERY_HANDS}
            <RcordSegmented
              value={options.every}
              options={every.map((value) => ({
                value,
                label: options.progression === "minutes" ? `Toutes les ${value} min` : `Toutes les ${value} mains`,
                testid: `poker-every-${value}`,
              }))}
              label="Fréquence de la montée"
              describedby={hintId}
              compact
              disabled={!editable}
              onchange={(value: number) => configure({ every: value })}
            />
          {/if}
        {/snippet}
      </LobbyField>

      <LobbyField label="Temps de parole" hint="À l'échéance, la main checke si c'est gratuit, sinon elle se couche.">
        {#snippet children(labelId, hintId)}
          <RcordSegmented
            value={options.turn_s}
            options={POKER_TURNS.map((seconds) => ({ value: seconds, label: `${seconds} s`, testid: `poker-turn-${seconds}` }))}
            labelledby={labelId}
            describedby={hintId}
            disabled={!editable}
            onchange={(seconds: number) => configure({ turn_s: seconds })}
          />
        {/snippet}
      </LobbyField>

      <RcordSwitch
        checked={options.announce}
        label="Publier le classement dans le salon"
        hint="Une carte de résultat est postée quand il ne reste qu'un tapis."
        testid="poker-announce"
        disabled={!editable}
        onchange={(value) => configure({ announce: value })}
      />

      <p class="rule">{ODD_CHIP_RULE}</p>
    </div>
  {/snippet}

  {#snippet salon()}
    <p class="seat-count" data-testid="poker-seat-count">
      {seats} place{seats > 1 ? "s" : ""} occupée{seats > 1 ? "s" : ""} sur {board.lobby.max} : {players.length} joueur{players.length > 1 ? "s" : ""}, {options.bots.length}
      robot{options.bots.length > 1 ? "s" : ""}.
    </p>
    <LobbyRoster {session} {selfId} {nameOf} testid="poker-lobby-players" heading="Joueurs et robots">
      {#snippet bots()}
        {#each options.bots as level, index (index)}
          <LobbySeat name={`Robot ${index + 1}`} bot level={level} testid="poker-bot-row">
            {#snippet trailing()}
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
            {/snippet}
          </LobbySeat>
        {/each}
      {/snippet}
    </LobbyRoster>
    {#if editable}
      <button type="button" class="button-secondary ui-compact add" disabled={full} data-testid="poker-bot-add" onclick={addBot}>
        <Icon name="bot" size={14} /> Ajouter un robot
      </button>
      {#if full}
        <p class="hint">La table est complète : {board.lobby.max} places au plus.</p>
      {/if}
    {/if}
  {/snippet}

  {#snippet actions()}
    {#if hosting}
      {#if blocker !== null}
        <p class="blocker" id={`${uid}-blocker`} data-testid="poker-start-blocker">{blocker}</p>
      {/if}
      <LobbyStart
        label="Lancer la partie"
        disabled={!editable || blocker !== null}
        describedby={blocker !== null ? `${uid}-blocker` : undefined}
        testid="poker-start"
        onclick={start}
      />
    {:else}
      <p class="blocker" role="status"><Icon name="hourglass" size={14} /> En attente du lancement par l'hôte.</p>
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
  .rule,
  .hint,
  .seat-count {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  .pick {
    display: inline-flex;
    min-width: 0;
    max-width: 160px;
  }
  .add {
    align-self: flex-start;
  }
  .blocker {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 420px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
</style>
