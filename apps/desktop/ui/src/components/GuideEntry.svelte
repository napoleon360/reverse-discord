<script lang="ts">
  import { onMount } from "svelte";
  import { waitingApplications } from "../lib/admission";
  import type { Id } from "../lib/api";
  import { guideOpen, loadGuide, memberGuide, progressLabel, shownTasks } from "../lib/guide";
  import { onDispatch } from "../lib/panels";
  import { KICK_MEMBERS, MANAGE_GUILD, grantsAny } from "../lib/permissions";
  import { app, guildPermissions } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { onnavigate?: () => void; onsettings?: (section: "overview" | "profile" | "applications") => void };

  let { onnavigate, onsettings }: Props = $props();

  const RETRY_MS = 1_500;

  let failure = $state<string | null>(null);
  let waiting = $state(0);

  const guildId = $derived($app.activeGuildId);
  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);
  const guide = $derived($memberGuide !== null && $memberGuide.guild_id === guildId && $memberGuide.enabled ? $memberGuide : null);
  const known = $derived(new Set($app.channels.map((channel) => channel.id)));
  const tasks = $derived(guide === null ? [] : shownTasks(guide.tasks, known));
  const channelId = $derived($app.activeChannelId);
  const reviewer = $derived(guildId !== null && grantsAny(guildPermissions($app), KICK_MEMBERS | MANAGE_GUILD));

  async function count(wanted: Id): Promise<void> {
    const found = await waitingApplications(wanted);
    if (wanted === $app.activeGuildId) {
      waiting = found.ok ? found.value.pending : 0;
    }
  }

  $effect(() => {
    const wanted = guildId;
    waiting = 0;
    if (wanted !== null && reviewer) {
      void count(wanted);
    }
  });

  async function refresh(wanted: Id): Promise<void> {
    const loaded = await loadGuide(wanted);
    if (wanted !== $app.activeGuildId) {
      return;
    }
    if (loaded.ok) {
      failure = null;
      memberGuide.set(loaded.value);
      if (!loaded.value.enabled) {
        guideOpen.set(false);
      }
    } else {
      failure = loaded.error;
    }
  }

  $effect(() => {
    const wanted = guildId;
    memberGuide.set(null);
    guideOpen.set(false);
    failure = null;
    if (wanted !== null) {
      void refresh(wanted);
    }
  });

  $effect(() => {
    if (channelId !== null) {
      guideOpen.set(false);
    }
  });

  $effect(() => {
    if ($guideOpen) {
      onnavigate?.();
    }
  });

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const stop = onDispatch((event, payload) => {
      if (event === "GUILD_APPLICATIONS_UPDATE" && payload.guild_id === $app.activeGuildId) {
        waiting = Number(payload.pending);
        return;
      }
      const mine =
        (event === "GUILD_GUIDE_UPDATE" || event === "MEMBER_GUIDE_UPDATE") && payload.guild_id === $app.activeGuildId;
      if ((!mine && event !== "READY" && event !== "RESUMED") || timer !== null) {
        return;
      }
      timer = setTimeout(
        () => {
          timer = null;
          if ($app.activeGuildId !== null) {
            void refresh($app.activeGuildId);
            if (reviewer && !mine) {
              void count($app.activeGuildId);
            }
          }
        },
        mine ? 0 : RETRY_MS,
      );
    });
    return () => {
      stop();
      if (timer !== null) {
        clearTimeout(timer);
      }
      memberGuide.set(null);
      guideOpen.set(false);
    };
  });

  function onClick(event: MouseEvent): void {
    if ($guideOpen && event.target instanceof Element && event.target.closest('[data-testid="channel-row"] .channel') !== null) {
      guideOpen.set(false);
    }
  }

</script>

<svelte:document onclick={onClick} />

{#if guide !== null && !guide.hidden}
  <button
    type="button"
    class="entry"
    class:active={$guideOpen}
    aria-current={$guideOpen ? "page" : undefined}
    data-testid="guide-entry"
    onclick={() => guideOpen.set(true)}
  >
    <Icon name="graduation" size={18} />
    <span class="name">Guide du serveur</span>
    {#if tasks.length > 0 && !guide.finished}
      <span class="count" aria-hidden="true">{tasks.filter((task) => task.done).length}/{tasks.length}</span>
      <span class="sr-only">, {progressLabel(tasks)}</span>
    {/if}
  </button>
{/if}

{#if reviewer && waiting > 0}
  <button type="button" class="entry" data-testid="applications-entry" onclick={() => onsettings?.("applications")}>
    <Icon name="user-plus" size={18} />
    <span class="name">Candidatures</span>
    <span class="count" aria-hidden="true">{waiting}</span>
    <span class="sr-only">, {waiting} en attente</span>
  </button>
{/if}

{#if $guideOpen && guide !== null && guild !== null}
  {#await import("./ServerGuideView.svelte") then loaded}
    <loaded.default
      {guide}
      guildName={guild.name}
      {failure}
      covering
      onclose={() => guideOpen.set(false)}
      onretry={() => void refresh(guide.guild_id)}
      {onsettings}
    />
  {:catch}
    <p class="ui-alert danger" role="alert">Le guide n'a pas pu être chargé : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

<style>
  .entry {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    min-height: 2.125rem;
    margin-top: 4px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    font: inherit;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .entry:hover {
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .entry.active {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  @media (max-width: 767px) {
    .entry {
      min-height: 44px;
    }
  }
</style>
