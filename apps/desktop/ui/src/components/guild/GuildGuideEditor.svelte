<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { moved } from "../../lib/admissionModel";
  import type { PublicPerson } from "../../lib/admissionModel";
  import type { Id } from "../../lib/api";
  import { displayName } from "../../lib/format";
  import {
    DESCRIPTION_MAX,
    DOUBTS,
    GUIDE_CHANGED,
    RESOURCES_MAX,
    TASKS_MAX,
    TASKS_MIN,
    TASK_KINDS,
    TITLE_MAX,
    WELCOME_MAX,
    freshTaskId,
    guideConfig,
    guideIssue,
    needsChannel,
    previewOf,
    saveGuide,
  } from "../../lib/guide";
  import type { GuideDoubtReason, GuideDraft, GuideTask, GuideTaskKind, GuildGuide } from "../../lib/guide";
  import { ADMINISTRATOR, KICK_MEMBERS, MANAGE_GUILD } from "../../lib/permissions";
  import { keepSettingsDraft, takeSettingsDraft } from "../../lib/settingsDrafts";
  import { memberPermissions } from "../../lib/sharedActions";
  import { app } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ServerGuideView from "../ServerGuideView.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  const TEAM = ADMINISTRATOR | MANAGE_GUILD | KICK_MEMBERS;

  let loaded = $state(false);
  let enabled = $state(false);
  let welcome = $state("");
  let authorId = $state<Id | null>(null);
  let signed = $state<PublicPerson | undefined>(undefined);
  let tasks = $state<GuideTask[]>([]);
  let resources = $state<{ channel_id: Id; title: string; description: string; kept?: number }[]>([]);
  let doubted = $state<{ task: GuideTask; reason: GuideDoubtReason }[]>([]);
  let stored = $state<Id[]>([]);
  let updatedAt = $state(0);
  let busy = $state(false);
  let preview = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);
  const channels = $derived($app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"));
  const known = $derived(new Set([...channels.map((channel) => channel.id), ...stored]));
  const draft = $derived<GuideDraft>({ enabled, welcome, author_id: authorId, tasks, resources, updated_at: updatedAt });
  const issue = $derived(guideIssue(draft, known));
  const team = $derived(
    $app.members
      .filter((member) => member.bot !== true && (memberPermissions($app, member.id) & TEAM) !== 0)
      .map((member) => ({ value: member.id as Id | null, label: displayName(member) })),
  );
  const signers = $derived(
    authorId !== null && !team.some((entry) => entry.value === authorId) && signed !== undefined
      ? [...team, { value: authorId, label: signed.display_name ?? signed.username }]
      : team,
  );
  const signer = $derived.by((): PublicPerson | undefined => {
    const wanted = authorId ?? $app.user?.id;
    const member = $app.members.find((entry) => entry.id === wanted);
    return member === undefined
      ? signed
      : { id: member.id, username: member.username, display_name: member.display_name, avatar_url: member.avatar_url };
  });

  function doubtOf(task: GuideTask): string | null {
    const found = doubted.find(
      (entry) => entry.task.id === task.id && entry.task.kind === task.kind && entry.task.channel_id === task.channel_id,
    );
    return found === undefined ? null : DOUBTS[found.reason];
  }

  function channelOptions(current: Id | undefined): { value: Id; label: string }[] {
    const listed = channels.map((channel) => ({ value: channel.id, label: `#${channel.name}` }));
    return current === undefined || current === "" || channels.some((channel) => channel.id === current)
      ? listed
      : [...listed, { value: current, label: "Salon supprimé ou caché" }];
  }

  function adopt(config: GuildGuide): void {
    updatedAt = config.updated_at ?? 0;
    enabled = config.enabled;
    welcome = config.welcome;
    signed = config.author;
    authorId = config.author?.id ?? $app.user?.id ?? null;
    tasks = config.tasks.map((task) => ({ ...task }));
    resources = config.resources.map((page) => ({ ...page, description: page.description ?? "" }));
    doubted = (config.doubts ?? []).flatMap((doubt) => {
      const task = config.tasks.find((entry) => entry.id === doubt.task_id);
      return task === undefined ? [] : [{ task: { ...task }, reason: doubt.reason }];
    });
    stored = [
      ...config.tasks.flatMap((task) => (task.channel_id === undefined ? [] : [task.channel_id])),
      ...config.resources.map((page) => page.channel_id),
    ];
  }

  let opened: GuideDraft | null = null;

  onDestroy(() => {
    if (opened !== null) {
      keepSettingsDraft(`guide:${guildId}`, opened, $state.snapshot(draft));
    }
  });

  async function load(): Promise<void> {
    failure = null;
    const config = await guideConfig(guildId);
    if (config.ok) {
      adopt(config.value);
      opened = $state.snapshot(draft) as GuideDraft;
      const back = takeSettingsDraft(`guide:${guildId}`, opened);
      if (back.draft !== null) {
        ({ enabled, welcome, author_id: authorId, tasks } = back.draft);
        resources = back.draft.resources.map((page) => ({ ...page, description: page.description ?? "" }));
      }
      notice = back.notice;
      loaded = true;
    } else {
      failure = config.error;
    }
  }

  onMount(() => {
    void load();
  });

  function addTask(): void {
    if (tasks.length < TASKS_MAX) {
      const used = new Set(tasks.map((task) => task.kind));
      const next = TASK_KINDS.find((entry) => !used.has(entry.kind)) ?? TASK_KINDS[1];
      tasks = [...tasks, { id: freshTaskId(tasks), title: next.title, kind: next.kind }];
    }
  }

  function chooseKind(task: GuideTask, kind: GuideTaskKind): void {
    const before = TASK_KINDS.find((entry) => entry.kind === task.kind);
    if (task.title.trim() === "" || task.title === before?.title) {
      task.title = TASK_KINDS.find((entry) => entry.kind === kind)?.title ?? task.title;
    }
    task.kind = kind;
    if (!needsChannel(kind)) {
      task.channel_id = undefined;
    }
  }

  function addPage(): void {
    const free = channels.find((channel) => !resources.some((page) => page.channel_id === channel.id));
    if (resources.length < RESOURCES_MAX && free !== undefined) {
      resources = [...resources, { channel_id: free.id, title: free.name.slice(0, TITLE_MAX), description: "" }];
    }
  }

  function choosePage(page: { channel_id: Id; title: string }, id: Id): void {
    const nameOf = (wanted: Id): string | undefined =>
      channels.find((channel) => channel.id === wanted)?.name.slice(0, TITLE_MAX);
    if (page.title.trim() === "" || page.title === nameOf(page.channel_id)) {
      page.title = nameOf(id) ?? page.title;
    }
    page.channel_id = id;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || issue !== null) {
      return;
    }
    busy = true;
    notice = null;
    const saved = await saveGuide(guildId, draft);
    busy = false;
    if (saved.ok) {
      failure = null;
      adopt(saved.value);
      opened = $state.snapshot(draft) as GuideDraft;
      notice = saved.value.enabled
        ? "Guide enregistré : il apparaît en haut de la liste des salons."
        : "Guide enregistré, désactivé pour l'instant.";
    } else {
      failure = saved.error;
    }
  }
</script>

{#if !loaded}
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
    <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button></div>
  {:else}
    <p class="ui-hint" role="status">Chargement…</p>
  {/if}
{:else}
  <form class="pane" data-testid="guild-guide-editor" onsubmit={(event) => void save(event)}>
    <fieldset class="ui-section first">
      <legend>Guide du serveur</legend>
      <RcordSwitch
        bind:checked={enabled}
        label="Afficher le guide en haut de la liste des salons"
        hint="Il complète l'accueil : l'accueil fait choisir des rôles et des salons, le guide aide à faire ses premiers pas."
        testid="guide-enabled"
      />
    </fieldset>

    <fieldset class="ui-section">
      <legend>Mot de bienvenue</legend>
      <label class="ui-form-label">
        Message
        <textarea class="ui-field" rows="4" maxlength={WELCOME_MAX} bind:value={welcome} data-testid="guide-welcome-field"></textarea>
      </label>
      <div class="ui-form-label">
        <span id="guide-signer">Signé par</span>
        <RcordSelect bind:value={authorId} options={signers} labelledby="guide-signer" testid="guide-signer" />
      </div>
    </fieldset>

    <fieldset class="ui-section">
      <legend>Premières étapes ({tasks.length}/{TASKS_MAX})</legend>
      <p class="ui-hint">
        De {TASKS_MIN} à {TASKS_MAX} étapes. Chacune se coche toute seule dès qu'elle est faite, et le reste.
      </p>
      {#each tasks as task, index (task.id)}
        <div class="card" data-testid="guide-task-editor">
          <div class="line">
            {#if task.hidden === true}
              <p class="ui-hint grow" data-testid="guide-task-kept">
                Étape {index + 1} : elle concerne un salon que vous ne voyez pas. Elle est gardée telle quelle.
              </p>
            {:else}
              <label class="ui-form-label grow">
                Étape {index + 1}
                <input class="ui-field" type="text" maxlength={TITLE_MAX} bind:value={task.title} />
              </label>
            {/if}
            <button type="button" class="icon-button" title="Monter" aria-label={`Monter l'étape ${index + 1}`} disabled={index === 0} onclick={() => (tasks = moved(tasks, index, -1))}>
              <Icon name="arrow-up" size={16} />
            </button>
            <button type="button" class="icon-button" title="Retirer" aria-label={`Retirer l'étape ${index + 1}`} onclick={() => (tasks = tasks.filter((entry) => entry.id !== task.id))}>
              <Icon name="trash" size={16} />
            </button>
          </div>
          {#if task.hidden !== true}
            <RcordSelect
              value={task.kind}
              options={TASK_KINDS.map((entry) => ({ value: entry.kind, label: entry.label }))}
              label={`Action de l'étape ${index + 1}`}
              testid="guide-task-kind"
              onchange={(kind) => chooseKind(task, kind)}
            />
            {#if needsChannel(task.kind)}
              <RcordSelect
                value={task.channel_id ?? ""}
                options={channelOptions(task.channel_id)}
                label={`Salon de l'étape ${index + 1}`}
                placeholder="Choisir un salon…"
                testid="guide-task-channel"
                onchange={(id) => (task.channel_id = id)}
              />
            {/if}
            {@const doubt = doubtOf(task)}
            {#if doubt !== null}
              <p class="ui-alert warning" role="status" data-testid="guide-task-doubt">{doubt}</p>
            {/if}
          {/if}
        </div>
      {:else}
        <p class="ui-empty">Aucune étape pour l'instant.</p>
      {/each}
      <button type="button" class="button-secondary add" disabled={tasks.length >= TASKS_MAX} data-testid="guide-task-add" onclick={addTask}>Ajouter une étape</button>
    </fieldset>

    <fieldset class="ui-section">
      <legend>Pages à lire ({resources.length}/{RESOURCES_MAX})</legend>
      <p class="ui-hint">Des salons montrés comme des pages, sans pouvoir y écrire depuis le guide. Chacun ne voit que les salons qui lui sont ouverts.</p>
      {#each resources as page, index (page)}
        <div class="card" data-testid="guide-page-editor">
          <div class="line">
            {#if page.kept !== undefined}
              <p class="ui-hint grow" data-testid="guide-page-kept">
                Page {index + 1} : elle montre un salon que vous ne voyez pas. Elle est gardée telle quelle.
              </p>
            {:else}
              <label class="ui-form-label grow">
                Page {index + 1}
                <input class="ui-field" type="text" maxlength={TITLE_MAX} bind:value={page.title} />
              </label>
            {/if}
            <button type="button" class="icon-button" title="Monter" aria-label={`Monter la page ${index + 1}`} disabled={index === 0} onclick={() => (resources = moved(resources, index, -1))}>
              <Icon name="arrow-up" size={16} />
            </button>
            <button type="button" class="icon-button" title="Retirer" aria-label={`Retirer la page ${index + 1}`} onclick={() => (resources = resources.filter((_, at) => at !== index))}>
              <Icon name="trash" size={16} />
            </button>
          </div>
          {#if page.kept === undefined}
            <RcordSelect
              value={page.channel_id}
              options={channelOptions(page.channel_id).filter((option) => option.value === page.channel_id || !resources.some((entry) => entry.channel_id === option.value))}
              label={`Salon de la page ${index + 1}`}
              testid="guide-page-channel"
              onchange={(id) => choosePage(page, id)}
            />
            <label class="ui-form-label">
              Description (facultative)
              <input class="ui-field" type="text" maxlength={DESCRIPTION_MAX} bind:value={page.description} />
            </label>
          {/if}
        </div>
      {:else}
        <p class="ui-empty">Aucune page.</p>
      {/each}
      <button
        type="button"
        class="button-secondary add"
        disabled={resources.length >= RESOURCES_MAX || channels.every((channel) => resources.some((page) => page.channel_id === channel.id))}
        data-testid="guide-page-add"
        onclick={addPage}
      >
        Ajouter une page
      </button>
    </fieldset>

    {#if issue}
      <p class="ui-hint" role="status" data-testid="guide-issue">{issue}</p>
    {/if}
    {#if failure}
      <p class="ui-alert danger" role="alert" data-testid="guide-error">{failure}</p>
      {#if failure === GUIDE_CHANGED}
        <div class="ui-actions">
          <button type="button" class="button-secondary" data-testid="guide-reread" onclick={() => void load()}>Relire le guide</button>
        </div>
      {/if}
    {:else if notice}
      <p class="ui-alert success" role="status" data-testid="guide-saved">{notice}</p>
    {/if}
    <div class="ui-actions">
      <button type="button" class="button-quiet" aria-pressed={preview} data-testid="guide-preview-toggle" onclick={() => (preview = !preview)}>
        {preview ? "Fermer l'aperçu" : "Aperçu"}
      </button>
      <button type="submit" class="button-primary" disabled={busy || issue !== null} data-testid="guide-save">
        {busy ? "Enregistrement…" : "Enregistrer le guide"}
      </button>
    </div>
  </form>
  {#if preview}
    <p class="ui-hint">Aperçu de ce que verra une personne qui vient d'arriver. Il ne montre la progression de personne.</p>
    <div class="frame">
      <ServerGuideView guide={previewOf(guildId, draft, signer)} guildName={guild?.name ?? "ce serveur"} preview />
    </div>
  {/if}
{/if}

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .line {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    min-width: 0;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .add {
    align-self: flex-start;
  }
  textarea {
    resize: vertical;
  }
  .frame {
    margin-top: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  @media (max-width: 767px) {
    .add {
      min-height: 44px;
    }
  }
</style>
