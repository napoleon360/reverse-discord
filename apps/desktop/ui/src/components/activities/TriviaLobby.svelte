<script lang="ts">
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { QUIZ_TEMPLATE, TRIVIA_COUNTS, TRIVIA_TIMES, triviaOptionsPayload } from "../../lib/games/partyView";
  import { importQuiz } from "../../lib/games/quizImport";
  import type { TriviaBoard, TriviaOptions } from "../../lib/games/partyView";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = {
    session: ActivitySession;
    board: TriviaBoard;
    options: TriviaOptions;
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
  const importing = $derived(options.source === "import");
  const startable = $derived(editable && hostPlays && (!importing || options.imported !== null));
  const pool = $derived(
    board.categories
      .filter((category) => options.categories.length === 0 || options.categories.includes(category.id))
      .reduce((total, category) => total + category.size, 0),
  );

  let pasted = $state("");
  let busy = $state(false);
  let outcome = $state<{ ok: boolean; text: string } | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);

  function configure(patch: Partial<TriviaOptions>): void {
    if (editable) {
      send({ type: "configure", options: triviaOptionsPayload(options, patch) });
    }
  }

  function toggleCategory(id: string, on: boolean): void {
    const current = options.categories.length === 0 ? board.categories.map((category) => category.id) : options.categories;
    const next = on ? [...new Set([...current, id])] : current.filter((entry) => entry !== id);
    if (next.length === 0) {
      return;
    }
    configure({ categories: next.length === board.categories.length ? [] : next });
  }

  async function upload(raw: string): Promise<void> {
    if (!editable || busy) {
      return;
    }
    busy = true;
    outcome = null;
    const result = await importQuiz(session.session_id, raw, board.importBytes);
    busy = false;
    if (result.ok) {
      outcome = { ok: true, text: `« ${result.title} » importé : ${result.count} question${result.count > 1 ? "s" : ""}. Il reste en mémoire le temps de la session.` };
      pasted = "";
    } else {
      outcome = { ok: false, text: result.message };
    }
  }

  async function fromFile(event: Event & { currentTarget: HTMLInputElement }): Promise<void> {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (file === undefined) {
      return;
    }
    if (file.size > board.importBytes) {
      outcome = { ok: false, text: "Fichier trop volumineux : 256 Kio au plus." };
      return;
    }
    await upload(await file.text());
  }

  function copyTemplate(): void {
    navigator.clipboard
      .writeText(QUIZ_TEMPLATE)
      .then(() => {
        outcome = { ok: true, text: "Modèle copié dans le presse-papiers." };
      })
      .catch(() => {
        outcome = { ok: false, text: "Copie refusée par le navigateur : téléchargez le modèle à la place." };
      });
  }

  function downloadTemplate(): void {
    saveBlob(new Blob([QUIZ_TEMPLATE], { type: "application/json" }), "modele-quiz-rcord.json");
  }
</script>

<section class="lobby" class:compact aria-labelledby="trivia-lobby-title" data-testid="trivia-lobby" data-startable={startable}>
  <div class="head">
    <h3 id="trivia-lobby-title">Préparer le quiz</h3>
    <p class="ui-hint">
      {connected.length <= 1
        ? "Vous jouez seul : chaque réponse est révélée aussitôt, à votre rythme."
        : `${connected.length} joueurs répondent en même temps : la vitesse et les séries rapportent des points.`}
    </p>
  </div>

  <div class="columns">
    <div class="people">
      <h4>Joueurs</h4>
      <ul data-testid="trivia-lobby-players">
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
      {#if hosting}
        <button type="button" class="button-primary start" disabled={!startable} data-testid="trivia-start" onclick={() => send({ type: "start" })}>
          <Icon name="play" size={16} />
          Lancer le quiz
        </button>
        {#if !hostPlays}
          <p class="ui-hint">L'hôte doit être installé comme joueur pour lancer le quiz.</p>
        {:else if importing && options.imported === null}
          <p class="ui-hint">Importez d'abord votre quiz, ou revenez à la banque rcord.</p>
        {/if}
      {:else}
        <p class="ui-hint" role="status">En attente du lancement par l'hôte.</p>
      {/if}
    </div>

    <div class="options" data-testid="trivia-options">
      <fieldset disabled={!editable}>
        <legend>Questions</legend>
        <div class="choices">
          <label class="ui-choice">
            <input type="radio" name="trivia-source" checked={!importing} data-testid="trivia-source-bank" onchange={() => configure({ source: "bank" })} />
            Banque rcord
          </label>
          <label class="ui-choice">
            <input
              type="radio"
              name="trivia-source"
              checked={importing}
              disabled={!editable || options.imported === null}
              data-testid="trivia-source-import"
              onchange={() => configure({ source: "import" })}
            />
            {options.imported === null ? "Quiz importé (aucun)" : `${options.imported.title} (${options.imported.count})`}
          </label>
        </div>
      </fieldset>

      {#if !importing}
        <fieldset disabled={!editable} data-testid="trivia-categories">
          <legend>Catégories</legend>
          <div class="grid">
            {#each board.categories as category (category.id)}
              <label class="ui-choice">
                <input
                  type="checkbox"
                  checked={options.categories.length === 0 || options.categories.includes(category.id)}
                  data-testid={`trivia-category-${category.id}`}
                  onchange={(event) => toggleCategory(category.id, event.currentTarget.checked)}
                />
                {category.name}
              </label>
            {/each}
          </div>
          <p class="ui-hint">{pool} questions disponibles avec cette sélection.</p>
        </fieldset>

        <fieldset disabled={!editable}>
          <legend>Nombre de questions</legend>
          <div class="choices">
            {#each TRIVIA_COUNTS as count (count)}
              <label class="ui-choice">
                <input type="radio" name="trivia-count" checked={options.count === count} data-testid={`trivia-count-${count}`} onchange={() => configure({ count })} />
                {count}
              </label>
            {/each}
          </div>
        </fieldset>
      {/if}

      <fieldset disabled={!editable}>
        <legend>Temps par question</legend>
        <div class="choices">
          {#each TRIVIA_TIMES as seconds (seconds)}
            <label class="ui-choice">
              <input type="radio" name="trivia-time" checked={options.answer_s === seconds} data-testid={`trivia-time-${seconds}`} onchange={() => configure({ answer_s: seconds })} />
              {seconds} s
            </label>
          {/each}
        </div>
      </fieldset>

      <fieldset disabled={!editable}>
        <legend>Fin de partie</legend>
        <RcordSwitch
          checked={options.review}
          label="Proposer de réviser les erreurs"
          hint="Une manche de rattrapage avec les questions manquées."
          testid="trivia-review"
          disabled={!editable}
          onchange={(value) => configure({ review: value })}
        />
        <RcordSwitch
          checked={options.announce}
          label="Publier le podium dans le salon"
          hint="Une carte de score est postée à la fin d'un quiz à plusieurs."
          testid="trivia-announce"
          disabled={!editable}
          onchange={(value) => configure({ announce: value })}
        />
      </fieldset>

      {#if hosting}
        <fieldset class="import" disabled={!editable || busy} data-testid="trivia-import">
          <legend>Importer votre quiz</legend>
          <p class="ui-hint">
            Un fichier JSON de {board.importQuestions} questions au plus, 4 choix chacune. Il reste en mémoire sur le serveur le temps de la session, jamais écrit sur disque.
          </p>
          <div class="row">
            <button type="button" class="button-quiet ui-compact" data-testid="trivia-import-file" onclick={() => fileInput?.click()}>
              <Icon name="upload" size={14} /> Choisir un fichier
            </button>
            <input bind:this={fileInput} type="file" accept=".json,application/json" class="sr-only" tabindex="-1" aria-hidden="true" onchange={fromFile} />
            <button type="button" class="button-quiet ui-compact" data-testid="trivia-template-copy" onclick={copyTemplate}>
              <Icon name="copy" size={14} /> Copier le modèle
            </button>
            <button type="button" class="button-quiet ui-compact" data-testid="trivia-template-download" onclick={downloadTemplate}>
              <Icon name="download" size={14} /> Télécharger le modèle
            </button>
          </div>
          <label class="ui-form-label" for="trivia-paste">Ou collez le JSON ici</label>
          <textarea id="trivia-paste" class="ui-field mono" rows="5" spellcheck="false" placeholder={QUIZ_TEMPLATE} bind:value={pasted} data-testid="trivia-paste"></textarea>
          <div class="row">
            <button type="button" class="button-primary ui-compact" disabled={pasted.trim() === ""} data-testid="trivia-import-paste" onclick={() => upload(pasted)}>
              {busy ? "Import…" : "Importer le texte collé"}
            </button>
            {#if options.imported !== null}
              <button type="button" class="button-quiet ui-compact" data-testid="trivia-import-clear" onclick={() => send({ type: "import_clear" })}>
                Retirer le quiz importé
              </button>
            {/if}
          </div>
          {#if outcome !== null}
            <p class={outcome.ok ? "ui-alert success" : "ui-alert danger"} role={outcome.ok ? "status" : "alert"} data-testid="trivia-import-result" data-ok={outcome.ok}>
              {outcome.text}
            </p>
          {/if}
        </fieldset>
      {/if}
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
  .choices,
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 6px;
  }
  .mono {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    resize: vertical;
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
