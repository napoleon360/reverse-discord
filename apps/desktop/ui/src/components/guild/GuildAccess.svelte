<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { cutVanity, guildAdmission, guildVanity, saveAdmission, saveVanity } from "../../lib/admission";
  import type { GuildVanity } from "../../lib/admission";
  import {
    OPTIONS_MAX,
    OPTIONS_MIN,
    OPTION_MAX,
    QUESTIONS_MAX,
    QUESTION_TITLE_MAX,
    cleanedQuestions,
    freshQuestionId,
    moved,
    questionsIssue,
    sampleQuestions,
  } from "../../lib/admissionModel";
  import type { ApplicationQuestion, GuildAdmission, QuestionKind } from "../../lib/admissionModel";
  import { getBaseUrl } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { formatDate } from "../../lib/format";
  import { inviteLink } from "../../lib/invites";
  import { keepSettingsDraft, takeSettingsDraft } from "../../lib/settingsDrafts";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id; onsection: (section: "rules" | "applications") => void };

  let { guildId, onsection }: Props = $props();

  const KINDS: readonly { value: QuestionKind; label: string }[] = [
    { value: "short", label: "Texte court" },
    { value: "paragraph", label: "Paragraphe" },
    { value: "choice", label: "Choix proposés" },
  ];

  let settings = $state<GuildAdmission | null>(null);
  let applications = $state(false);
  let questions = $state<ApplicationQuestion[]>([]);
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const HELD_MAX = 5;

  let vanity = $state<GuildVanity | null>(null);
  let slug = $state("");
  let vanityBusy = $state(false);
  let vanityFailure = $state<string | null>(null);
  let vanityNotice = $state<string | null>(null);
  let cutting = $state(false);

  const issue = $derived(applications ? questionsIssue(questions) : null);
  const crowdedUntil = $derived(vanity?.held[HELD_MAX - 1]?.until ?? null);
  const link = $derived(vanity?.slug == null ? null : inviteLink(getBaseUrl(), vanity.slug));

  type Draft = { applications: boolean; questions: ApplicationQuestion[] };

  function draftOf(source: Draft): Draft {
    return {
      applications: source.applications,
      questions: source.questions.map((question) => ({ ...question, options: [...(question.options ?? [])] })),
    };
  }

  onDestroy(() => {
    if (settings !== null) {
      keepSettingsDraft(`access:${guildId}`, draftOf(settings), draftOf($state.snapshot({ applications, questions }) as Draft));
    }
    if (vanity !== null) {
      keepSettingsDraft(`vanity:${guildId}`, vanity.slug ?? "", slug);
    }
  });

  function adopt(loaded: GuildAdmission): void {
    settings = loaded;
    applications = loaded.applications;
    questions = loaded.questions.map((question) => ({ ...question, options: [...(question.options ?? [])] }));
  }

  async function load(): Promise<void> {
    failure = null;
    const loaded = await guildAdmission(guildId);
    if (loaded.ok) {
      adopt(loaded.value);
      const back = takeSettingsDraft(`access:${guildId}`, draftOf(loaded.value));
      if (back.draft !== null) {
        ({ applications, questions } = back.draft);
      }
      notice = back.notice;
    } else {
      failure = loaded.error;
    }
  }

  async function loadVanity(): Promise<void> {
    vanityFailure = null;
    const loaded = await guildVanity(guildId);
    if (loaded.ok) {
      vanity = loaded.value;
      const back = takeSettingsDraft(`vanity:${guildId}`, loaded.value.slug ?? "");
      slug = back.draft ?? loaded.value.slug ?? "";
      vanityNotice = back.notice;
    } else {
      vanityFailure = loaded.error;
    }
  }

  onMount(() => {
    void load();
    void loadVanity();
  });

  function addQuestion(): void {
    if (questions.length < QUESTIONS_MAX) {
      questions = [
        ...questions,
        { id: freshQuestionId(questions), title: "", kind: "short", required: true, multiple: false, options: [] },
      ];
    }
  }

  function chooseKind(question: ApplicationQuestion, kind: QuestionKind): void {
    question.kind = kind;
    if (kind === "choice" && (question.options ?? []).length < OPTIONS_MIN) {
      question.options = [...(question.options ?? []), "", ""].slice(0, OPTIONS_MIN);
    }
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || issue !== null) {
      return;
    }
    busy = true;
    notice = null;
    const saved = await saveAdmission(guildId, applications, cleanedQuestions(questions));
    busy = false;
    if (!saved.ok) {
      failure = saved.error;
      return;
    }
    failure = null;
    adopt(saved.value);
    notice = saved.value.applications
      ? "Enregistré : une invitation ouvre maintenant votre formulaire de candidature."
      : saved.value.pending > 0
        ? "Enregistré : une invitation suffit de nouveau. Les candidatures en attente restent à traiter."
        : "Enregistré : une invitation suffit pour entrer.";
  }

  async function claim(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const wanted = slug.trim().toLowerCase();
    if (vanityBusy || wanted === "") {
      return;
    }
    vanityBusy = true;
    vanityNotice = null;
    cutting = false;
    const saved = await saveVanity(guildId, wanted);
    vanityBusy = false;
    if (saved.ok) {
      vanity = saved.value;
      slug = saved.value.slug ?? "";
      vanityFailure = null;
      vanityNotice = "Adresse enregistrée : elle fonctionne dès maintenant.";
    } else {
      vanityFailure = saved.error;
    }
  }

  async function cut(): Promise<void> {
    if (!cutting) {
      cutting = true;
      return;
    }
    vanityBusy = true;
    vanityNotice = null;
    const saved = await cutVanity(guildId);
    vanityBusy = false;
    cutting = false;
    if (saved.ok) {
      vanity = saved.value;
      slug = "";
      vanityFailure = null;
      vanityNotice = "Adresse coupée : elle ne mène plus nulle part. Votre serveur peut la reprendre pendant 30 jours.";
    } else {
      vanityFailure = saved.error;
    }
  }

  async function copy(): Promise<void> {
    if (link === null) {
      return;
    }
    try {
      await navigator.clipboard.writeText(link);
      vanityNotice = "Lien copié.";
    } catch {
      vanityFailure = "La copie a échoué : sélectionnez le lien pour le copier vous-même.";
    }
  }
</script>

<div class="pane" data-testid="guild-access">
  {#if settings === null}
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
      <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button></div>
    {:else}
      <p class="ui-hint" role="status">Chargement…</p>
    {/if}
  {:else}
    <form onsubmit={(event) => void save(event)}>
      <fieldset class="ui-section first">
        <legend>Comment rejoindre le serveur</legend>
        <RcordSegmented
          value={applications}
          options={[
            { value: false, label: "Sur invitation" },
            { value: true, label: "Sur candidature" },
          ]}
          label="Comment rejoindre le serveur"
          testid="access-mode"
          stretch
          onchange={(next) => {
            applications = next;
            notice = null;
          }}
        />
        <p class="ui-hint">
          {applications
            ? "Une invitation ou la page Découvrir ouvre un formulaire. La personne n'entre qu'une fois sa candidature approuvée, et ne voit rien du serveur avant."
            : "Toute personne qui a une invitation valable entre directement."}
        </p>
        <div class="rules">
          <Icon name="shield-check" size={18} />
          <span>
            {settings.rules
              ? "Règlement à accepter : activé. Il s'affiche à l'arrivée, avant de pouvoir écrire."
              : "Règlement à accepter : désactivé."}
          </span>
          <button type="button" class="button-quiet ui-compact" data-testid="access-rules" onclick={() => onsection("rules")}>
            {settings.rules ? "Modifier le règlement" : "Régler le règlement"}
          </button>
        </div>
        {#if settings.pending > 0}
          <div class="rules">
            <Icon name="user-plus" size={18} />
            <span>{settings.pending} candidature{settings.pending > 1 ? "s" : ""} en attente.</span>
            <button type="button" class="button-quiet ui-compact" onclick={() => onsection("applications")}>Les examiner</button>
          </div>
        {/if}
      </fieldset>

      {#if applications}
        <fieldset class="ui-section">
          <legend>Questions du formulaire ({questions.length}/{QUESTIONS_MAX})</legend>
          <p class="ui-hint">
            Les réponses sont lues seulement par les membres qui peuvent gérer le serveur ou expulser des membres. Ne demandez
            jamais de mot de passe ni d'information que vous ne voudriez pas garder.
          </p>
          {#each questions as question, index (question.id)}
            <div class="question" data-testid="access-question">
              <div class="line">
                <label class="ui-form-label grow">
                  Question {index + 1}
                  <input class="ui-field" type="text" maxlength={QUESTION_TITLE_MAX} bind:value={question.title} placeholder="Comment avez-vous connu ce serveur ?" />
                </label>
                <button type="button" class="icon-button" title="Monter" aria-label={`Monter la question ${index + 1}`} disabled={index === 0} onclick={() => (questions = moved(questions, index, -1))}>
                  <Icon name="arrow-up" size={16} />
                </button>
                <button type="button" class="icon-button" title="Retirer" aria-label={`Retirer la question ${index + 1}`} onclick={() => (questions = questions.filter((entry) => entry.id !== question.id))}>
                  <Icon name="trash" size={16} />
                </button>
              </div>
              <RcordSelect
                value={question.kind}
                options={KINDS}
                label={`Type de réponse de la question ${index + 1}`}
                testid="access-question-kind"
                onchange={(kind) => chooseKind(question, kind)}
              />
              {#if question.kind === "choice"}
                {#each question.options ?? [] as _, position (position)}
                  <div class="line">
                    <input
                      class="ui-field grow"
                      type="text"
                      maxlength={OPTION_MAX}
                      aria-label={`Choix ${position + 1} de la question ${index + 1}`}
                      placeholder={`Choix ${position + 1}`}
                      value={question.options?.[position] ?? ""}
                      oninput={(event) => {
                        question.options = (question.options ?? []).map((entry, at) => (at === position ? event.currentTarget.value : entry));
                      }}
                    />
                    <button
                      type="button"
                      class="icon-button"
                      title="Retirer"
                      aria-label={`Retirer le choix ${position + 1} de la question ${index + 1}`}
                      disabled={(question.options ?? []).length <= OPTIONS_MIN}
                      onclick={() => (question.options = (question.options ?? []).filter((_entry, at) => at !== position))}
                    >
                      <Icon name="close" size={16} />
                    </button>
                  </div>
                {/each}
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  disabled={(question.options ?? []).length >= OPTIONS_MAX}
                  onclick={() => (question.options = [...(question.options ?? []), ""])}
                >
                  Ajouter un choix
                </button>
                <RcordSwitch checked={question.multiple === true} label="Plusieurs choix possibles" onchange={(next) => (question.multiple = next)} />
              {/if}
              <RcordSwitch checked={question.required === true} label="Réponse obligatoire" onchange={(next) => (question.required = next)} />
            </div>
          {:else}
            <p class="ui-empty">Aucune question : la candidature s'envoie en un clic.</p>
            <button type="button" class="button-quiet add" data-testid="access-question-sample" onclick={() => (questions = sampleQuestions())}>
              Partir d'un exemple
            </button>
          {/each}
          <button type="button" class="button-secondary add" disabled={questions.length >= QUESTIONS_MAX} data-testid="access-question-add" onclick={addQuestion}>
            Ajouter une question
          </button>
        </fieldset>
      {/if}

      {#if issue}
        <p class="ui-hint" role="status">{issue}</p>
      {/if}
      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {:else if notice}
        <p class="ui-alert success" role="status" data-testid="access-saved">{notice}</p>
      {/if}
      <div class="ui-actions">
        <button type="submit" class="button-primary" disabled={busy || issue !== null} data-testid="access-save">
          {busy ? "Enregistrement…" : "Enregistrer l'accès"}
        </button>
      </div>
    </form>
  {/if}

  <form onsubmit={(event) => void claim(event)}>
    <fieldset class="ui-section">
      <legend>Adresse personnalisée</legend>
      <p class="ui-hint">
        Une adresse facile à retenir, qui mène à votre serveur comme une invitation sans limite. 3 à 32 lettres sans accent,
        chiffres ou tirets. Les bannissements, la protection anti-raid et les candidatures s'y appliquent aussi.
      </p>
      {#if vanity === null && vanityFailure === null}
        <p class="ui-hint" role="status">Chargement…</p>
      {:else if vanity === null}
        <p class="ui-alert danger" role="alert">{vanityFailure}</p>
        <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void loadVanity()}>Réessayer</button></div>
      {:else}
        <label class="ui-form-label">
          Fin de l'adresse, après « /invite/ »
          <input
            class="ui-field"
            type="text"
            maxlength={32}
            autocomplete="off"
            autocapitalize="none"
            spellcheck="false"
            placeholder="mon-serveur"
            data-rcord-sensitive="invite"
            data-testid="vanity-slug"
            bind:value={slug}
          />
        </label>
        {#if link !== null}
          <p class="ui-hint link" data-testid="vanity-link">
            <span data-rcord-sensitive="invite">{link}</span>
            · {vanity.uses} arrivée{vanity.uses > 1 ? "s" : ""}
          </p>
        {/if}
        {#each vanity.held as old (old.slug)}
          <p class="ui-hint">L'ancienne adresse « <span data-rcord-sensitive="invite">{old.slug}</span> » vous reste réservée jusqu'au {formatDate(old.until)}.</p>
        {/each}
        {#if crowdedUntil !== null}
          <p class="ui-hint" data-testid="vanity-crowded">
            Votre serveur garde déjà {HELD_MAX} anciennes adresses. Reprenez-en une, ou attendez le {formatDate(crowdedUntil)} pour en choisir une nouvelle.
          </p>
        {/if}
        {#if vanityFailure}
          <p class="ui-alert danger" role="alert" data-testid="vanity-error">{vanityFailure}</p>
        {:else if vanityNotice}
          <p class="ui-alert success" role="status" data-testid="vanity-notice">{vanityNotice}</p>
        {/if}
        <div class="ui-actions">
          {#if link !== null}
            <button type="button" class="button-danger" disabled={vanityBusy} data-testid="vanity-cut" onclick={() => void cut()}>
              {cutting ? "Confirmer : couper l'adresse" : "Couper l'adresse"}
            </button>
            <button type="button" class="button-quiet" onclick={() => void copy()}>Copier le lien</button>
          {/if}
          <button
            type="submit"
            class="button-primary"
            disabled={vanityBusy || slug.trim() === "" || slug.trim().toLowerCase() === vanity.slug}
            data-testid="vanity-save"
          >
            Enregistrer l'adresse
          </button>
        </div>
      {/if}
    </fieldset>
  </form>
</div>

<style>
  .pane,
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .rules,
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .rules {
    flex-wrap: wrap;
    padding: 8px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    color: var(--text-normal);
  }
  .rules span {
    flex: 1 1 12rem;
    min-width: 0;
  }
  .question {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .question > .line:first-child {
    align-items: flex-end;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .add {
    align-self: flex-start;
  }
  .link {
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
  }
  .link span {
    color: var(--text-strong);
    user-select: all;
  }
  @media (max-width: 767px) {
    .rules button,
    .add {
      min-height: 44px;
    }
  }
</style>
