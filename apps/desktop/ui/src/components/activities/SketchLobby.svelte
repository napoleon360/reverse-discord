<script lang="ts">
  import { untrack } from "svelte";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { aboutMinutes, pickOptions, playersBadge } from "../../lib/games/lobbyKit";
  import type { PresetSpec } from "../../lib/games/lobbyKit";
  import { rememberLast } from "../../lib/games/lobbyStore";
  import { SKETCH_DRAW, SKETCH_HINTS, SKETCH_ROUNDS, SKETCH_SOLO, sketchOptionsPayload } from "../../lib/games/partyView";
  import type { SketchBoard, SketchOptions } from "../../lib/games/partyView";
  import type { SelectOption } from "../../lib/selectModel";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ActivityLobbyShell from "./lobby/ActivityLobbyShell.svelte";
  import LobbyField from "./lobby/LobbyField.svelte";
  import LobbyPresets from "./lobby/LobbyPresets.svelte";
  import LobbyRoster from "./lobby/LobbyRoster.svelte";
  import LobbyStart from "./lobby/LobbyStart.svelte";

  type Props = {
    session: ActivitySession;
    board: SketchBoard;
    options: SketchOptions;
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
  const connected = $derived(players.filter((entry) => entry.connected !== false));
  const hostPlays = $derived(connected.some((entry) => entry.user_id === session.host_id));
  const solo = $derived(connected.length <= 1);
  const startable = $derived(editable && hostPlays);
  const packName = $derived(board.packs.find((pack) => pack.id === options.pack)?.name ?? options.pack);
  const packOptions = $derived<SelectOption<string>[]>(board.packs.map((pack) => ({ value: pack.id, label: pack.name, hint: `${pack.size} mots` })));
  const spec = $derived<PresetSpec>({
    rounds: { kind: "one", values: SKETCH_ROUNDS },
    draw_s: { kind: "one", values: SKETCH_DRAW },
    hints: { kind: "one", values: SKETCH_HINTS },
    pack: { kind: "one", values: board.packs.map((pack) => pack.id) },
    solo_s: { kind: "one", values: SKETCH_SOLO.map((choice) => choice.value) },
    announce: { kind: "flag" },
    gallery: { kind: "flag" },
  });
  const current = $derived<Record<string, unknown>>({ ...sketchOptionsPayload(options) });
  const turns = $derived(Math.max(1, connected.length) * options.rounds);
  const recap = $derived(
    solo
      ? `Entraînement solo · thème ${packName} · ${SKETCH_SOLO.find((choice) => choice.value === options.solo_s)?.label ?? ""} par dessin`
      : `${options.rounds} manche${options.rounds > 1 ? "s" : ""} · ${options.draw_s} s par dessin · ${hintLabel(options.hints).toLowerCase()} d'indice · thème ${packName} · ${aboutMinutes(turns * (options.draw_s + 15))}`,
  );
  const badges = $derived([
    { icon: "users" as const, text: playersBadge(1, session.max_players) },
    { icon: "clock" as const, text: solo ? "Entraînement solo" : aboutMinutes(turns * (options.draw_s + 15)) },
    { icon: "pencil" as const, text: "Dessin à main levée" },
  ]);

  let wordsDraft = $state("");
  let wordsNote = $state<string | null>(null);

  function configure(patch: Partial<SketchOptions>): void {
    if (editable) {
      send({ type: "configure", options: sketchOptionsPayload(options, patch) });
    }
  }

  function saveWords(event: SubmitEvent): void {
    event.preventDefault();
    if (!editable) {
      return;
    }
    wordsNote = send({ type: "words", words: wordsDraft }) ? "Liste envoyée : le nombre de mots retenus s'affiche ci-dessous." : null;
  }

  function hintLabel(hints: number): string {
    return hints === 0 ? "Aucune lettre" : `${hints} lettre${hints > 1 ? "s" : ""}`;
  }

  function start(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, "sketch", pickOptions(current, spec));
    }
  }

  $effect(() => {
    const custom = board.custom;
    untrack(() => {
      wordsDraft = custom.join(", ");
    });
  });
</script>

<ActivityLobbyShell
  game="sketch"
  title={"Sketch & Guess"}
  subtitle={solo
    ? "Vous êtes seul : la partie se joue en entraînement, avec ou sans chrono, et vos dessins rejoignent la galerie."
    : `${connected.length} joueurs : chacun dessine à son tour pendant que les autres devinent.`}
  {badges}
  testid="sketch-lobby"
  {compact}
  {startable}
  {recap}
>
  {#snippet presets()}
    <LobbyPresets game="sketch" {current} {spec} {editable} {selfId} apply={(patch) => configure(patch as Partial<SketchOptions>)} />
  {/snippet}

  {#snippet settings()}
    <div class="options" data-testid="sketch-options">
      <LobbyField label="Manches">
        {#snippet children(labelId)}
          <RcordSegmented
            value={options.rounds}
            options={SKETCH_ROUNDS.map((rounds) => ({ value: rounds, label: String(rounds), testid: `sketch-rounds-${rounds}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(rounds: number) => configure({ rounds })}
          />
        {/snippet}
      </LobbyField>

      <LobbyField label="Temps pour dessiner">
        {#snippet children(labelId)}
          <RcordSegmented
            value={options.draw_s}
            options={SKETCH_DRAW.map((seconds) => ({ value: seconds, label: `${seconds} s`, testid: `sketch-draw-${seconds}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(seconds: number) => configure({ draw_s: seconds })}
          />
        {/snippet}
      </LobbyField>

      <LobbyField label="Indices" hint="Des lettres se dévoilent au fil du temps, jamais plus de la moitié du mot.">
        {#snippet children(labelId, hintId)}
          <RcordSegmented
            value={options.hints}
            options={SKETCH_HINTS.map((hints) => ({ value: hints, label: hints === 0 ? "Aucun" : hintLabel(hints), testid: `sketch-hints-${hints}` }))}
            labelledby={labelId}
            describedby={hintId}
            disabled={!editable}
            onchange={(hints: number) => configure({ hints })}
          />
        {/snippet}
      </LobbyField>

      <LobbyField label="Thème des mots">
        {#snippet children(labelId)}
          <RcordSelect
            value={options.pack}
            options={packOptions}
            labelledby={labelId}
            testid="sketch-pack"
            disabled={!editable}
            block
            onchange={(pack: string) => configure({ pack })}
          />
        {/snippet}
      </LobbyField>

      {#if hosting}
        <form class="words" onsubmit={saveWords} data-testid="sketch-words-form">
          <label class="ui-form-label" for={`${uid}-words`}>Mots personnalisés</label>
          <textarea
            id={`${uid}-words`}
            class="ui-field"
            rows="3"
            maxlength="8192"
            placeholder="Séparez les mots par des virgules ou des retours à la ligne"
            disabled={!editable}
            bind:value={wordsDraft}
            data-testid="sketch-words"
          ></textarea>
          <p class="hint">
            {board.customMax} mots au plus, {board.customChars} caractères chacun, lettres seulement. Ils restent sur le serveur et ne sont jamais montrés aux joueurs.
          </p>
          <button type="submit" class="button-secondary ui-compact save" disabled={!editable} data-testid="sketch-words-save">Enregistrer les mots</button>
          {#if wordsNote !== null}
            <p class="hint" role="status">{wordsNote}</p>
          {/if}
        </form>
      {/if}
      <p class="hint" data-testid="sketch-words-count">
        {options.customWords === 0 ? "Aucun mot personnalisé." : `${options.customWords} mot${options.customWords > 1 ? "s" : ""} personnalisé${options.customWords > 1 ? "s" : ""}.`}
        Thème actuel : {packName}.
      </p>
      <RcordSwitch
        checked={options.custom_only}
        label="Uniquement les mots personnalisés"
        hint="Il en faut au moins trois."
        testid="sketch-custom-only"
        disabled={!editable || (options.customWords < 3 && !options.custom_only)}
        onchange={(value) => configure({ custom_only: value })}
      />

      <LobbyField label="Entraînement solo" hint="Le chrono de chaque dessin quand vous jouez seul.">
        {#snippet children(labelId, hintId)}
          <RcordSegmented
            value={options.solo_s}
            options={SKETCH_SOLO.map((choice) => ({ value: choice.value, label: choice.label, testid: `sketch-solo-${choice.value}` }))}
            labelledby={labelId}
            describedby={hintId}
            disabled={!editable}
            onchange={(seconds: number) => configure({ solo_s: seconds })}
          />
        {/snippet}
      </LobbyField>

      <div class="switches">
        <RcordSwitch
          checked={options.announce}
          label="Publier le podium dans le salon"
          hint="Une carte de score est postée à la fin d'une partie à plusieurs."
          testid="sketch-announce"
          disabled={!editable}
          onchange={(value) => configure({ announce: value })}
        />
        <RcordSwitch
          checked={options.gallery}
          label="Galerie des dessins"
          hint="Chaque dessin terminé est gardé sur votre appareil, téléchargeable en PNG."
          testid="sketch-gallery"
          disabled={!editable}
          onchange={(value) => configure({ gallery: value })}
        />
      </div>
    </div>
  {/snippet}

  {#snippet salon()}
    <LobbyRoster {session} {selfId} {nameOf} testid="sketch-lobby-players" />
  {/snippet}

  {#snippet actions()}
    {#if hosting}
      {#if !hostPlays}
        <p class="blocker" id={`${uid}-blocker`} data-testid="sketch-start-blocker">L'hôte doit être installé comme joueur pour lancer la partie.</p>
      {/if}
      <LobbyStart
        label={solo ? "Lancer l'entraînement" : "Lancer la partie"}
        disabled={!startable}
        describedby={hostPlays ? undefined : `${uid}-blocker`}
        testid="sketch-start"
        onclick={start}
      />
    {:else}
      <p class="blocker" role="status"><Icon name="hourglass" size={14} /> En attente du lancement par l'hôte.</p>
    {/if}
  {/snippet}
</ActivityLobbyShell>

<style>
  .options,
  .switches {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .switches {
    gap: 8px;
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .words .ui-form-label {
    margin: 0;
  }
  .save {
    align-self: flex-start;
  }
  .hint,
  .blocker {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  .blocker {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 420px;
  }
</style>
