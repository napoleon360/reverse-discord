<script lang="ts">
  import { onMount, tick } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { applicationForm, sendApplication, withdrawApplication } from "../lib/admission";
  import type { ApplicationTarget } from "../lib/admission";
  import {
    PARAGRAPH_MAX,
    SHORT_MAX,
    STATUS_LABELS,
    givenAnswers,
    hasWritten,
    keptDrafts,
    mayApply,
    missingAnswer,
  } from "../lib/admissionModel";
  import type { AnswerDraft, ApplicationForm, ApplicationQuestion } from "../lib/admissionModel";
  import { formatDate } from "../lib/format";
  import { onDispatch } from "../lib/panels";
  import { app, selectGuild } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { target: ApplicationTarget; onclose: () => void };

  let { target, onclose }: Props = $props();

  let form = $state<ApplicationForm | null>(null);
  let drafts = $state<Record<string, AnswerDraft>>({});
  let failure = $state<string | null>(null);
  let broken = $state(false);
  let busy = $state(false);
  let sent = $state(false);
  let leaving = $state(false);
  let stay = $state<HTMLButtonElement | null>(null);

  const own = $derived(form?.own);
  const writable = $derived(form !== null && form.applications && mayApply(own, Date.now() / 1000));
  const missing = $derived(form === null ? null : missingAnswer(form.questions, drafts));
  const unsent = $derived(writable && hasWritten(drafts));
  const member = $derived(form !== null && $app.guilds.some((guild) => guild.id === form?.guild_id));
  const asking = $derived(leaving && unsent && !member);

  async function load(): Promise<void> {
    failure = null;
    broken = false;
    const loaded = await applicationForm(target);
    if (!loaded.ok) {
      broken = form === null;
      failure = loaded.error;
      return;
    }
    drafts = keptDrafts(loaded.value.questions, drafts);
    form = loaded.value;
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if (event === "MEMBER_APPLICATION_UPDATE" && payload.guild_id === form?.guild_id && !busy) {
        void load();
      }
    });
  });

  function choose(question: ApplicationQuestion, option: string): void {
    const draft = drafts[question.id];
    if (draft === undefined) {
      return;
    }
    if (question.multiple !== true) {
      draft.choices = [option];
    } else {
      draft.choices = draft.choices.includes(option)
        ? draft.choices.filter((entry) => entry !== option)
        : [...draft.choices, option];
    }
  }

  async function send(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || form === null || missing !== null) {
      return;
    }
    busy = true;
    const outcome = await sendApplication(target, givenAnswers(form.questions, drafts));
    busy = false;
    if (outcome.ok) {
      failure = null;
      sent = true;
      form = { ...form, own: outcome.value };
    } else {
      await load();
      failure = outcome.error;
    }
  }

  async function quit(): Promise<void> {
    if (asking) {
      return;
    }
    if (!unsent || member) {
      onclose();
      return;
    }
    leaving = true;
    await tick();
    stay?.focus();
  }

  async function withdraw(): Promise<void> {
    if (busy || own === undefined) {
      return;
    }
    busy = true;
    const outcome = await withdrawApplication(own.id);
    busy = false;
    sent = false;
    await load();
    if (!outcome.ok) {
      failure = outcome.error;
    }
  }

  async function enter(): Promise<void> {
    if (form !== null) {
      await selectGuild(form.guild_id);
    }
    onclose();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      if (asking) {
        leaving = false;
      } else {
        void quit();
      }
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Fermer la candidature" onclick={() => void quit()}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="application-title"
    data-testid="application-dialog"
    data-status={own?.status ?? "none"}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="user-plus" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="application-title">Postuler{form === null ? "" : ` pour ${form.guild_name}`}</h2>
        <p class="ui-dialog-subtitle">L'équipe du serveur lit chaque candidature avant de répondre</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={() => void quit()}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if form === null}
      <div class="ui-dialog-body">
        {#if broken}
          <p class="ui-alert danger" role="alert" data-testid="application-error">{failure}</p>
          <div class="ui-actions">
            <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
          </div>
        {:else}
          <p class="ui-hint" role="status">Chargement du formulaire…</p>
        {/if}
      </div>
    {:else if member}
      <div class="ui-dialog-body">
        <p class="ui-alert success" role="status" data-testid="application-member">Vous êtes membre de ce serveur.</p>
        <div class="ui-actions">
          <button type="button" class="button-primary" onclick={() => void enter()}>Ouvrir le serveur</button>
        </div>
      </div>
    {:else if own !== undefined && !writable}
      <div class="ui-dialog-body">
        <p
          class="ui-alert"
          class:success={own.status === "approved" || (sent && own.status === "pending")}
          class:warning={own.status !== "approved" && !(sent && own.status === "pending")}
          role="status"
          data-testid="application-status"
        >
          <strong>{sent && own.status === "pending" ? "Candidature envoyée" : `Candidature : ${STATUS_LABELS[own.status].toLowerCase()}`}</strong>
        </p>
        {#if own.status === "pending"}
          <p class="ui-hint">
            Envoyée le {formatDate(own.created_at)}. Sans réponse, elle expire le {formatDate(own.expires_at)}. Vous
            recevrez un message de rcord dès que l'équipe aura répondu. En attendant, vous ne voyez rien de ce serveur.
          </p>
        {:else if own.reapply_at !== undefined}
          <p class="ui-hint">Vous pourrez postuler de nouveau à partir du {formatDate(own.reapply_at)}.</p>
        {/if}
        {#if own.note}
          <p class="note" data-testid="application-note"><strong>Motif donné par l'équipe :</strong> {own.note}</p>
        {/if}
        {#if failure}
          <p class="ui-alert danger" role="alert">{failure}</p>
        {/if}
      </div>
      <footer class="ui-dialog-foot">
        {#if own.status === "pending"}
          <button type="button" class="button-quiet" disabled={busy} data-testid="application-withdraw" onclick={() => void withdraw()}>
            Retirer ma candidature
          </button>
        {/if}
        <button type="button" class="button-primary" onclick={onclose}>Fermer</button>
      </footer>
    {:else if !form.applications}
      <div class="ui-dialog-body">
        <p class="ui-hint" role="status">
          Ce serveur n'examine plus les candidatures : fermez cette fenêtre, puis rejoignez-le directement.
        </p>
      </div>
    {:else}
      <form class="body" onsubmit={(event) => void send(event)}>
        <div class="ui-dialog-body">
          {#if form.paused === true}
            <p class="ui-alert warning" role="status">
              Ce serveur a suspendu ses arrivées pour quelques minutes : vous pourrez envoyer votre candidature un peu plus tard.
            </p>
          {/if}
          {#if own?.status === "rejected" && own.note}
            <p class="note"><strong>Motif du dernier refus :</strong> {own.note}</p>
          {/if}
          {#each form.questions as question (question.id)}
            {@const draft = drafts[question.id]}
            {#if draft !== undefined && question.kind === "choice"}
              <fieldset class="question" data-testid="application-question">
                <legend>{question.title}{question.required === true ? " (obligatoire)" : ""}</legend>
                {#each question.options ?? [] as option (option)}
                  <label class="choice">
                    <input
                      type={question.multiple === true ? "checkbox" : "radio"}
                      name={`application-${question.id}`}
                      checked={draft.choices.includes(option)}
                      onchange={() => choose(question, option)}
                    />
                    <span>{option}</span>
                  </label>
                {/each}
              </fieldset>
            {:else if draft !== undefined}
              <label class="ui-form-label" data-testid="application-question">
                {question.title}{question.required === true ? " (obligatoire)" : ""}
                {#if question.kind === "paragraph"}
                  <textarea class="ui-field" rows="4" maxlength={PARAGRAPH_MAX} bind:value={draft.text}></textarea>
                {:else}
                  <input class="ui-field" type="text" maxlength={SHORT_MAX} autocomplete="off" bind:value={draft.text} />
                {/if}
              </label>
            {/if}
          {:else}
            <p class="ui-hint">Ce serveur ne pose pas de question : envoyez simplement votre candidature.</p>
          {/each}
          <p class="ui-hint privacy" data-testid="application-privacy">
            <Icon name="lock" size={14} />
            <span>
              Vos réponses sont lues seulement par l'équipe de ce serveur. Elles sont effacées {form.keep_days} jours après la
              réponse, aussitôt si vous retirez votre candidature, et au bout de {form.wait_days} jours sans réponse.
            </span>
          </p>
          {#if failure}
            <p class="ui-alert danger" role="alert" data-testid="application-error">{failure}</p>
          {/if}
        </div>
        {#if asking}
          <footer class="ui-dialog-foot" data-testid="application-leaving">
            <p class="ui-hint leaving" role="alert">Vos réponses ne sont pas envoyées : elles seront perdues.</p>
            <button type="button" class="button-quiet" data-testid="application-leave" onclick={onclose}>Fermer sans envoyer</button>
            <button type="button" class="button-primary" bind:this={stay} data-testid="application-stay" onclick={() => (leaving = false)}>
              Continuer
            </button>
          </footer>
        {:else}
          <footer class="ui-dialog-foot">
            <button type="button" class="button-quiet" onclick={() => void quit()}>Plus tard</button>
            <button
              type="submit"
              class="button-primary"
              disabled={busy || missing !== null || form.paused === true}
              title={missing ?? undefined}
              data-testid="application-send"
            >
              {busy ? "Envoi…" : "Envoyer ma candidature"}
            </button>
          </footer>
        {/if}
      </form>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .question {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .question legend {
    padding: 0 0 4px;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 2rem;
    color: var(--text-normal);
    cursor: pointer;
  }
  .choice span,
  .note {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .choice input {
    flex: none;
    accent-color: var(--accent);
  }
  .note {
    margin: 0;
    color: var(--text-normal);
    line-height: 1.5;
    white-space: pre-wrap;
  }
  .privacy {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  textarea {
    resize: vertical;
  }
  .leaving {
    flex: 1 1 12rem;
    margin: 0;
  }
  @media (max-width: 767px) {
    .choice {
      min-height: 44px;
    }
  }
</style>
