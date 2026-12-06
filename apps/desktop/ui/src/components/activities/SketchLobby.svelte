<script lang="ts">
  import { untrack } from "svelte";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { SKETCH_DRAW, SKETCH_HINTS, SKETCH_ROUNDS, SKETCH_SOLO, sketchOptionsPayload } from "../../lib/games/partyView";
  import type { SketchBoard, SketchOptions } from "../../lib/games/partyView";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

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

  const editable = $derived(hosting && interactive);
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const spectators = $derived(session.participants.length - players.length);
  const connected = $derived(players.filter((entry) => entry.connected !== false));
  const hostPlays = $derived(connected.some((entry) => entry.user_id === session.host_id));
  const solo = $derived(connected.length <= 1);
  const startable = $derived(editable && hostPlays);
  const packName = $derived(board.packs.find((pack) => pack.id === options.pack)?.name ?? options.pack);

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
    return hints === 0 ? "Aucun" : `${hints} lettre${hints > 1 ? "s" : ""}`;
  }

  $effect(() => {
    const custom = board.custom;
    untrack(() => {
      wordsDraft = custom.join(", ");
    });
  });
</script>

<section class="lobby" class:compact aria-labelledby="sketch-lobby-title" data-testid="sketch-lobby" data-startable={startable}>
  <div class="head">
    <h3 id="sketch-lobby-title">Préparer Sketch &amp; Guess</h3>
    <p class="ui-hint">
      {#if solo}
        Vous êtes seul : la partie se joue en entraînement, avec ou sans chrono, et vos dessins rejoignent la galerie.
      {:else}
        {connected.length} joueurs : chacun dessine à son tour pendant que les autres devinent.
      {/if}
    </p>
  </div>

  <div class="columns">
    <div class="people">
      <h4>Joueurs</h4>
      <ul data-testid="sketch-lobby-players">
        {#each players as entry (entry.user_id)}
          <li data-user={entry.user_id}>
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
        <button type="button" class="button-primary start" disabled={!startable} data-testid="sketch-start" onclick={() => send({ type: "start" })}>
          <Icon name="play" size={16} />
          {solo ? "Lancer l'entraînement" : "Lancer la partie"}
        </button>
        {#if !hostPlays}
          <p class="ui-hint" data-testid="sketch-start-blocker">L'hôte doit être installé comme joueur pour lancer la partie.</p>
        {/if}
      {:else}
        <p class="ui-hint" role="status">En attente du lancement par l'hôte.</p>
      {/if}
    </div>

    <div class="options" data-testid="sketch-options">
      <fieldset disabled={!editable}>
        <legend>Manches</legend>
        <div class="choices">
          {#each SKETCH_ROUNDS as rounds (rounds)}
            <label class="ui-choice">
              <input type="radio" name="sketch-rounds" checked={options.rounds === rounds} data-testid={`sketch-rounds-${rounds}`} onchange={() => configure({ rounds })} />
              {rounds}
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Temps pour dessiner</legend>
        <div class="choices">
          {#each SKETCH_DRAW as seconds (seconds)}
            <label class="ui-choice">
              <input type="radio" name="sketch-draw" checked={options.draw_s === seconds} data-testid={`sketch-draw-${seconds}`} onchange={() => configure({ draw_s: seconds })} />
              {seconds} s
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Indices</legend>
        <div class="choices">
          {#each SKETCH_HINTS as hints (hints)}
            <label class="ui-choice">
              <input type="radio" name="sketch-hints" checked={options.hints === hints} data-testid={`sketch-hints-${hints}`} onchange={() => configure({ hints })} />
              {hintLabel(hints)}
            </label>
          {/each}
        </div>
        <p class="ui-hint">Des lettres se dévoilent au fil du temps, jamais plus de la moitié du mot.</p>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Mots</legend>
        <label class="ui-form-label" for="sketch-pack">Thème</label>
        <select
          id="sketch-pack"
          class="ui-field"
          value={options.pack}
          data-testid="sketch-pack"
          onchange={(event) => configure({ pack: event.currentTarget.value })}
        >
          {#each board.packs as pack (pack.id)}
            <option value={pack.id}>{pack.name} ({pack.size} mots)</option>
          {/each}
        </select>
        {#if hosting}
          <form class="words" onsubmit={saveWords} data-testid="sketch-words-form">
            <label class="ui-form-label" for="sketch-words">Mots personnalisés</label>
            <textarea
              id="sketch-words"
              class="ui-field"
              rows="3"
              maxlength="8192"
              placeholder="Séparez les mots par des virgules ou des retours à la ligne"
              bind:value={wordsDraft}
              data-testid="sketch-words"
            ></textarea>
            <p class="ui-hint">
              {board.customMax} mots au plus, {board.customChars} caractères chacun, lettres seulement. Ils restent sur le serveur et ne sont jamais montrés aux joueurs.
            </p>
            <button type="submit" class="button-quiet ui-compact" data-testid="sketch-words-save">Enregistrer les mots</button>
            {#if wordsNote !== null}
              <p class="ui-hint" role="status">{wordsNote}</p>
            {/if}
          </form>
        {/if}
        <p class="ui-hint" data-testid="sketch-words-count">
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
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Entraînement solo</legend>
        <div class="choices">
          {#each SKETCH_SOLO as choice (choice.value)}
            <label class="ui-choice">
              <input type="radio" name="sketch-solo" checked={options.solo_s === choice.value} data-testid={`sketch-solo-${choice.value}`} onchange={() => configure({ solo_s: choice.value })} />
              {choice.label}
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Salon</legend>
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
      </fieldset>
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
  .head h3 {
    margin: 0 0 4px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
  }
  .head p {
    margin: 0;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(200px, 260px) minmax(0, 1fr);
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
  .name {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty {
    color: var(--rcord-text-muted);
  }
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
    gap: 6px;
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .words textarea {
    resize: vertical;
    min-height: 64px;
  }
  .words button {
    align-self: flex-start;
  }
  .ui-form-label {
    margin: 0;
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
