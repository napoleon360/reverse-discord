<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { ModalCreate, ModalValue, TextInput } from "../lib/appTypes";
  import { modalPayload, modalProblems } from "../lib/botKit";

  type Props = {
    modal: ModalCreate;
    submit: (values: ModalValue[]) => Promise<string | null>;
    settle: () => void;
  };

  let { modal, submit, settle }: Props = $props();

  const shown = untrack(() => modal);
  const titleId = `bot-modal-title-${shown.id}`;
  const initial: Record<string, string> = Object.fromEntries(
    shown.components.map((input) => [input.custom_id, input.value ?? ""]),
  );

  let values = $state<Record<string, string>>(initial);
  let touched = $state<Record<string, boolean>>({});
  let attempted = $state(false);
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let now = $state(Date.now());
  let dialog = $state<HTMLDivElement | null>(null);
  let clock: ReturnType<typeof setInterval> | null = null;

  const problems = $derived(modalProblems(shown.components, values));
  const expired = $derived(now >= shown.expires_at_ms);
  const minutes = $derived(Math.max(0, Math.ceil((shown.expires_at_ms - now) / 60_000)));
  const invalid = $derived(Object.keys(problems).length > 0);

  onMount(() => {
    clock = setInterval(() => {
      now = Date.now();
    }, 15_000);
    void tick().then(() => dialog?.querySelector<HTMLElement>("[data-modal-field]")?.focus());
  });

  onDestroy(() => {
    if (clock !== null) {
      clearInterval(clock);
    }
  });

  function shownProblem(input: TextInput): string | null {
    if (!attempted && touched[input.custom_id] !== true) {
      return null;
    }
    return problems[input.custom_id] ?? null;
  }

  function limit(input: TextInput): number {
    return Math.min(4000, input.max_length ?? 4000);
  }

  function length(input: TextInput): number {
    return [...(values[input.custom_id] ?? "")].length;
  }

  function edit(input: TextInput, value: string): void {
    values = { ...values, [input.custom_id]: value };
  }

  function leave(input: TextInput): void {
    touched = { ...touched, [input.custom_id]: true };
  }

  function close(): void {
    settle();
  }

  async function send(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    attempted = true;
    if (busy || invalid || expired) {
      return;
    }
    busy = true;
    failure = null;
    const refused = await submit(modalPayload(shown.components, values));
    busy = false;
    if (refused === null) {
      settle();
      return;
    }
    failure = refused;
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="ui-overlay bot-modal-layer">
  <button type="button" class="ui-backdrop" aria-label="Fermer le formulaire" tabindex="-1" onclick={close}></button>
  <div
    class="ui-dialog bot-modal"
    data-rcord-protected="compose"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    aria-describedby={`${titleId}-notice`}
    data-testid="bot-modal"
    bind:this={dialog}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="app-mark" aria-hidden="true">
        {#if shown.application_icon_url}
          <img src={shown.application_icon_url} alt="" loading="lazy" />
        {:else}
          {shown.application_name.slice(0, 1).toUpperCase()}
        {/if}
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id={titleId} data-testid="bot-modal-title">{shown.title}</h2>
        <p class="ui-dialog-subtitle">
          <span class="app-name">{shown.application_name}</span>
          <span class="bot-badge">APP</span>
        </p>
      </div>
    </header>
    <form class="ui-dialog-body" novalidate onsubmit={send}>
      <p class="notice" id={`${titleId}-notice`}>
        Formulaire envoyé à l'application. Ne saisissez jamais de mot de passe ni de code de connexion.
      </p>
      {#each shown.components as input, index (input.custom_id)}
        {@const problem = shownProblem(input)}
        {@const fieldId = `${titleId}-${index}`}
        <div class="field">
          <label class="ui-form-label" for={fieldId}>
            {input.label}
            {#if input.required !== false}<span class="required" aria-hidden="true">*</span>{/if}
          </label>
          {#if input.style === "paragraph"}
            <textarea
              id={fieldId}
              class="ui-field paragraph"
              rows="4"
              placeholder={input.placeholder ?? ""}
              maxlength={limit(input)}
              required={input.required !== false}
              aria-required={input.required !== false}
              aria-invalid={problem !== null}
              aria-describedby={`${fieldId}-count${problem === null ? "" : ` ${fieldId}-problem`}`}
              autocomplete="off"
              spellcheck="true"
              data-modal-field
              data-testid={`bot-modal-field-${input.custom_id}`}
              value={values[input.custom_id] ?? ""}
              oninput={(event) => edit(input, event.currentTarget.value)}
              onblur={() => leave(input)}
            ></textarea>
          {:else}
            <input
              id={fieldId}
              class="ui-field"
              type="text"
              placeholder={input.placeholder ?? ""}
              maxlength={limit(input)}
              required={input.required !== false}
              aria-required={input.required !== false}
              aria-invalid={problem !== null}
              aria-describedby={`${fieldId}-count${problem === null ? "" : ` ${fieldId}-problem`}`}
              autocomplete="off"
              data-modal-field
              data-testid={`bot-modal-field-${input.custom_id}`}
              value={values[input.custom_id] ?? ""}
              oninput={(event) => edit(input, event.currentTarget.value)}
              onblur={() => leave(input)}
            />
          {/if}
          <div class="meta">
            {#if problem !== null}
              <p class="problem" id={`${fieldId}-problem`} data-testid={`bot-modal-problem-${input.custom_id}`}>{problem}</p>
            {/if}
            <span class="count" id={`${fieldId}-count`}>{length(input)} / {limit(input)}</span>
          </div>
        </div>
      {/each}
      {#if expired}
        <p class="ui-alert danger" role="alert" data-testid="bot-modal-expired">Ce formulaire a expiré. Relancez la commande.</p>
      {:else}
        <p class="expiry">Expire dans {minutes} min</p>
      {/if}
      {#if failure !== null}
        <p class="ui-alert danger" role="alert" data-testid="bot-modal-error">{failure}</p>
      {/if}
      <div class="ui-actions">
        <button type="button" class="button-quiet" onclick={close}>Annuler</button>
        <button
          type="submit"
          class="button-primary"
          disabled={busy || expired || (attempted && invalid)}
          aria-busy={busy}
          data-testid="bot-modal-submit"
        >
          {busy ? "Envoi…" : "Envoyer"}
        </button>
      </div>
    </form>
  </div>
</div>

<style>
  .bot-modal-layer {
    z-index: calc(var(--z-modal) + 70);
  }
  .bot-modal {
    width: min(460px, 100%);
    max-height: min(90vh, 760px);
    overflow-y: auto;
  }
  .app-mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-weight: 700;
  }
  .app-mark img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .app-name {
    color: var(--text-normal);
  }
  .bot-badge {
    margin-left: 6px;
    padding: 1px 5px;
    border-radius: 4px;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .notice {
    margin: 0 0 4px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .field > label {
    display: block;
  }
  .required {
    margin-left: 2px;
    color: var(--rcord-danger, #da373c);
  }
  .paragraph {
    min-height: 96px;
    resize: vertical;
  }
  .meta {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    min-height: 1rem;
  }
  .problem {
    margin: 0;
    color: var(--rcord-danger, #da373c);
    font-size: 0.8125rem;
  }
  .count {
    margin-left: auto;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .expiry {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  [aria-invalid="true"] {
    border-color: var(--rcord-danger, #da373c);
  }
  @media (max-width: 767px) {
    .bot-modal {
      max-height: 100vh;
    }
  }
</style>
