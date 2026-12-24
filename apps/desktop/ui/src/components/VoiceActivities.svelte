<script lang="ts">
  import { onMount } from "svelte";
  import { activityLauncher, channelActivities } from "../lib/activityState";
  import type { Id } from "../lib/api";
  import { onDispatch, whiteboardPanel } from "../lib/panels";
  import { MANAGE_CHANNELS, MUTE_MEMBERS, grantsAny } from "../lib/permissions";
  import { loadStage, lowerHand, moveToAudience, promoteSpeaker, raiseHand, readStage } from "../lib/stageApi";
  import type { StageState } from "../lib/stageApi";
  import { clipStatus } from "../lib/clipState";
  import { app, guildPermissions } from "../lib/store";
  import { openStage } from "../lib/stageActions";
  import { openWatch, watchPanelOpen } from "../lib/watchTogether";
  import Icon from "./Icon.svelte";

  type Props = {
    channelId: Id;
    guildId: Id | null;
    boardTitle: string;
    staged: boolean;
    replayHolders: number;
    watching: boolean;
    onlaunch: () => void;
  };

  const loadReplay = () => import("./ReplayPanel.svelte");
  const loadClips = () => import("./ClipPanel.svelte");

  let { channelId, guildId, boardTitle, staged, replayHolders, watching, onlaunch }: Props = $props();

  let view = $state<"menu" | "replay" | "clips">("menu");
  let stage = $state<StageState | null>(null);
  let busy = $state(false);
  let failure = $state<string | null>(null);

  const self = $derived($app.user?.id ?? null);
  const listed = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const moderator = $derived(
    guildId !== null && $app.activeGuildId === guildId && grantsAny(guildPermissions($app), MANAGE_CHANNELS | MUTE_MEMBERS),
  );
  const role = $derived.by((): "speaker" | "listener" | null => {
    if (stage === null || self === null) {
      return null;
    }
    if (stage.speakers.includes(self)) {
      return "speaker";
    }
    return stage.listeners.includes(self) ? "listener" : null;
  });
  const running = $derived($channelActivities[channelId] ?? []);
  const raised = $derived(stage !== null && self !== null && stage.requests.some((entry) => entry.user_id === self));

  onMount(() => {
    if (guildId !== null && (listed === null || listed.stage === true)) {
      loadStage(channelId)
        .then((loaded) => {
          stage = loaded;
        })
        .catch(() => {
          stage = null;
        });
    }
    return onDispatch((event, payload) => {
      if (event === "STAGE_STATE_UPDATE" && payload.channel_id === channelId) {
        const next = readStage(payload);
        if (next !== null) {
          stage = next;
        }
      }
    });
  });

  async function act(work: () => Promise<StageState | null>): Promise<void> {
    busy = true;
    failure = null;
    try {
      const next = await work();
      if (next !== null) {
        stage = next;
      }
    } catch (error) {
      failure = error instanceof Error ? error.message : "Action impossible pour le moment.";
    } finally {
      busy = false;
    }
  }

  function toggleWatch(): void {
    if ($watchPanelOpen) {
      watchPanelOpen.set(false);
    } else {
      openWatch();
    }
    onlaunch();
  }

  function openBoard(): void {
    whiteboardPanel.set({
      channelId,
      dmId: guildId === null ? channelId : null,
      guildId,
      title: boardTitle,
    });
    onlaunch();
  }

  function openLauncher(): void {
    activityLauncher.set({ channelId, guildId, title: boardTitle, voice: true });
    onlaunch();
  }

  function toggleScene(): void {
    openStage();
    onlaunch();
  }
</script>

{#if view === "replay"}
  {#await loadReplay() then loaded}
    {@const ReplayPanel = loaded.default}
    <ReplayPanel {channelId} onclose={() => (view = "menu")} />
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Replay indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{:else if view === "clips"}
  {#await loadClips() then loaded}
    <loaded.default onclose={() => (view = "menu")} onopen={onlaunch} />
  {:catch}
    <p class="ui-hint lazy-offline" role="status">Clips indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{:else}
  <ul class="items" aria-label="Activités du salon">
    <li>
      <button type="button" class="item" class:on={running.length > 0} aria-haspopup="dialog" data-testid="activity-launcher-open" onclick={openLauncher}>
        <span class="glyph"><Icon name="gamepad" size={18} /></span>
        <span class="text">
          <strong>Lancer une activité</strong>
          {#if running.length > 0}
            <span class="status live" data-testid="activity-running-badge">Activité en cours : {running[0]?.name}</span>
          {:else}
            <span class="status">Jeux, outils collaboratifs et applications</span>
          {/if}
        </span>
        <span class="chevron" aria-hidden="true"><Icon name="chevron-right" size={16} /></span>
      </button>
    </li>
    <li>
      <button
        type="button"
        class="item"
        class:on={$watchPanelOpen}
        aria-pressed={$watchPanelOpen}
        data-testid="watch-toggle"
        onclick={toggleWatch}
      >
        <span class="glyph watch"><Icon name="play" size={18} /></span>
        <span class="text">
          <strong>Watch Together</strong>
          {#if watching}
            <span class="status live" data-testid="watch-badge">Vidéo en cours dans ce salon</span>
          {:else}
            <span class="status">Regarder YouTube ensemble</span>
          {/if}
        </span>
      </button>
    </li>
    <li>
      <button type="button" class="item" data-testid="dock-whiteboard" onclick={openBoard}>
        <span class="glyph board"><Icon name="pencil" size={18} /></span>
        <span class="text">
          <strong>Tableau blanc</strong>
          <span class="status">Dessiner ensemble en direct</span>
        </span>
      </button>
    </li>
    <li>
      <button type="button" class="item" class:on={$clipStatus?.phase === "recording"} data-testid="clips-open" onclick={() => (view = "clips")}>
        <span class="glyph replay"><Icon name="clip" size={18} /></span>
        <span class="text">
          <strong>Clips vidéo</strong>
          {#if $clipStatus?.phase === "recording"}
            <span class="status live" data-testid="clips-badge">Tampon actif : {$clipStatus.seconds} dernières secondes</span>
          {:else}
            <span class="status">Garder un moment fort d'un partage d'écran</span>
          {/if}
        </span>
        <span class="chevron" aria-hidden="true"><Icon name="chevron-right" size={16} /></span>
      </button>
    </li>
    <li>
      <button type="button" class="item" data-testid="replay-toggle" onclick={() => (view = "replay")}>
        <span class="glyph replay"><Icon name="replay" size={18} /></span>
        <span class="text">
          <strong>Replay vocal 30 s</strong>
          {#if replayHolders > 0}
            <span class="status live" data-testid="replay-badge" data-holders={replayHolders}>
              Tampon actif chez {replayHolders} participant{replayHolders > 1 ? "s" : ""}
            </span>
          {:else}
            <span class="status">Sauvegarder les 30 dernières secondes</span>
          {/if}
        </span>
        <span class="chevron" aria-hidden="true"><Icon name="chevron-right" size={16} /></span>
      </button>
    </li>
    <li>
      <button
        type="button"
        class="item"
        class:on={staged}
        aria-pressed={staged}
        data-testid="stage-toggle"
        onclick={toggleScene}
      >
        <span class="glyph scene"><Icon name="layout" size={18} /></span>
        <span class="text">
          <strong>{staged ? "Replier la scène" : "Ouvrir la scène"}</strong>
          <span class="status">Vidéos et partages d'écran du salon</span>
        </span>
      </button>
    </li>
  </ul>

  {#if role !== null && self !== null}
    <section class="conference" aria-label="Conférence" data-testid="dock-stage">
      <p class="label">Conférence · {role === "speaker" ? "sur scène" : "dans le public"}</p>
      <div class="stage-actions">
        {#if role === "listener"}
          {#if raised}
            <button type="button" class="button-quiet" disabled={busy} data-testid="dock-stage-lower" onclick={() => void act(() => lowerHand(channelId))}>
              Baisser la main
            </button>
          {:else}
            <button type="button" class="button-primary" disabled={busy} data-testid="dock-stage-raise" onclick={() => void act(() => raiseHand(channelId))}>
              <Icon name="hand" size={16} /> Lever la main
            </button>
          {/if}
          {#if moderator}
            <button type="button" class="button-quiet" disabled={busy} data-testid="dock-stage-step-up" onclick={() => void act(() => promoteSpeaker(channelId, self))}>
              Monter sur scène
            </button>
          {/if}
        {:else}
          <button type="button" class="button-quiet" disabled={busy} data-testid="dock-stage-step-down" onclick={() => void act(() => moveToAudience(channelId, self))}>
            Passer dans le public
          </button>
        {/if}
      </div>
      {#if failure !== null}
        <p class="failure" role="alert">{failure}</p>
      {/if}
    </section>
  {/if}
{/if}

<style>
  .items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-width: 0;
    padding: 8px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background-color: transparent;
    color: var(--rcord-text-normal);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .item:hover {
    background-color: var(--rcord-state-hover);
  }
  .item.on {
    background-color: var(--rcord-bg-success-tint);
  }
  .glyph {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .glyph.watch {
    background-color: var(--rcord-bg-danger-tint);
  }
  .glyph.board {
    background-color: var(--rcord-bg-warning-soft);
  }
  .glyph.replay {
    background-color: var(--rcord-bg-success-tint);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .text strong {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    overflow: hidden;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item.on .status {
    color: var(--rcord-text-normal);
  }
  .status.live {
    color: var(--rcord-text-success);
    font-weight: 600;
  }
  .chevron {
    flex: none;
    color: var(--rcord-text-faint);
  }
  .conference {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .label {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: 600;
  }
  .stage-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .failure {
    margin: 0;
    color: var(--rcord-text-danger);
  }
</style>
