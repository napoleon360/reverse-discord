<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { channelsOf, toggleAnswer, unanswered } from "../lib/onboarding";
  import type { MemberOnboarding } from "../lib/onboarding";
  import { answerOnboarding, memberOnboarding, screeningPending } from "../lib/onboardingApi";
  import { onDispatch } from "../lib/panels";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { guildId: Id; mode: "welcome" | "browse"; onclose: () => void };

  let { guildId, mode, onclose }: Props = $props();

  let member = $state<MemberOnboarding | null>(null);
  let chosen = $state<string[]>([]);
  let failure = $state<string | null>(null);
  let saving = $state(false);
  let saved = $state(false);
  let visible = $state(untrack(() => mode === "browse"));

  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);
  const onboarding = $derived(member?.onboarding ?? null);
  const missing = $derived(onboarding === null ? null : unanswered(onboarding.prompts, chosen));
  const channels = $derived(onboarding === null ? [] : channelsOf(onboarding, chosen));
  const welcome = $derived(mode === "welcome");

  function roleName(id: Id): string {
    return $app.roles.find((role) => role.id === id)?.name ?? "rôle";
  }

  function channelName(id: Id): string | null {
    return $app.channels.find((channel) => channel.id === id)?.name ?? null;
  }

  async function load(): Promise<void> {
    if (welcome && (await screeningPending(guildId))) {
      onclose();
      return;
    }
    const loaded = await memberOnboarding(guildId);
    if (!loaded.ok) {
      if (welcome) {
        onclose();
        return;
      }
      failure = loaded.error;
      return;
    }
    if (welcome && (!loaded.value.onboarding.enabled || !loaded.value.pending)) {
      onclose();
      return;
    }
    member = loaded.value;
    chosen = [...loaded.value.option_ids];
    visible = true;
  }

  async function submit(): Promise<void> {
    if (onboarding === null || saving || missing !== null) {
      return;
    }
    saving = true;
    failure = null;
    const answered = await answerOnboarding(guildId, chosen);
    saving = false;
    if (!answered.ok) {
      failure = answered.error;
      return;
    }
    member = answered.value;
    chosen = [...answered.value.option_ids];
    saved = true;
    if (welcome) {
      onclose();
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && visible) {
      onclose();
    }
  }

  let stop: (() => void) | null = null;

  onMount(() => {
    void load();
    stop = onDispatch((event, payload) => {
      if (event === "GUILD_ONBOARDING_UPDATE" && payload.guild_id === guildId && !welcome) {
        void load();
      }
    });
  });

  onDestroy(() => stop?.());
</script>

<svelte:window onkeydown={onKey} />

{#if visible}
  <div class="ui-overlay">
    <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={onclose}></button>
    <div
      class="ui-dialog panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="onboarding-title"
      data-testid="welcome-dialog"
      data-mode={mode}
      use:focusTrap
    >
      <header class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name={welcome ? "sparkle" : "users"} size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id="onboarding-title">
            {welcome ? `Bienvenue sur ${guild?.name ?? "ce serveur"}` : "Salons et rôles"}
          </h2>
          <p class="ui-dialog-subtitle">
            {welcome
              ? "Quelques choix pour ouvrir les salons et rôles qui vous intéressent."
              : "Modifiez vos choix d'accueil à tout moment."}
          </p>
        </div>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <div class="ui-dialog-body">
        {#if member === null && failure === null}
          <p class="ui-hint">Chargement…</p>
        {:else if onboarding !== null && !onboarding.enabled}
          <p class="ui-hint" data-testid="welcome-disabled">
            Les administrateurs n'ont pas encore configuré l'accueil de ce serveur.
          </p>
        {:else if onboarding !== null}
          {#each onboarding.prompts as prompt (prompt.id)}
            <fieldset class="prompt" data-testid="welcome-prompt">
              <legend>
                {prompt.title}
                {#if prompt.required}<span class="tag">Obligatoire</span>{/if}
                {#if prompt.single_select}<span class="tag">Un seul choix</span>{/if}
              </legend>
              <ul class="options">
                {#each prompt.options as option (option.id)}
                  <li>
                    <button
                      type="button"
                      class="option"
                      class:on={chosen.includes(option.id)}
                      aria-pressed={chosen.includes(option.id)}
                      data-testid="welcome-option"
                      data-option={option.id}
                      onclick={() => (chosen = toggleAnswer(onboarding.prompts, chosen, option.id))}
                    >
                      <span class="option-label">{option.label}</span>
                      {#if option.description}
                        <span class="option-hint">{option.description}</span>
                      {/if}
                      <span class="option-gives">
                        {#each option.role_ids as roleId (roleId)}
                          <span class="give"><Icon name="shield" size={11} />{roleName(roleId)}</span>
                        {/each}
                        {#each option.channel_ids as channelId (channelId)}
                          {#if channelName(channelId) !== null}
                            <span class="give"><Icon name="hash" size={11} />{channelName(channelId)}</span>
                          {/if}
                        {/each}
                      </span>
                    </button>
                  </li>
                {/each}
              </ul>
            </fieldset>
          {/each}
          {#if channels.length > 0}
            <section class="recommended" aria-label="Salons recommandés">
              <h3>Salons recommandés</h3>
              <ul>
                {#each channels as channelId (channelId)}
                  {#if channelName(channelId) !== null}
                    <li data-testid="welcome-channel"><Icon name="hash" size={12} />{channelName(channelId)}</li>
                  {/if}
                {/each}
              </ul>
            </section>
          {/if}
        {/if}
        {#if failure !== null}
          <p class="ui-alert danger" role="alert" data-testid="welcome-error">{failure}</p>
        {:else if missing !== null && onboarding?.enabled}
          <p class="ui-hint" role="status">Répondez à « {missing.title} » pour continuer.</p>
        {:else if saved && !welcome}
          <p class="ui-hint" role="status" data-testid="welcome-saved">Vos choix sont enregistrés.</p>
        {/if}
      </div>
      <footer class="ui-dialog-foot">
        <button type="button" class="button-quiet" data-testid="welcome-skip" onclick={onclose}>
          {welcome ? "Plus tard" : "Fermer"}
        </button>
        {#if onboarding?.enabled}
          <button
            type="button"
            class="button-primary"
            disabled={saving || missing !== null}
            data-testid="welcome-submit"
            onclick={() => void submit()}
          >
            {saving ? "Enregistrement…" : welcome ? "Terminer" : "Enregistrer"}
          </button>
        {/if}
      </footer>
    </div>
  </div>
{/if}

<style>
  .panel {
    width: min(560px, 100%);
  }
  .prompt {
    margin: 0 0 14px;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
    padding: 0;
    color: var(--text-strong);
    font-weight: 700;
  }
  .tag {
    padding: 1px 6px;
    border-radius: var(--radius-pill, 999px);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-weight: 600;
  }
  .options {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(220px, 100%), 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .option {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    box-sizing: border-box;
    width: 100%;
    min-height: 44px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      border-color 120ms cubic-bezier(0.2, 0, 0, 1),
      background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  .option:hover {
    border-color: var(--border-strong);
  }
  .option.on {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .option:focus-visible {
    outline: 2px solid var(--focus-ring, var(--brand));
    outline-offset: 2px;
  }
  .option-label {
    color: var(--text-strong);
    font-weight: 600;
  }
  .option-hint {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .option-gives {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .give {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .recommended h3 {
    margin: 4px 0 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .recommended ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .recommended li {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  @media (prefers-reduced-motion: reduce) {
    .option {
      transition: none;
    }
  }
</style>
