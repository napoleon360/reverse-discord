<script lang="ts">
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { aboutMinutes, pickOptions, playersBadge } from "../../lib/games/lobbyKit";
  import type { PresetSpec } from "../../lib/games/lobbyKit";
  import { rememberLast } from "../../lib/games/lobbyStore";
  import { QUIZ_TEMPLATE, TRIVIA_COUNTS, TRIVIA_TIMES, triviaOptionsPayload } from "../../lib/games/partyView";
  import { importQuiz } from "../../lib/games/quizImport";
  import type { TriviaBoard, TriviaOptions } from "../../lib/games/partyView";
  import Icon from "../Icon.svelte";
  import RcordCheckbox from "../RcordCheckbox.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ActivityLobbyShell from "./lobby/ActivityLobbyShell.svelte";
  import LobbyField from "./lobby/LobbyField.svelte";
  import LobbyPresets from "./lobby/LobbyPresets.svelte";
  import LobbyRoster from "./lobby/LobbyRoster.svelte";
  import LobbyStart from "./lobby/LobbyStart.svelte";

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

  const uid = $props.id();
  const editable = $derived(hosting && interactive);
  const players = $derived(session.participants.filter((entry) => entry.role === "player"));
  const connected = $derived(players.filter((entry) => entry.connected !== false));
  const hostPlays = $derived(connected.some((entry) => entry.user_id === session.host_id));
  const importing = $derived(options.source === "import");
  const startable = $derived(editable && hostPlays && (!importing || options.imported !== null));
  const pool = $derived(
    board.categories
      .filter((category) => options.categories.length === 0 || options.categories.includes(category.id))
      .reduce((total, category) => total + category.size, 0),
  );
  const chosen = $derived(options.categories.length === 0 ? board.categories.length : options.categories.length);
  const spec = $derived<PresetSpec>({
    count: { kind: "one", values: TRIVIA_COUNTS },
    answer_s: { kind: "one", values: TRIVIA_TIMES },
    categories: { kind: "many", values: board.categories.map((category) => category.id), max: board.categories.length },
    review: { kind: "flag" },
    announce: { kind: "flag" },
  });
  const current = $derived<Record<string, unknown>>({ ...triviaOptionsPayload(options), categories: [...options.categories] });
  const questions = $derived(importing ? (options.imported?.count ?? 0) : options.count);
  const blocker = $derived(
    !hostPlays
      ? "L'hôte doit être installé comme joueur pour lancer le quiz."
      : importing && options.imported === null
        ? "Importez d'abord votre quiz, ou revenez à la banque rcord."
        : null,
  );
  const recap = $derived(
    `${questions} question${questions > 1 ? "s" : ""} · ${options.answer_s} s pour répondre · ${
      importing ? (options.imported === null ? "quiz importé manquant" : `quiz « ${options.imported.title} »`) : `${chosen} catégorie${chosen > 1 ? "s" : ""}`
    } · ${aboutMinutes(questions * (options.answer_s + 6))}`,
  );
  const badges = $derived([
    { icon: "users" as const, text: playersBadge(1, session.max_players) },
    { icon: "clock" as const, text: aboutMinutes(questions * (options.answer_s + 6)) },
    { icon: "help" as const, text: "Quatre choix par question" },
  ]);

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
    const selection = options.categories.length === 0 ? board.categories.map((category) => category.id) : options.categories;
    const next = on ? [...new Set([...selection, id])] : selection.filter((entry) => entry !== id);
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

  function start(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, "trivia", pickOptions(current, spec));
    }
  }
</script>

<ActivityLobbyShell
  game="trivia"
  title="Quiz rcord"
  subtitle={connected.length <= 1
    ? "Vous jouez seul : chaque réponse est révélée aussitôt, à votre rythme."
    : `${connected.length} joueurs répondent en même temps : la vitesse et les séries rapportent des points.`}
  {badges}
  testid="trivia-lobby"
  {compact}
  {startable}
  {recap}
>
  {#snippet presets()}
    <LobbyPresets game="trivia" {current} {spec} {editable} {selfId} apply={(patch) => configure(patch as Partial<TriviaOptions>)} />
  {/snippet}

  {#snippet settings()}
    <div class="options" data-testid="trivia-options">
      <LobbyField label="Questions">
        {#snippet children(labelId)}
          <RcordSegmented
            value={options.source}
            options={[
              { value: "bank" as const, label: "Banque rcord", testid: "trivia-source-bank" },
              {
                value: "import" as const,
                label: options.imported === null ? "Quiz importé (aucun)" : `${options.imported.title} (${options.imported.count})`,
                disabled: options.imported === null,
                testid: "trivia-source-import",
              },
            ]}
            labelledby={labelId}
            disabled={!editable}
            onchange={(source: "bank" | "import") => configure({ source })}
          />
        {/snippet}
      </LobbyField>

      {#if !importing}
        <LobbyField label="Catégories" hint={`${chosen} sur ${board.categories.length} · ${pool} questions disponibles avec cette sélection.`} testid="trivia-categories">
          {#snippet children(labelId)}
            <div class="chips" role="group" aria-labelledby={labelId}>
              {#each board.categories as category (category.id)}
                {@const on = options.categories.length === 0 || options.categories.includes(category.id)}
                <RcordCheckbox
                  checked={on}
                  label={category.name}
                  hint={`${category.size} questions`}
                  chip
                  disabled={!editable || (on && chosen === 1)}
                  testid={`trivia-category-${category.id}`}
                  onchange={(value) => toggleCategory(category.id, value)}
                />
              {/each}
            </div>
          {/snippet}
        </LobbyField>

        <LobbyField label="Nombre de questions">
          {#snippet children(labelId)}
            <RcordSegmented
              value={options.count}
              options={TRIVIA_COUNTS.map((count) => ({ value: count, label: String(count), testid: `trivia-count-${count}` }))}
              labelledby={labelId}
              disabled={!editable}
              onchange={(count: number) => configure({ count })}
            />
          {/snippet}
        </LobbyField>
      {/if}

      <LobbyField label="Temps par question">
        {#snippet children(labelId)}
          <RcordSegmented
            value={options.answer_s}
            options={TRIVIA_TIMES.map((seconds) => ({ value: seconds, label: `${seconds} s`, testid: `trivia-time-${seconds}` }))}
            labelledby={labelId}
            disabled={!editable}
            onchange={(seconds: number) => configure({ answer_s: seconds })}
          />
        {/snippet}
      </LobbyField>

      <div class="switches">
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
      </div>

      {#if hosting}
        <fieldset class="import" disabled={!editable || busy} data-testid="trivia-import">
          <legend>Importer votre quiz</legend>
          <p class="hint">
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
          <label class="ui-form-label" for={`${uid}-paste`}>Ou collez le JSON ici</label>
          <textarea id={`${uid}-paste`} class="ui-field mono" rows="5" spellcheck="false" placeholder={QUIZ_TEMPLATE} bind:value={pasted} data-testid="trivia-paste"></textarea>
          <div class="row">
            <button type="button" class="button-secondary ui-compact" disabled={pasted.trim() === ""} data-testid="trivia-import-paste" onclick={() => upload(pasted)}>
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
  {/snippet}

  {#snippet salon()}
    <LobbyRoster {session} {selfId} {nameOf} testid="trivia-lobby-players" />
  {/snippet}

  {#snippet actions()}
    {#if hosting}
      {#if blocker !== null}
        <p class="blocker" id={`${uid}-blocker`} data-testid="trivia-start-blocker">{blocker}</p>
      {/if}
      <LobbyStart
        label="Lancer le quiz"
        disabled={!startable}
        describedby={blocker === null ? undefined : `${uid}-blocker`}
        testid="trivia-start"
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
  .switches {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .import {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 12px;
    border: 1px dashed var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
  }
  legend {
    padding: 0 4px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .mono {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
  .import .ui-form-label {
    margin: 0;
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
