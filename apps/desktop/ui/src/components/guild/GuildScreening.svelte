<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import {
    SCREENING_DESCRIPTION_MAX,
    SCREENING_RULE_MAX,
    SCREENING_RULES_MAX,
    movedRule,
    screeningIssue,
  } from "../../lib/channelTexts";
  import { loadScreening, saveScreening } from "../../lib/channelTools";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let enabled = $state(false);
  let description = $state("");
  let rules = $state<string[]>([]);
  let loaded = $state(false);
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const issue = $derived(screeningIssue({ enabled, description, rules }));

  onMount(() => {
    void loadScreening(guildId).then((current) => {
      loaded = true;
      if (current.ok) {
        enabled = current.value.enabled;
        description = current.value.description;
        rules = current.value.rules.length > 0 ? [...current.value.rules] : [""];
      } else {
        failure = current.error;
        rules = [""];
      }
    });
  });

  function addRule(): void {
    if (rules.length < SCREENING_RULES_MAX) {
      rules = [...rules, ""];
    }
  }

  function removeRule(index: number): void {
    rules = rules.filter((_, position) => position !== index);
  }

  function move(index: number, step: -1 | 1): void {
    rules = movedRule(rules, index, step);
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || issue !== null) {
      return;
    }
    busy = true;
    const saved = await saveScreening(guildId, { enabled, description, rules });
    busy = false;
    if (saved.ok) {
      failure = null;
      rules = saved.value.rules.length > 0 ? [...saved.value.rules] : [""];
      notice = saved.value.enabled
        ? "Règlement enregistré : les nouveaux membres devront l'accepter."
        : "Règlement enregistré, écran désactivé.";
    } else {
      failure = saved.error;
      notice = null;
    }
  }
</script>

<form class="pane" data-testid="guild-screening" onsubmit={(event) => void save(event)}>
  <fieldset class="ui-section first">
    <legend>Écran de règlement</legend>
    <RcordSwitch
      bind:checked={enabled}
      label="Exiger l'acceptation du règlement"
      hint="Tant qu'un nouvel arrivant n'a pas accepté, il ne peut ni écrire, ni réagir, ni rejoindre un salon vocal."
      testid="screening-enabled"
    />
    <label class="ui-form-label">
      Message d'accueil
      <textarea
        class="ui-field"
        rows="2"
        maxlength={SCREENING_DESCRIPTION_MAX}
        bind:value={description}
        placeholder="Bienvenue ! Prenez une minute pour lire nos règles."
        data-testid="screening-description"
      ></textarea>
    </label>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Règles ({rules.filter((rule) => rule.trim() !== "").length}/{SCREENING_RULES_MAX})</legend>
    {#if !loaded}
      <p class="ui-hint">Chargement…</p>
    {:else}
      <ol class="rules">
        {#each rules as _, index (index)}
          <li>
            <span class="number" aria-hidden="true">{index + 1}</span>
            <textarea
              class="ui-field"
              rows="2"
              maxlength={SCREENING_RULE_MAX}
              bind:value={rules[index]}
              aria-label={`Règle ${index + 1}`}
              placeholder="Soyez courtois avec tout le monde"
              data-testid="screening-rule-input"
            ></textarea>
            <span class="tools">
              <button
                type="button"
                class="icon-button"
                title="Monter"
                aria-label={`Monter la règle ${index + 1}`}
                disabled={index === 0}
                onclick={() => move(index, -1)}
              >
                <Icon name="arrow-up" size={14} />
              </button>
              <button
                type="button"
                class="icon-button"
                title="Descendre"
                aria-label={`Descendre la règle ${index + 1}`}
                disabled={index === rules.length - 1}
                onclick={() => move(index, 1)}
              >
                <Icon name="arrow-down" size={14} />
              </button>
              <button
                type="button"
                class="icon-button warn"
                title="Retirer"
                aria-label={`Retirer la règle ${index + 1}`}
                onclick={() => removeRule(index)}
              >
                <Icon name="trash" size={14} />
              </button>
            </span>
          </li>
        {/each}
      </ol>
      <button
        type="button"
        class="button-quiet"
        disabled={rules.length >= SCREENING_RULES_MAX}
        data-testid="screening-add-rule"
        onclick={addRule}
      >
        <Icon name="plus" size={14} />
        Ajouter une règle
      </button>
    {/if}
  </fieldset>
  {#if issue}
    <p class="ui-alert warning" role="status">{issue}</p>
  {/if}
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
  {/if}
  <div class="ui-actions">
    <button type="submit" class="button-primary" disabled={busy || issue !== null} data-testid="screening-save">
      Enregistrer le règlement
    </button>
    {#if notice}
      <span class="saved" role="status">{notice}</span>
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
  .rules {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0 0 8px;
    padding: 0;
    list-style: none;
  }
  .rules li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .rules textarea {
    flex: 1;
    min-width: 0;
    resize: vertical;
  }
  .number {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    margin-top: 6px;
    border-radius: 50%;
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .tools {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .saved {
    color: var(--text-success);
    font-size: 0.8125rem;
  }
</style>
