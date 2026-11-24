<script lang="ts">
  import { onMount } from "svelte";
  import { idSegment, request } from "../../lib/api";
  import type { AutomodTrigger, Id } from "../../lib/api";
  import {
    RULE_TIMEOUTS,
    TRIGGER_LABELS,
    draftIssue,
    draftOf,
    emptyDraft,
    ruleBody,
    ruleSummary,
  } from "../../lib/automodRules";
  import type { AutomodRule, RuleDraft } from "../../lib/automodRules";
  import { app, run } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let rules = $state<AutomodRule[] | null>(null);
  let draft = $state<RuleDraft | null>(null);
  let editing = $state<Id | null>(null);
  let issue = $state<string | null>(null);
  let busy = $state(false);

  const path = $derived(`/guilds/${idSegment(guildId)}/automod/rules`);
  const textChannels = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"),
  );
  const exemptable = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind !== "voice"),
  );
  const roles = $derived($app.roles.filter((role) => role.guild_id === guildId && role.name !== "@everyone"));

  onMount(() => {
    void refresh();
  });

  async function refresh(): Promise<void> {
    rules = (await run(() => request<AutomodRule[]>("GET", path))) ?? [];
  }

  function start(trigger: AutomodTrigger): void {
    editing = null;
    draft = emptyDraft(trigger);
    issue = null;
  }

  function edit(rule: AutomodRule): void {
    editing = rule.id;
    draft = draftOf(rule);
    issue = null;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (draft === null || busy) {
      return;
    }
    issue = draftIssue(draft);
    if (issue !== null) {
      return;
    }
    busy = true;
    const body = ruleBody(draft);
    const saved =
      editing === null
        ? await run(() => request<AutomodRule>("POST", path, { ...body, trigger_type: draft?.trigger }))
        : await run(() => request<AutomodRule>("PATCH", `${path}/${idSegment(editing ?? "")}`, body));
    busy = false;
    if (saved !== undefined) {
      draft = null;
      editing = null;
      await refresh();
    }
  }

  async function toggle(rule: AutomodRule, enabled: boolean): Promise<void> {
    await run(() => request<AutomodRule>("PATCH", `${path}/${idSegment(rule.id)}`, { enabled }));
    await refresh();
  }

  async function remove(rule: AutomodRule): Promise<void> {
    await run(() => request<unknown>("DELETE", `${path}/${idSegment(rule.id)}`));
    await refresh();
  }

  function flip(list: Id[], id: Id): Id[] {
    return list.includes(id) ? list.filter((entry) => entry !== id) : [...list, id];
  }
</script>

<div class="automod" data-testid="automod-rules">
  {#if rules === null}
    <p class="ui-hint">Chargement…</p>
  {:else}
    <ul class="rules">
      {#each rules as rule (rule.id)}
        <li class="ui-row" data-testid="automod-rule" data-trigger={rule.trigger_type}>
          <Icon name="shield" size={16} />
          <span class="grow">
            <strong>{rule.name}</strong>
            <span class="ui-hint">{TRIGGER_LABELS[rule.trigger_type]} · {ruleSummary(rule)}</span>
          </span>
          <RcordSwitch
            bare
            label={`Activer ${rule.name}`}
            checked={rule.enabled}
            onchange={(checked: boolean) => void toggle(rule, checked)}
          />
          <button type="button" class="icon-button small" title="Modifier" aria-label={`Modifier ${rule.name}`} onclick={() => edit(rule)}>
            <Icon name="pencil" size={14} />
          </button>
          <button type="button" class="icon-button small" title="Supprimer" aria-label={`Supprimer ${rule.name}`} onclick={() => void remove(rule)}>
            <Icon name="trash" size={14} />
          </button>
        </li>
      {:else}
        <li class="ui-empty">Aucune règle AutoMod pour l'instant.</li>
      {/each}
    </ul>
    <div class="ui-actions">
      {#each Object.entries(TRIGGER_LABELS) as [trigger, label] (trigger)}
        <button
          type="button"
          class="button-secondary"
          data-testid={`automod-new-${trigger}`}
          onclick={() => start(trigger as AutomodTrigger)}
        >
          <Icon name="plus" size={14} /> {label}
        </button>
      {/each}
    </div>
  {/if}

  {#if draft !== null}
    <form class="editor" onsubmit={save} data-testid="automod-editor">
      <label class="ui-form-label">
        Nom de la règle
        <input class="ui-field" type="text" maxlength="100" bind:value={draft.name} data-testid="automod-name" />
      </label>
      {#if draft.trigger === "keyword"}
        <label class="ui-form-label">
          Mots ou expressions (un par ligne, * pour un préfixe ou un suffixe)
          <textarea class="ui-field" rows="4" bind:value={draft.words} data-testid="automod-words"></textarea>
        </label>
      {:else if draft.trigger === "link"}
        <label class="ui-form-label">
          Domaines autorisés (un par ligne)
          <textarea class="ui-field" rows="3" bind:value={draft.allowList} data-testid="automod-allow"></textarea>
        </label>
      {:else if draft.trigger === "mention_spam"}
        <label class="ui-form-label">
          Mentions autorisées par message
          <input class="ui-field" type="number" min="1" max="50" bind:value={draft.mentionLimit} data-testid="automod-mentions" />
        </label>
      {:else}
        <p class="ui-hint">Les invitations vers ce serveur restent permises.</p>
      {/if}
      <fieldset class="actions">
        <legend class="ui-form-label">Actions</legend>
        <label class="check">
          <input type="checkbox" bind:checked={draft.block} data-testid="automod-block" />
          Bloquer le message
        </label>
        <label class="ui-form-label">
          Alerte dans un salon de logs
          <RcordSelect
            testid="automod-alert"
            value={draft.alertChannel ?? ""}
            options={[{ value: "", label: "Aucune alerte" }, ...textChannels.map((channel) => ({ value: channel.id, label: `# ${channel.name}` }))]}
            onchange={(value: string) => {
              if (draft !== null) {
                draft.alertChannel = value === "" ? null : value;
              }
            }}
          />
        </label>
        <label class="ui-form-label">
          Exclusion temporaire automatique
          <RcordSelect
            testid="automod-timeout"
            value={draft.timeout === null ? "" : String(draft.timeout)}
            options={[{ value: "", label: "Aucune" }, ...RULE_TIMEOUTS.map((choice) => ({ value: String(choice.value), label: choice.label }))]}
            onchange={(value: string) => {
              if (draft !== null) {
                draft.timeout = value === "" ? null : Number(value);
              }
            }}
          />
        </label>
      </fieldset>
      {#if roles.length > 0}
        <fieldset class="exempt">
          <legend class="ui-form-label">Rôles exemptés</legend>
          {#each roles as role (role.id)}
            <label class="check">
              <input
                type="checkbox"
                checked={draft.exemptRoles.includes(role.id)}
                onchange={() => draft !== null && (draft.exemptRoles = flip(draft.exemptRoles, role.id))}
              />
              {role.name}
            </label>
          {/each}
        </fieldset>
      {/if}
      <fieldset class="exempt">
        <legend class="ui-form-label">Salons exemptés</legend>
        {#each exemptable as channel (channel.id)}
          <label class="check">
            <input
              type="checkbox"
              checked={draft.exemptChannels.includes(channel.id)}
              onchange={() => draft !== null && (draft.exemptChannels = flip(draft.exemptChannels, channel.id))}
            />
            {channel.kind === "category" ? channel.name.toUpperCase() : `# ${channel.name}`}
          </label>
        {/each}
      </fieldset>
      {#if issue !== null}
        <p class="ui-alert danger" role="alert">{issue}</p>
      {/if}
      <div class="ui-actions">
        <button type="button" class="button-quiet" onclick={() => (draft = null)}>Annuler</button>
        <button type="submit" class="button-primary" disabled={busy} data-testid="automod-save">
          {editing === null ? "Créer la règle" : "Enregistrer"}
        </button>
      </div>
    </form>
  {/if}
</div>

<style>
  .automod {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .rules {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
  }
  .actions,
  .exempt {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 14px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .actions legend,
  .exempt legend {
    width: 100%;
  }
  .check {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: 0.875rem;
  }
</style>
