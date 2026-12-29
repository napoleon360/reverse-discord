<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { idSegment, request } from "../../lib/api";
  import type { AutomodTrigger, Id } from "../../lib/api";
  import {
    FIXED_TRIGGERS,
    LOCKDOWN_CHOICES,
    RULE_TIMEOUTS,
    TRIGGER_LABELS,
    draftIssue,
    draftOf,
    emptyDraft,
    ruleBody,
    ruleSummary,
  } from "../../lib/automodRules";
  import type { AutomodRule, RaidState, RuleDraft } from "../../lib/automodRules";
  import { onDispatch } from "../../lib/panels";
  import { app, run } from "../../lib/store";
  import { UNSEEN_ROOM, unseenChoice } from "../../lib/unseenRoom";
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
  let raid = $state<RaidState | null>(null);
  let lifting = $state(false);
  let confirmLift = $state(false);
  let stop: (() => void) | null = null;

  const path = $derived(`/guilds/${idSegment(guildId)}/automod/rules`);
  const raidPath = $derived(`/guilds/${idSegment(guildId)}/automod/raid`);
  const raidUntil = $derived(
    raid?.active === true && typeof raid.until === "number"
      ? new Date(raid.until * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" })
      : null,
  );
  const textChannels = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"),
  );
  const exemptable = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind !== "voice"),
  );
  const roles = $derived($app.roles.filter((role) => role.guild_id === guildId && role.name !== "@everyone"));

  onMount(() => {
    void refresh();
    stop = onDispatch((event, payload) => {
      if (event === "GUILD_RAID_UPDATE" && payload.guild_id === guildId) {
        raid = payload as unknown as RaidState;
        confirmLift = false;
      }
    });
  });

  onDestroy(() => stop?.());

  async function refresh(): Promise<void> {
    rules = ((await run(() => request<AutomodRule[]>("GET", path))) ?? []).filter((rule) => rule.trigger_type !== "ai_policy");
    if (rules.some((rule) => rule.trigger_type === "raid")) {
      raid = (await run(() => request<RaidState>("GET", raidPath))) ?? null;
    }
  }

  async function lift(): Promise<void> {
    if (!confirmLift) {
      confirmLift = true;
      return;
    }
    lifting = true;
    const lifted = await run(() => request<RaidState>("DELETE", raidPath));
    lifting = false;
    confirmLift = false;
    if (lifted !== undefined) {
      raid = lifted;
    }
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
  {#if raid?.active === true}
    <div class="lockdown" role="status" data-testid="automod-raid-active">
      <Icon name="shield" size={18} />
      <span class="grow">
        <strong>Confinement anti-raid actif{raidUntil === null ? "" : ` jusqu'à ${raidUntil}`}</strong>
        <span class="ui-hint">
          {raid.joins} arrivée{raid.joins > 1 ? "s" : ""} détectée{raid.joins > 1 ? "s" : ""}{raid.pause_invites ? " · invitations suspendues" : ""}{raid.hold_newcomers ? " · nouveaux arrivants en attente" : ""}
        </span>
      </span>
      <button
        type="button"
        class={confirmLift ? "button-danger" : "button-secondary"}
        disabled={lifting}
        data-testid="automod-raid-lift"
        onclick={() => void lift()}
      >
        {confirmLift ? "Confirmer la levée" : "Lever le confinement"}
      </button>
    </div>
  {/if}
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
      {#each FIXED_TRIGGERS as trigger (trigger)}
        <button
          type="button"
          class="button-secondary"
          data-testid={`automod-new-${trigger}`}
          onclick={() => start(trigger)}
        >
          <Icon name="plus" size={14} /> {TRIGGER_LABELS[trigger]}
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
      {:else if draft.trigger === "spam"}
        <div class="numbers">
          <label class="ui-form-label">
            Messages semblables
            <input class="ui-field" type="number" min="2" max="20" bind:value={draft.spamCount} data-testid="automod-spam-count" />
          </label>
          <label class="ui-form-label">
            En (secondes)
            <input class="ui-field" type="number" min="5" max="600" bind:value={draft.spamWindow} data-testid="automod-spam-window" />
          </label>
          <label class="ui-form-label">
            Ressemblance (%)
            <input class="ui-field" type="number" min="50" max="100" bind:value={draft.similarity} data-testid="automod-spam-similarity" />
          </label>
        </div>
        <p class="ui-hint">Les messages de moins de trois lettres ou chiffres et les envois de fichiers seuls ne comptent pas.</p>
      {:else if draft.trigger === "raid"}
        <div class="numbers">
          <label class="ui-form-label">
            Arrivées
            <input class="ui-field" type="number" min="3" max="500" bind:value={draft.joinThreshold} data-testid="automod-raid-joins" />
          </label>
          <label class="ui-form-label">
            En (secondes)
            <input class="ui-field" type="number" min="10" max="3600" bind:value={draft.joinWindow} data-testid="automod-raid-window" />
          </label>
          <label class="ui-form-label">
            Durée du confinement
            <RcordSelect
              testid="automod-raid-lockdown"
              value={String(draft.lockdown)}
              options={LOCKDOWN_CHOICES.map((choice) => ({ value: String(choice.value), label: choice.label }))}
              onchange={(value: string) => {
                if (draft !== null) {
                  draft.lockdown = Number(value);
                }
              }}
            />
          </label>
        </div>
        <p class="ui-hint">Les membres arrivés pendant la vague sont mis en attente ; les robots installés ne comptent pas.</p>
      {:else}
        <p class="ui-hint">Les invitations vers ce serveur restent permises.</p>
      {/if}
      <fieldset class="actions">
        <legend class="ui-form-label">Actions</legend>
        {#if draft.trigger === "raid"}
          <label class="check">
            <input type="checkbox" bind:checked={draft.pauseInvites} data-testid="automod-raid-pause" />
            Suspendre les invitations
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={draft.holdNewcomers} data-testid="automod-raid-hold" />
            Mettre les nouveaux arrivants en attente
          </label>
        {:else}
          <label class="check">
            <input type="checkbox" bind:checked={draft.block} data-testid="automod-block" />
            Bloquer le message
          </label>
        {/if}
        <label class="ui-form-label">
          Alerte dans un salon de logs
          <RcordSelect
            testid="automod-alert"
            value={draft.alertChannel ?? ""}
            options={[{ value: "", label: "Aucune alerte" }, ...textChannels.map((channel) => ({ value: channel.id, label: `# ${channel.name}` })), ...unseenChoice(draft.alertChannel)]}
            onchange={(value: string) => {
              if (draft !== null) {
                draft.alertChannel = value === "" ? null : value;
              }
            }}
          />
        </label>
        {#if draft.trigger !== "raid"}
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
        {/if}
      </fieldset>
      {#if roles.length > 0 && draft.trigger !== "raid"}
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
      {#if draft.trigger !== "raid"}
      <fieldset class="exempt">
        <legend class="ui-form-label">Salons exemptés</legend>
        {#if draft.exemptChannels.includes(UNSEEN_ROOM)}
          <p class="ui-hint" data-testid="automod-unseen-exempt">Des salons hors de votre vue sont aussi exemptés : ils le restent.</p>
        {/if}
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
      {/if}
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
  .lockdown {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--rcord-danger, #dc2626) 55%, transparent);
    border-radius: var(--radius-md);
    background-color: color-mix(in srgb, var(--rcord-danger, #dc2626) 10%, transparent);
    color: var(--text-strong);
  }
  .numbers {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .numbers .ui-form-label {
    flex: 1 1 140px;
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
  .exempt legend,
  .exempt .ui-hint {
    width: 100%;
  }
  .check {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: 0.875rem;
  }
</style>
