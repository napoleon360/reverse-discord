<script lang="ts">
  import { formatField } from "../../lib/formatAction";
  import { onDestroy, onMount } from "svelte";
  import { ApiError, addReaction, createRole, idSegment, request, sendMessage } from "../../lib/apiAll";
  import type { Id, Role } from "../../lib/apiAll";
  import {
    ACTION_LABELS,
    ACTIONS_MAX,
    ALLOWED_ACTIONS,
    AUTOMATION_UPDATE_EVENT,
    AUTOMATIONS_MAX,
    REACTION_EMOJI,
    TEMPLATES,
    TRIGGER_LABELS,
    VARIABLES,
    actionSummary,
    bodyOf,
    cooldownLabel,
    draftIssue,
    draftOf,
    emptyAction,
    emptyDraft,
    previewText,
    reactionPrompt,
    reactionRolesTemplate,
    rulesTemplate,
    triggerSummary,
    welcomeTemplate,
  } from "../../lib/automationRules";
  import type {
    ActionKind,
    Automation,
    AutomationBody,
    AutomationDraft,
    Sample,
    TemplateId,
    TriggerKind,
  } from "../../lib/automationRules";
  import { formatSlowmode } from "../../lib/channelSettings";
  import { displayName, formatDate } from "../../lib/format";
  import { guildEvents, watchGuildEvents } from "../../lib/guildEvents";
  import { onDispatch } from "../../lib/panels";
  import { ADMINISTRATOR, grants } from "../../lib/permissions";
  import { app, guildPermissions, isEveryoneRole } from "../../lib/store";
  import { UNSEEN_ROOM, usesUnseenRoom } from "../../lib/unseenRoom";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let automations = $state<Automation[] | null>(null);
  let draft = $state<AutomationDraft | null>(null);
  let editing = $state<Id | null>(null);
  let held = $state(false);
  let issue = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);

  const path = $derived(`/guilds/${idSegment(guildId)}/automations`);
  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);
  const textChannels = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"),
  );
  const channelChoices = $derived(textChannels.map((channel) => ({ value: channel.id, label: `# ${channel.name}` })));
  const me = $derived($app.user?.id ?? "");
  const owner = $derived(guild !== null && guild.owner_id === me);
  const granted = $derived(guildPermissions($app));
  const topPosition = $derived(
    $app.roles
      .filter((role) => ($app.memberRoles[me] ?? []).includes(role.id))
      .reduce((top, role) => Math.max(top, role.position), Number.NEGATIVE_INFINITY),
  );
  const delegable = $derived(
    $app.roles
      .filter((role) => role.guild_id === guildId && !isEveryoneRole(role))
      .filter((role) => owner || role.position < topPosition)
      .filter((role) => owner || grants(granted, ADMINISTRATOR) || (role.permissions & ~granted) === 0)
      .sort((left, right) => right.position - left.position),
  );
  const roleChoices = $derived(delegable.map((role) => ({ value: role.id, label: `@${role.name}` })));
  const sample = $derived<Sample>({
    userId: me,
    username: displayName($app.user, me),
    server: guild?.name ?? "",
    memberCount: $app.members.length,
  });
  const slowed = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && (channel.slowmode_secs ?? 0) > 0),
  );
  const limited = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && (channel.user_limit ?? 0) > 0),
  );
  const upcoming = $derived(
    ($guildEvents[guildId] ?? []).filter((event) => event.status === "scheduled" || event.status === "active"),
  );
  const full = $derived(automations !== null && automations.length >= AUTOMATIONS_MAX);

  let stopListening: (() => void) | null = null;

  onMount(() => {
    void refresh();
    void watchGuildEvents(guildId);
    stopListening = onDispatch((event, payload) => {
      if (event === AUTOMATION_UPDATE_EVENT && payload.guild_id === guildId) {
        void refresh();
      }
    });
  });

  onDestroy(() => stopListening?.());

  function reason(error: unknown): string {
    if (error instanceof ApiError) {
      switch (error.code) {
        case 40050:
          return `Un serveur compte ${AUTOMATIONS_MAX} automatisations au plus.`;
        case 40051:
          return "Ce rôle est au-dessus du vôtre ou porte des permissions que vous n'avez pas.";
        case 40052:
          return "Ce nom de commande est déjà utilisé sur ce serveur.";
        default:
          return error.message;
      }
    }
    return "La requête n'a pas abouti.";
  }

  function channelName(channelId: Id): string {
    if (channelId === UNSEEN_ROOM) {
      return "salon hors de votre vue";
    }
    return $app.channels.find((channel) => channel.id === channelId)?.name ?? "salon supprimé";
  }

  function roleName(roleId: Id): string {
    return $app.roles.find((role) => role.id === roleId)?.name ?? "rôle supprimé";
  }

  async function refresh(): Promise<void> {
    try {
      automations = await request<Automation[]>("GET", path);
    } catch (error) {
      issue = reason(error);
      automations = automations ?? [];
    }
  }

  async function create(body: AutomationBody): Promise<boolean> {
    try {
      const created = await request<Automation>("POST", path, body);
      automations = [...(automations ?? []).filter((entry) => entry.id !== created.id), created];
      notice = `Automatisation « ${created.name} » créée.`;
      issue = null;
      return true;
    } catch (error) {
      issue = reason(error);
      notice = null;
      return false;
    }
  }

  function welcomeChannel(): Id | null {
    const preferred = textChannels.find((channel) => /bienvenue|welcome|accueil|g[ée]n[ée]ral/i.test(channel.name));
    return (preferred ?? textChannels[0])?.id ?? null;
  }

  async function ensureRole(name: string): Promise<Role> {
    const known = delegable.find((role) => role.name === name);
    if (known !== undefined) {
      return known;
    }
    return createRole(guildId, { name, permissions: 0, position: 1, mentionable: false });
  }

  async function applyTemplate(template: TemplateId): Promise<void> {
    if (busy || full) {
      return;
    }
    busy = true;
    issue = null;
    notice = null;
    try {
      if (template === "rules") {
        await create(rulesTemplate());
        return;
      }
      const channelId = welcomeChannel();
      if (channelId === null) {
        issue = "Ce serveur n'a aucun salon textuel.";
        return;
      }
      if (template === "welcome") {
        const role = await ensureRole("Membre");
        await create(welcomeTemplate(channelId, role.id));
        return;
      }
      const role = await ensureRole("Abonné");
      const posted = await sendMessage(channelId, reactionPrompt(role.name));
      await addReaction(channelId, posted.id, REACTION_EMOJI);
      await create(reactionRolesTemplate(channelId, posted.id, role.id));
    } catch (error) {
      issue = reason(error);
    } finally {
      busy = false;
    }
  }

  function start(trigger: TriggerKind): void {
    editing = null;
    held = false;
    draft = emptyDraft(trigger);
    issue = null;
    notice = null;
  }

  function edit(automation: Automation): void {
    editing = automation.id;
    held = usesUnseenRoom(automation);
    draft = draftOf(automation);
    issue = null;
    notice = null;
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
    const body = bodyOf(draft);
    const { name, enabled, cooldown_secs } = body;
    try {
      if (editing === null) {
        if (await create(body)) {
          draft = null;
        }
      } else {
        const saved = await request<Automation>("PATCH", `${path}/${idSegment(editing)}`, held ? { name, enabled, cooldown_secs } : body);
        automations = (automations ?? []).map((entry) => (entry.id === saved.id ? saved : entry));
        notice = `Automatisation « ${saved.name} » enregistrée.`;
        draft = null;
        editing = null;
      }
    } catch (error) {
      issue = reason(error);
    } finally {
      busy = false;
    }
  }

  async function toggle(automation: Automation, enabled: boolean): Promise<void> {
    try {
      const saved = await request<Automation>("PATCH", `${path}/${idSegment(automation.id)}`, { enabled });
      automations = (automations ?? []).map((entry) => (entry.id === saved.id ? saved : entry));
    } catch (error) {
      issue = reason(error);
    }
  }

  async function remove(automation: Automation): Promise<void> {
    try {
      await request<unknown>("DELETE", `${path}/${idSegment(automation.id)}`);
      automations = (automations ?? []).filter((entry) => entry.id !== automation.id);
      if (editing === automation.id) {
        draft = null;
        editing = null;
      }
    } catch (error) {
      issue = reason(error);
    }
  }

  function addAction(kind: ActionKind): void {
    if (draft !== null && draft.actions.length < ACTIONS_MAX) {
      draft.actions = [...draft.actions, emptyAction(kind)];
    }
  }

  function dropAction(index: number): void {
    if (draft !== null) {
      draft.actions = draft.actions.filter((_, position) => position !== index);
    }
  }

  function retype(index: number, kind: ActionKind): void {
    if (draft !== null) {
      draft.actions = draft.actions.map((action, position) => (position === index ? { ...emptyAction(kind), channelId: action.channelId, content: action.content } : action));
    }
  }
</script>

<div class="pane" data-testid="guild-panel-automations">
  <fieldset class="ui-section first">
    <legend>Modèles en un clic</legend>
    <p class="ui-hint">
      Exécutés directement par votre serveur rcord, sans robot à héberger. Chaque modèle crée une règle que vous pouvez
      ensuite modifier.
    </p>
    <div class="templates">
      {#each TEMPLATES as template (template.id)}
        <button
          type="button"
          class="template"
          disabled={busy || full}
          data-testid={`automation-template-${template.id}`}
          onclick={() => void applyTemplate(template.id)}
        >
          <strong>{template.label}</strong>
          <span class="ui-hint">{template.hint}</span>
        </button>
      {/each}
    </div>
    {#if notice !== null}
      <p class="ui-alert success" role="status" data-testid="automation-notice">{notice}</p>
    {/if}
    {#if issue !== null && draft === null}
      <p class="ui-alert danger" role="alert" data-testid="automation-error">{issue}</p>
    {/if}
  </fieldset>

  <fieldset class="ui-section">
    <legend>Automatisations du serveur</legend>
    {#if automations === null}
      <p class="ui-hint">Chargement…</p>
    {:else}
      <p class="ui-hint" data-testid="automation-count">{automations.length} sur {AUTOMATIONS_MAX} automatisations.</p>
      <ul class="list">
        {#each automations as automation (automation.id)}
          <li class="ui-row" data-testid="automation-rule" data-trigger={automation.trigger.type} data-id={automation.id}>
            <Icon name="refresh" size={16} />
            <span class="grow">
              <strong>{automation.name}</strong>
              <span class="ui-hint">
                {TRIGGER_LABELS[automation.trigger.type]} · {triggerSummary(automation.trigger, channelName)}
              </span>
              <span class="ui-hint">
                {automation.actions.map((action) => actionSummary(action, roleName, channelName)).join(", ")} · {cooldownLabel(automation.cooldown_secs)}
              </span>
            </span>
            <RcordSwitch
              bare
              label={`Activer ${automation.name}`}
              checked={automation.enabled}
              testid={`automation-toggle-${automation.id}`}
              onchange={(checked: boolean) => void toggle(automation, checked)}
            />
            <button type="button" class="icon-button small" title="Modifier" aria-label={`Modifier ${automation.name}`} onclick={() => edit(automation)}>
              <Icon name="pencil" size={14} />
            </button>
            <button type="button" class="icon-button small" title="Supprimer" aria-label={`Supprimer ${automation.name}`} data-testid={`automation-delete-${automation.id}`} onclick={() => void remove(automation)}>
              <Icon name="trash" size={14} />
            </button>
          </li>
        {:else}
          <li class="ui-empty">Aucune automatisation pour l'instant : partez d'un modèle ou d'une règle vide.</li>
        {/each}
      </ul>
      <div class="ui-actions">
        {#each Object.entries(TRIGGER_LABELS) as [trigger, label] (trigger)}
          <button
            type="button"
            class="button-secondary"
            disabled={full}
            data-testid={`automation-new-${trigger}`}
            onclick={() => start(trigger as TriggerKind)}
          >
            <Icon name="plus" size={14} /> {label}
          </button>
        {/each}
      </div>
    {/if}

    {#if draft !== null}
      <form class="editor" onsubmit={save} data-testid="automation-editor">
        <label class="ui-form-label">
          Nom
          <input class="ui-field" type="text" maxlength="100" bind:value={draft.name} data-testid="automation-name" />
        </label>
        <p class="ui-hint">Déclencheur : {TRIGGER_LABELS[draft.trigger]}</p>
        {#if held}
          <p class="ui-hint" data-testid="automation-unseen">
            Cette automatisation utilise un salon hors de votre vue : son déclencheur et ses actions restent tels quels. Vous pouvez changer
            son nom, son délai et son état, ou la supprimer.
          </p>
        {:else if draft.trigger === "slash_command"}
          <label class="ui-form-label">
            Commande (sans le /)
            <input class="ui-field" type="text" maxlength="32" bind:value={draft.commandName} data-testid="automation-command" />
          </label>
          <label class="ui-form-label">
            Description dans l'autocomplétion
            <input class="ui-field" type="text" maxlength="100" bind:value={draft.commandDescription} data-testid="automation-command-description" />
          </label>
        {:else if draft.trigger === "keyword_match"}
          <label class="ui-form-label">
            Mots-clés ou expressions (un par ligne, * pour un préfixe ou un suffixe)
            <textarea class="ui-field" rows="3" bind:value={draft.keywords} data-testid="automation-keywords"></textarea>
          </label>
          <label class="ui-form-label">
            Salon surveillé
            <RcordSelect
              testid="automation-keyword-channel"
              value={draft.keywordChannel}
              options={[{ value: "", label: "Tous les salons" }, ...channelChoices]}
              onchange={(value: string) => draft !== null && (draft.keywordChannel = value)}
            />
          </label>
        {:else if draft.trigger === "reaction_add"}
          <label class="ui-form-label">
            Salon du message
            <RcordSelect
              testid="automation-reaction-channel"
              value={draft.reactionChannel}
              options={channelChoices}
              onchange={(value: string) => draft !== null && (draft.reactionChannel = value)}
            />
          </label>
          <label class="ui-form-label">
            Lien ou identifiant du message
            <input class="ui-field" type="text" bind:value={draft.reactionMessage} data-testid="automation-reaction-message" />
          </label>
          <label class="ui-form-label">
            Emoji
            <input class="ui-field emoji" type="text" maxlength="64" bind:value={draft.emoji} data-testid="automation-reaction-emoji" />
          </label>
          <RcordSwitch label="Retirer le rôle quand la réaction est retirée" bind:checked={draft.removeOnUnreact} />
        {:else}
          <p class="ui-hint">Se déclenche pour chaque personne qui rejoint le serveur (jamais pour un robot).</p>
        {/if}
        <label class="ui-form-label">
          Délai entre deux déclenchements (secondes{draft.trigger === "keyword_match" ? ", par règle" : ", par membre"})
          <input class="ui-field" type="number" min="0" max="86400" bind:value={draft.cooldown} data-testid="automation-cooldown" />
        </label>
        {#if !held}
        <fieldset class="actions">
          <legend class="ui-form-label">Actions, dans l'ordre</legend>
          {#each draft.actions as action, index (index)}
            <div class="action" data-testid="automation-action">
              <div class="action-head">
                <div class="kind">
                  <RcordSelect
                    testid={`automation-action-type-${index}`}
                    label={`Type de l'action ${index + 1}`}
                    value={action.type}
                    options={ALLOWED_ACTIONS[draft.trigger].map((kind) => ({ value: kind, label: ACTION_LABELS[kind] }))}
                    onchange={(value: ActionKind) => retype(index, value)}
                  />
                </div>
                <button type="button" class="icon-button small" title="Retirer l'action" aria-label="Retirer l'action" onclick={() => dropAction(index)}>
                  <Icon name="close" size={14} />
                </button>
              </div>
              {#if action.type === "assign_role" || action.type === "remove_role"}
                {#if roleChoices.length === 0}
                  <p class="ui-hint">Aucun rôle sous le vôtre : créez-en un dans Rôles.</p>
                {:else}
                  <RcordSelect
                    testid={`automation-action-role-${index}`}
                    label={`Rôle de l'action ${index + 1}`}
                    value={action.roleId}
                    placeholder="Choisir un rôle…"
                    options={roleChoices}
                    onchange={(value: string) => (action.roleId = value)}
                  />
                {/if}
              {:else}
                {#if action.type === "send_message" || action.type === "send_embed"}
                  <RcordSelect
                    testid={`automation-action-channel-${index}`}
                    label={`Salon de l'action ${index + 1}`}
                    value={action.channelId}
                    options={draft.trigger === "member_join" ? channelChoices : [{ value: "", label: "Salon du déclenchement" }, ...channelChoices]}
                    placeholder="Choisir un salon…"
                    onchange={(value: string) => (action.channelId = value)}
                  />
                {/if}
                {#if action.type === "send_embed"}
                  <input use:formatField={{ inline: true }} class="ui-field" type="text" maxlength="256" placeholder="Titre de l'embed" aria-label={`Titre de l'embed de l'action ${index + 1}`} bind:value={action.title} data-testid={`automation-action-title-${index}`} />
                  <textarea use:formatField class="ui-field" rows="3" maxlength="2000" placeholder="Description" aria-label={`Description de l'embed de l'action ${index + 1}`} bind:value={action.description} data-testid={`automation-action-description-${index}`}></textarea>
                  <label class="color">Couleur <input type="color" bind:value={action.color} /></label>
                  {#if action.title.trim() !== ""}
                    <p class="preview" data-testid={`automation-preview-${index}`}>{previewText(action.title, sample)}</p>
                  {/if}
                {:else}
                  <textarea use:formatField class="ui-field" rows="3" maxlength="2000" placeholder="Texte du message" aria-label={`Texte du message de l'action ${index + 1}`} bind:value={action.content} data-testid={`automation-action-content-${index}`}></textarea>
                  {#if action.content.trim() !== ""}
                    <p class="preview" data-testid={`automation-preview-${index}`}>{previewText(action.content, sample)}</p>
                  {/if}
                {/if}
              {/if}
            </div>
          {/each}
          {#if draft.actions.length < ACTIONS_MAX}
            <RcordSelect
              testid="automation-add-action"
              label="Ajouter une action"
              value=""
              placeholder="Ajouter une action…"
              options={ALLOWED_ACTIONS[draft.trigger].map((kind) => ({ value: kind, label: ACTION_LABELS[kind] }))}
              onchange={(value: string) => addAction(value as ActionKind)}
            />
          {/if}
        </fieldset>
        <p class="ui-hint variables">
          Variables :
          {#each VARIABLES as variable (variable.token)}
            <code title={variable.label}>{variable.token}</code>
          {/each}
          · les messages générés par une automatisation ou un robot ne déclenchent jamais de mot-clé.
        </p>
        {/if}
        <RcordSwitch label="Activée" bind:checked={draft.enabled} />
        {#if issue !== null}
          <p class="ui-alert danger" role="alert" data-testid="automation-editor-error">{issue}</p>
        {/if}
        <div class="ui-actions">
          <button type="button" class="button-quiet" onclick={() => (draft = null)}>Annuler</button>
          <button type="submit" class="button-primary" disabled={busy} data-testid="automation-save">
            {editing === null ? "Créer l'automatisation" : "Enregistrer"}
          </button>
        </div>
      </form>
    {/if}
  </fieldset>

  <fieldset class="ui-section">
    <legend>Automatismes intégrés</legend>
    <ul class="list">
      <li class="ui-row">
        <span class="grow"><strong>Mode lent</strong><span class="ui-hint">appliqué par le serveur à chaque envoi</span></span>
        <span class="ui-badge">{slowed.length} salon{slowed.length > 1 ? "s" : ""}</span>
      </li>
      {#each slowed as channel (channel.id)}
        <li class="ui-row nested"><span class="grow"># {channel.name}</span><span class="ui-hint">{formatSlowmode(channel.slowmode_secs ?? 0)}</span></li>
      {/each}
      <li class="ui-row">
        <span class="grow"><strong>Limite de participants vocaux</strong><span class="ui-hint">refus automatique au-delà</span></span>
        <span class="ui-badge">{limited.length} salon{limited.length > 1 ? "s" : ""}</span>
      </li>
      <li class="ui-row">
        <span class="grow"><strong>Événements programmés</strong><span class="ui-hint">annoncés aux membres, puis purgés par le serveur une fois finis</span></span>
        <span class="ui-badge" data-testid="automations-events">{upcoming.length}</span>
      </li>
      {#each upcoming as event (event.id)}
        <li class="ui-row nested"><span class="grow">{event.name}</span><span class="ui-hint">{formatDate(event.starts_at)}</span></li>
      {/each}
      <li class="ui-row">
        <span class="grow"><strong>Messages éphémères et rappels</strong><span class="ui-hint">supprimés et déclenchés par le serveur, message par message</span></span>
      </li>
    </ul>
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .templates {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 10px;
  }
  .template {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background: var(--rcord-surface-raised, transparent);
    color: var(--rcord-text-strong);
    text-align: left;
    cursor: pointer;
  }
  .template:hover:not(:disabled) {
    border-color: var(--rcord-accent, var(--accent));
  }
  .template:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .nested {
    margin-left: 18px;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--rcord-text-strong);
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 12px;
    padding: 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .action {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    border-left: 3px solid var(--rcord-accent, var(--accent));
    border-radius: var(--radius-sm, 6px);
    background: var(--rcord-surface-sunken, transparent);
  }
  .action-head {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .kind {
    flex: 1;
    min-width: 0;
  }
  .preview {
    margin: 0;
    padding: 6px 8px;
    border-radius: var(--radius-sm, 6px);
    background: var(--rcord-surface-raised, transparent);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    white-space: pre-wrap;
  }
  .preview::before {
    content: "Aperçu : ";
    font-weight: 600;
  }
  .emoji {
    max-width: 120px;
  }
  .color {
    display: inline-flex;
    gap: 8px;
    align-items: center;
    font-size: 0.875rem;
  }
  .variables code {
    margin: 0 2px;
    font-family: var(--rcord-font-mono, monospace);
  }
</style>
