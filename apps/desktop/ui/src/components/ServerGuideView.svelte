<script lang="ts">
  import { tick } from "svelte";
  import { personName } from "../lib/admissionModel";
  import type { Id } from "../lib/api";
  import { cover } from "../lib/cover";
  import { accentColor, avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { guideOpen, hideGuide, memberGuide, progressLabel, shownTasks } from "../lib/guide";
  import type { MemberGuide, MemberGuideTask } from "../lib/guide";
  import { onboardingPanel } from "../lib/panels";
  import { app, selectChannel } from "../lib/store";
  import { gated } from "../lib/safety";
  import Icon from "./Icon.svelte";

  type Props = {
    guide: MemberGuide;
    guildName: string;
    failure?: string | null;
    preview?: boolean;
    covering?: boolean;
    onclose?: () => void;
    onretry?: () => void;
    onsettings?: (section: "overview" | "profile" | "applications") => void;
  };

  let { guide, guildName, failure = null, preview = false, covering = false, onclose, onretry, onsettings }: Props = $props();

  const uid = $props.id();

  let pageId = $state<Id | null>(null);
  let rulesOpen = $state(false);
  let busy = $state(false);
  let refused = $state<string | null>(null);
  let title = $state<HTMLHeadingElement | null>(null);

  const channels = $derived(new Map($app.channels.map((channel) => [channel.id, channel])));
  const tasks = $derived(shownTasks(guide.tasks, new Set(channels.keys())));
  const pages = $derived(guide.resources.filter((page) => channels.has(page.channel_id)));
  const keyChannels = $derived(guide.key_channel_ids.flatMap((id) => channels.get(id) ?? []));
  const page = $derived(pages.find((entry) => entry.channel_id === pageId) ?? null);
  const closed = $derived(page !== null && (page.closed === true || gated(channels.get(page.channel_id), $app.safety)));
  const done = $derived(tasks.filter((task) => task.done).length);
  const signature = $derived(guide.author === undefined ? "L'équipe du serveur" : personName(guide.author));
  const portrait = $derived(avatarPicture(guide.author?.avatar_url, { motion: $motion }));

  $effect(() => {
    if (covering) {
      title?.focus();
    }
  });

  function actionLabel(task: MemberGuideTask): string {
    if (task.kind === "accept_rules") {
      return "Lire le règlement";
    }
    if (task.kind === "choose_role") {
      return "Salons et rôles";
    }
    if (task.kind === "complete_profile") {
      return "Ouvrir mon profil";
    }
    const channel = task.channel_id === undefined ? undefined : channels.get(task.channel_id);
    return channel === undefined ? "Ouvrir" : `Ouvrir #${channel.name}`;
  }

  async function go(channelId: Id): Promise<void> {
    if (preview) {
      return;
    }
    guideOpen.set(false);
    await selectChannel(channelId);
  }

  async function act(task: MemberGuideTask): Promise<void> {
    if (preview) {
      return;
    }
    if (task.kind === "accept_rules") {
      rulesOpen = true;
    } else if (task.kind === "choose_role") {
      onboardingPanel.set({ guildId: guide.guild_id, mode: "browse" });
    } else if (task.kind === "complete_profile") {
      onsettings?.("profile");
    } else if (task.channel_id !== undefined) {
      await go(task.channel_id);
    }
  }

  async function show(channelId: Id | null): Promise<void> {
    pageId = channelId;
    await tick();
    title?.focus();
  }

  async function hide(hidden: boolean): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const saved = await hideGuide(guide.guild_id, hidden);
    busy = false;
    if (saved.ok) {
      refused = null;
      memberGuide.set(saved.value);
      if (hidden) {
        guideOpen.set(false);
      }
    } else {
      refused = saved.error;
    }
  }
</script>

<section
  class="guide"
  class:covering
  aria-labelledby={`${uid}-title`}
  data-testid={preview ? "guide-preview" : "guide-view"}
  use:cover={covering ? ".stage.guild > .chat" : null}
>
  <header>
    {#if page !== null}
      <button type="button" class="icon-button" title="Retour au guide" aria-label="Retour au guide" data-testid="guide-back" onclick={() => void show(null)}>
        <Icon name="chevron-left" size={18} />
      </button>
    {:else}
      <Icon name="graduation" size={20} />
    {/if}
    <h2 id={`${uid}-title`} tabindex="-1" bind:this={title}>{page === null ? "Guide du serveur" : page.title}</h2>
    {#if onclose}
      <button type="button" class="icon-button" title="Fermer le guide" aria-label="Fermer le guide" data-testid="guide-close" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    {/if}
  </header>

  <div class="scroll">
    <div class="column">
      {#if failure}
        <p class="ui-alert warning" role="alert">{failure}</p>
        <div class="ui-actions">
          <button type="button" class="button-quiet" onclick={onretry}>Réessayer</button>
        </div>
      {/if}
      {#if page !== null}
        {#if page.description && !closed}
          <p class="ui-hint">{page.description}</p>
        {/if}
        {#if closed}
          <p class="ui-alert warning" role="status">
            Ce salon est réservé aux adultes : ouvrez-le pour confirmer votre âge avant de lire son contenu.
          </p>
          <div class="ui-actions">
            <button type="button" class="button-primary" onclick={() => void go(page.channel_id)}>Ouvrir le salon</button>
          </div>
        {:else}
          {#key page.channel_id}
            {#await import("./GuidePage.svelte")}
              <p class="ui-hint" role="status">Chargement de la page…</p>
            {:then loaded}
              <loaded.default channelId={page.channel_id} />
            {:catch}
              <p class="ui-alert danger" role="alert">Cette page n'a pas pu être chargée : reconnectez-vous puis réessayez.</p>
            {/await}
          {/key}
        {/if}
      {:else}
        <div class="welcome">
          <span class="portrait" aria-hidden="true" style:background-color={portrait === null ? accentColor(guide.author?.id ?? guide.guild_id) : undefined}>
            {#if portrait !== null}
              <img src={portrait} alt="" />
            {:else}
              {initials(signature)}
            {/if}
          </span>
          <div class="words">
            <p class="signature"><strong>{signature}</strong> vous accueille sur {guildName}</p>
            <p class="message" data-testid="guide-welcome">{guide.welcome === "" ? "Votre message de bienvenue apparaîtra ici." : guide.welcome}</p>
          </div>
        </div>

        {#if tasks.length > 0}
          <section aria-labelledby={`${uid}-tasks`}>
            <div class="heading">
              <h3 id={`${uid}-tasks`}>Pour bien commencer</h3>
              <span class="progress-label" data-testid="guide-progress">{progressLabel(tasks)}</span>
            </div>
            <progress value={done} max={tasks.length} aria-label="Progression du guide"></progress>
            <ul>
              {#each tasks as task (task.id)}
                <li data-testid="guide-task" data-kind={task.kind} data-done={task.done ? "true" : "false"}>
                  <span class="mark" class:done={task.done} aria-hidden="true">
                    {#if task.done}<Icon name="check" size={14} />{/if}
                  </span>
                  <span class="task-title">{task.title}<span class="sr-only">{task.done ? " : terminée" : " : à faire"}</span></span>
                  {#if !task.done}
                    <button type="button" class="button-quiet ui-compact" disabled={preview} onclick={() => void act(task)}>
                      {actionLabel(task)}
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/if}

        {#if pages.length > 0}
          <section aria-labelledby={`${uid}-pages`}>
            <h3 id={`${uid}-pages`}>Pages à lire</h3>
            <ul>
              {#each pages as entry (entry.channel_id)}
                <li>
                  <button type="button" class="link" disabled={preview} data-testid="guide-resource" onclick={() => void show(entry.channel_id)}>
                    <Icon name="file" size={18} />
                    <span class="stack">
                      <strong>{entry.title}</strong>
                      {#if entry.description}<small>{entry.description}</small>{/if}
                    </span>
                    <Icon name="chevron-right" size={16} />
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/if}

        {#if keyChannels.length > 0}
          <section aria-labelledby={`${uid}-channels`}>
            <h3 id={`${uid}-channels`}>Salons à connaître</h3>
            <div class="chips">
              {#each keyChannels as channel (channel.id)}
                <button type="button" class="button-secondary ui-compact" disabled={preview} data-testid="guide-channel" onclick={() => void go(channel.id)}>
                  #{channel.name}
                </button>
              {/each}
            </div>
          </section>
        {/if}

        {#if refused}
          <p class="ui-alert danger" role="alert">{refused}</p>
        {/if}
        {#if guide.finished && !preview}
          <div class="finished" role="status">
            <span>{guide.hidden ? "Le guide est masqué : il reste accessible depuis le menu du serveur." : "Vous avez terminé le guide."}</span>
            <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="guide-hide" onclick={() => void hide(!guide.hidden)}>
              {guide.hidden ? "Remettre dans la liste des salons" : "Masquer le guide"}
            </button>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</section>

{#if rulesOpen}
  {#await import("./ScreeningModal.svelte") then loaded}
    <loaded.default guildId={guide.guild_id} onclose={() => (rulesOpen = false)} />
  {:catch}
    <p class="ui-alert danger" role="alert">Le règlement n'a pas pu être chargé : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

<style>
  .guide {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background-color: var(--bg-primary);
  }
  .guide.covering {
    position: absolute;
    inset: 0;
    z-index: 6;
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    min-height: var(--rcord-header-height);
    padding: 0 12px 0 16px;
    border-bottom: 1px solid var(--border-subtle);
    color: var(--text-muted);
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 1rem;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h2:focus {
    outline: none;
  }
  h3 {
    margin: 0 0 8px;
    color: var(--text-strong);
    font-size: 0.9375rem;
    font-weight: 700;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 720px;
    padding: 20px 16px 32px;
  }
  .welcome {
    display: flex;
    gap: 12px;
    padding: 12px 16px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .portrait {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-weight: 700;
  }
  .portrait img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .words {
    min-width: 0;
  }
  .words p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .signature {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .signature strong {
    color: var(--text-strong);
  }
  .words .message {
    margin-top: 4px;
    color: var(--text-normal);
    line-height: 1.5;
    white-space: pre-wrap;
  }
  .heading {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .progress-label {
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  progress {
    appearance: none;
    width: 100%;
    height: 6px;
    margin: 0 0 8px;
    border: 0;
    border-radius: 3px;
    background: var(--bg-selected);
    overflow: hidden;
  }
  progress::-webkit-progress-bar {
    background: transparent;
  }
  progress::-webkit-progress-value {
    background: var(--accent);
  }
  progress::-moz-progress-bar {
    background: var(--accent);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li[data-kind] {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: 2.75rem;
    padding: 6px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border: 2px solid var(--text-faint);
    border-radius: 50%;
  }
  .mark.done {
    border-color: var(--accent);
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  .task-title {
    flex: 1 1 10rem;
    min-width: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .link {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-width: 0;
    min-height: 2.75rem;
    padding: 6px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .link:hover:not(:disabled) {
    background-color: var(--bg-hover);
  }
  .link:disabled {
    cursor: default;
  }
  .stack {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .stack small {
    color: var(--text-muted);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chips button {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .finished {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  @media (max-width: 767px) {
    .column {
      padding-bottom: calc(var(--dock-space, 0px) + 32px);
    }
    .chips button,
    .finished button,
    li[data-kind] button,
    header .icon-button {
      min-height: 44px;
    }
  }
</style>
