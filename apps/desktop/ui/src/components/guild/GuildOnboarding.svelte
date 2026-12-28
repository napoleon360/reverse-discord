<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import {
    DEFAULT_CHANNELS_MAX,
    DESCRIPTION_MAX_CHARS,
    LABEL_MAX_CHARS,
    OPTIONS_MAX,
    OPTION_CHANNELS_MAX,
    OPTION_ROLES_MAX,
    PROMPTS_MAX,
    TITLE_MAX_CHARS,
    draftIssue,
    freshId,
    selfAssignable,
    usedIds,
    veiledOption,
  } from "../../lib/onboarding";
  import type { GuildOnboarding, OnboardingPrompt } from "../../lib/onboarding";
  import { ONBOARDING_CHANGED, onboardingConfig, saveOnboarding } from "../../lib/onboardingApi";
  import { app } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let enabled = $state(false);
  let prompts = $state<OnboardingPrompt[]>([]);
  let defaults = $state<Id[]>([]);
  let hiddenDefaults = $state(0);
  let updatedAt = $state(0);
  let loaded = $state(false);
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const issue = $derived(draftIssue(enabled, prompts, defaults, hiddenDefaults));
  const roles = $derived(
    $app.roles
      .filter((role) => role.guild_id === guildId && role.id !== guildId && selfAssignable(role.permissions))
      .sort((left, right) => right.position - left.position),
  );
  const channels = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind !== "category"),
  );

  function adopt(config: GuildOnboarding): void {
    updatedAt = config.updated_at ?? 0;
    enabled = config.enabled;
    prompts = config.prompts.map((prompt) => ({
      ...prompt,
      options: prompt.options.map((option) => ({ ...option, description: option.description ?? "" })),
    }));
    defaults = [...config.default_channel_ids];
    hiddenDefaults = config.hidden_default_channels ?? 0;
  }

  async function load(): Promise<void> {
    failure = null;
    notice = null;
    const current = await onboardingConfig(guildId);
    if (current.ok) {
      adopt(current.value);
      loaded = true;
    } else {
      failure = current.error;
    }
  }

  onMount(() => {
    void load();
  });

  function addPrompt(): void {
    if (prompts.length >= PROMPTS_MAX) {
      return;
    }
    const taken = usedIds(prompts);
    const id = freshId("q", taken);
    taken.add(id);
    prompts = [
      ...prompts,
      { id, title: "", single_select: false, required: false, options: [{ id: freshId("r", taken), label: "", description: "", role_ids: [], channel_ids: [] }] },
    ];
  }

  function removePrompt(index: number): void {
    prompts = prompts.filter((_, position) => position !== index);
  }

  function addOption(index: number): void {
    const prompt = prompts[index];
    if (prompt === undefined || prompt.options.length >= OPTIONS_MAX) {
      return;
    }
    prompt.options = [
      ...prompt.options,
      { id: freshId("r", usedIds(prompts)), label: "", description: "", role_ids: [], channel_ids: [] },
    ];
  }

  function removeOption(index: number, optionIndex: number): void {
    const prompt = prompts[index];
    if (prompt !== undefined) {
      prompt.options = prompt.options.filter((_, position) => position !== optionIndex);
    }
  }

  function toggled(list: readonly Id[], id: Id, max: number): Id[] {
    if (list.includes(id)) {
      return list.filter((entry) => entry !== id);
    }
    return list.length >= max ? [...list] : [...list, id];
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || !loaded || issue !== null) {
      return;
    }
    busy = true;
    notice = null;
    const cleaned = prompts.map((prompt) => ({
      ...prompt,
      title: prompt.title.trim(),
      options: prompt.options.map((option) => ({ ...option, label: option.label.trim(), description: (option.description ?? "").trim() })),
    }));
    const saved = await saveOnboarding(guildId, {
      enabled,
      prompts: cleaned,
      default_channel_ids: defaults,
      hidden_default_channels: hiddenDefaults,
      updated_at: updatedAt,
    });
    busy = false;
    if (saved.ok) {
      failure = null;
      adopt(saved.value);
      notice = saved.value.enabled
        ? "Accueil enregistré : il s'ouvrira pour les nouveaux membres juste après le règlement."
        : "Accueil enregistré, désactivé pour l'instant.";
    } else {
      failure = saved.error;
    }
  }
</script>

<form class="pane" data-testid="guild-onboarding" onsubmit={(event) => void save(event)}>
  <fieldset class="ui-section first">
    <legend>Accueil des nouveaux membres</legend>
    <RcordSwitch
      bind:checked={enabled}
      label="Proposer l'accueil aux nouveaux arrivants"
      hint="Affiché juste après l'acceptation du règlement. Chacun peut revenir sur ses choix depuis le menu du serveur, « Salons et rôles »."
      testid="welcome-enabled"
    />
    <p class="ui-hint">
      Seuls les rôles sans permission de modération ni d'administration sont proposés. Le serveur refuse aussi les rôles
      gérés par un robot et ceux placés au-dessus de votre rôle le plus haut, puis revérifie chaque rôle à chaque réponse.
    </p>
  </fieldset>

  <fieldset class="ui-section">
    <legend>Questions ({prompts.length}/{PROMPTS_MAX})</legend>
    {#if !loaded}
      <p class="ui-hint" role="status">{failure === null ? "Chargement…" : "Les questions n'ont pas pu être lues."}</p>
    {:else}
      {#each prompts as prompt, index (prompt.id)}
        <div class="prompt" data-testid="welcome-question">
          <div class="prompt-head">
            <input
              class="ui-field"
              type="text"
              maxlength={TITLE_MAX_CHARS}
              bind:value={prompt.title}
              placeholder="Quels jeux vous intéressent ?"
              aria-label={`Intitulé de la question ${index + 1}`}
              data-testid="welcome-question-title"
            />
            <button
              type="button"
              class="icon-button warn"
              title="Retirer la question"
              aria-label={`Retirer la question ${index + 1}`}
              onclick={() => removePrompt(index)}
            >
              <Icon name="trash" size={14} />
            </button>
          </div>
          <div class="flags">
            <label><input type="checkbox" bind:checked={prompt.required} data-testid="welcome-question-required" />Réponse obligatoire</label>
            <label><input type="checkbox" bind:checked={prompt.single_select} />Un seul choix</label>
          </div>
          {#each prompt.options as option, optionIndex (option.id)}
            {#if veiledOption(option)}
              <div class="option" data-testid="welcome-answer-kept">
                <div class="option-head">
                  <p class="ui-hint kept">Réponse {optionIndex + 1} : elle ouvre un salon que vous ne voyez pas. Elle est gardée telle quelle.</p>
                  <button
                    type="button"
                    class="icon-button warn"
                    title="Retirer la réponse"
                    aria-label={`Retirer la réponse ${optionIndex + 1}`}
                    disabled={prompt.options.length <= 1}
                    onclick={() => removeOption(index, optionIndex)}
                  >
                    <Icon name="close" size={14} />
                  </button>
                </div>
              </div>
            {:else}
              <div class="option" data-testid="welcome-answer">
                <div class="option-head">
                  <input
                    class="ui-field"
                    type="text"
                    maxlength={LABEL_MAX_CHARS}
                    bind:value={option.label}
                    placeholder="FPS"
                    aria-label={`Réponse ${optionIndex + 1} de la question ${index + 1}`}
                    data-testid="welcome-answer-label"
                  />
                  <input
                    class="ui-field"
                    type="text"
                    maxlength={DESCRIPTION_MAX_CHARS}
                    bind:value={option.description}
                    placeholder="Description (facultative)"
                    aria-label={`Description de la réponse ${optionIndex + 1}`}
                  />
                  <button
                    type="button"
                    class="icon-button warn"
                    title="Retirer la réponse"
                    aria-label={`Retirer la réponse ${optionIndex + 1}`}
                    disabled={prompt.options.length <= 1}
                    onclick={() => removeOption(index, optionIndex)}
                  >
                    <Icon name="close" size={14} />
                  </button>
                </div>
                <div class="picks" role="group" aria-label={`Rôles donnés (${OPTION_ROLES_MAX} au plus)`}>
                  <span class="picks-title">Rôles</span>
                  {#each roles as role (role.id)}
                    <button
                      type="button"
                      class="chip"
                      class:on={option.role_ids.includes(role.id)}
                      aria-pressed={option.role_ids.includes(role.id)}
                      data-testid="welcome-answer-role"
                      data-role={role.name}
                      onclick={() => (option.role_ids = toggled(option.role_ids, role.id, OPTION_ROLES_MAX))}
                    >
                      <Icon name="shield" size={11} />{role.name}
                    </button>
                  {:else}
                    <span class="ui-hint">Aucun rôle d'accès disponible.</span>
                  {/each}
                </div>
                <div class="picks" role="group" aria-label={`Salons ouverts (${OPTION_CHANNELS_MAX} au plus)`}>
                  <span class="picks-title">Salons</span>
                  {#each channels as channel (channel.id)}
                    <button
                      type="button"
                      class="chip"
                      class:on={option.channel_ids.includes(channel.id)}
                      aria-pressed={option.channel_ids.includes(channel.id)}
                      data-testid="welcome-answer-channel"
                      onclick={() => (option.channel_ids = toggled(option.channel_ids, channel.id, OPTION_CHANNELS_MAX - (option.hidden_channels ?? 0)))}
                    >
                      <Icon name="hash" size={11} />{channel.name}
                    </button>
                  {/each}
                  {#if (option.hidden_channels ?? 0) > 0}
                    <span class="ui-hint">et {option.hidden_channels} que vous ne voyez pas, gardé{(option.hidden_channels ?? 0) > 1 ? "s" : ""}.</span>
                    <button
                      type="button"
                      class="chip"
                      aria-label={`Retirer de la réponse ${optionIndex + 1} ce que vous ne voyez pas`}
                      data-testid="welcome-answer-forget"
                      onclick={() => (option.hidden_channels = 0)}
                    >
                      <Icon name="close" size={11} />Retirer
                    </button>
                  {/if}
                </div>
              </div>
            {/if}
          {/each}
          <button
            type="button"
            class="button-quiet"
            disabled={prompt.options.length >= OPTIONS_MAX}
            data-testid="welcome-add-answer"
            onclick={() => addOption(index)}
          >
            <Icon name="plus" size={14} />
            Ajouter une réponse
          </button>
        </div>
      {/each}
      <button
        type="button"
        class="button-quiet"
        disabled={prompts.length >= PROMPTS_MAX}
        data-testid="welcome-add-question"
        onclick={addPrompt}
      >
        <Icon name="plus" size={14} />
        Ajouter une question
      </button>
    {/if}
  </fieldset>

  <fieldset class="ui-section">
    <legend>Salons recommandés ({defaults.length + hiddenDefaults}/{DEFAULT_CHANNELS_MAX})</legend>
    <div class="picks" role="group" aria-label="Salons recommandés à tous">
      {#each channels as channel (channel.id)}
        <button
          type="button"
          class="chip"
          class:on={defaults.includes(channel.id)}
          aria-pressed={defaults.includes(channel.id)}
          data-testid="welcome-default-channel"
          onclick={() => (defaults = toggled(defaults, channel.id, DEFAULT_CHANNELS_MAX - hiddenDefaults))}
        >
          <Icon name="hash" size={11} />{channel.name}
        </button>
      {/each}
      {#if hiddenDefaults > 0}
        <span class="ui-hint" data-testid="welcome-default-kept">et {hiddenDefaults} que vous ne voyez pas, gardé{hiddenDefaults > 1 ? "s" : ""}.</span>
        <button
          type="button"
          class="chip"
          aria-label="Retirer des salons recommandés ce que vous ne voyez pas"
          data-testid="welcome-default-forget"
          onclick={() => (hiddenDefaults = 0)}
        >
          <Icon name="close" size={11} />Retirer
        </button>
      {/if}
    </div>
  </fieldset>

  {#if issue}
    <p class="ui-alert warning" role="status">{issue}</p>
  {/if}
  {#if failure}
    <p class="ui-alert danger" role="alert" data-testid="welcome-admin-error">{failure}</p>
    {#if !loaded || failure === ONBOARDING_CHANGED}
      <div class="ui-actions">
        <button type="button" class="button-secondary" data-testid="welcome-reread" onclick={() => void load()}>
          {loaded ? "Relire l'accueil" : "Réessayer"}
        </button>
      </div>
    {/if}
  {/if}
  <div class="ui-actions">
    <button type="submit" class="button-primary" disabled={busy || !loaded || issue !== null} data-testid="welcome-save">
      Enregistrer l'accueil
    </button>
    {#if notice}
      <span class="saved" role="status" data-testid="welcome-admin-saved">{notice}</span>
    {/if}
  </div>
</form>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .prompt {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 12px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    min-width: 0;
  }
  .prompt-head,
  .option-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .prompt-head input,
  .option-head input {
    flex: 1 1 180px;
    min-width: 0;
  }
  .kept {
    flex: 1 1 180px;
    margin: 0;
  }
  .flags {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .flags label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .option {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 0 8px 12px;
    border-left: 2px solid var(--border-muted);
    min-width: 0;
  }
  .picks {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .picks-title {
    margin-right: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 28px;
    padding: 2px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill, 999px);
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .chip:focus-visible {
    outline: 2px solid var(--focus-ring, var(--brand));
    outline-offset: 1px;
  }
  .saved {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  @media (max-width: 767px) {
    .chip {
      min-height: 44px;
    }
  }
</style>
