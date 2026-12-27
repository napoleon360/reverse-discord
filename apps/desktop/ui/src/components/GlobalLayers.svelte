<script lang="ts">
  import { again, at } from "../lib/loadTurns";
  import type { LoadTurns } from "../lib/loadTurns";
  import { closeContextMenu, contextMenu } from "../lib/contextMenu";
  import { lightbox } from "../lib/lightbox";
  import { chatOverlay, closeChatLayer } from "../lib/chatOverlay";
  import { accountSwitcher, fullProfile } from "../lib/profileModal";
  import {
    eventsModal,
    exportModal,
    groupModal,
    inactiveGroupsOpen,
    inboxPanel,
    reminderModal,
    screenPicker,
    toasts,
    whiteboardPanel,
    voiceTools,
  } from "../lib/panels";
  import { activityLauncher, activityStage } from "../lib/activityState";
  import { scheduledPanel } from "../lib/scheduledState";
  import { app, liveTransfers } from "../lib/store";
  import { closeProfile } from "../lib/lateActions";
  import { clipEditor } from "../lib/clipState";
  import { nativeDialog } from "../lib/nativeDialog";
  import { closeTagCard, tagCard } from "../lib/tagCard";
  import Icon from "./StartIcon.svelte";

  const homeMode = $derived($app.mode === "home");
  const signedOut = $derived($app.user === null);

  const turns = $state<LoadTurns>({});

  const loadProfile = () => import("./ProfileLayer.svelte");
  const loadCard = () => import("./MemberPopout.svelte");
  const loadMenu = () => import("./ContextMenu.svelte");

  function closeIdentity(): void {
    fullProfile.set(null);
    accountSwitcher.set(false);
  }
</script>

{#snippet loadFailure(dismiss: () => void, retry: () => void)}
  <p class="load-failure" role="alert">
    <Icon name="alert" size={16} />
    <span>Ce contenu n'a pas pu être chargé : vérifiez la connexion au serveur, puis réessayez.</span>
    <button type="button" class="button-quiet ui-compact" data-testid="load-retry" onclick={retry}>Réessayer</button>
    <button type="button" class="button-quiet ui-compact" onclick={dismiss}>Fermer</button>
  </p>
{/snippet}

{#if $fullProfile !== null || $accountSwitcher}
  {#await at(turns.ProfileLayer, loadProfile) then layer}
    <layer.default />
  {:catch}
    {@render loadFailure(closeIdentity, again(turns, "ProfileLayer"))}
  {/await}
{/if}

{#if $app.profileCard}
  {#key $app.profileCard}
    {#await at(turns.MemberPopout, loadCard) then loaded}
      {@const MemberPopout = loaded.default}
      {#if $app.profileCard}
        <MemberPopout card={$app.profileCard} onclose={closeProfile} />
      {/if}
    {:catch}
      {@render loadFailure(closeProfile, again(turns, "MemberPopout"))}
    {/await}
  {/key}
{/if}

{#if $tagCard !== null}
  {#key $tagCard}
    {#await at(turns.TagCardPopover, () => import("./TagCardPopover.svelte")) then loaded}
      {#if $tagCard !== null}
        <loaded.default target={$tagCard} onclose={closeTagCard} />
      {/if}
    {:catch}
      {@render loadFailure(closeTagCard, again(turns, "TagCardPopover"))}
    {/await}
  {/key}
{/if}

{#if $lightbox !== null || $chatOverlay !== null}
  {#await at(turns.ChatLayer, () => import("./ChatLayer.svelte")) then loaded}
    <loaded.default />
  {:catch}
    {@render loadFailure(closeChatLayer, again(turns, "ChatLayer"))}
  {/await}
{/if}

{#if $eventsModal !== null && !homeMode}
  {#await at(turns.GuildEvents, () => import("./GuildEvents.svelte")) then loaded}
    {@const GuildEvents = loaded.default}
    {#if $eventsModal !== null}
      {#key $eventsModal.guildId}
        <GuildEvents view={$eventsModal} onclose={() => eventsModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => eventsModal.set(null), again(turns, "GuildEvents"))}
  {/await}
{/if}

{#if $screenPicker !== null}
  {#await at(turns.ScreenPickerModal, () => import("./ScreenPickerModal.svelte")) then loaded}
    {@const ScreenPickerModal = loaded.default}
    {#if $screenPicker !== null}
      <ScreenPickerModal mode={$screenPicker} onclose={() => screenPicker.set(null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => screenPicker.set(null), again(turns, "ScreenPickerModal"))}
  {/await}
{/if}

{#if $inboxPanel !== null}
  {#await at(turns.InboxPopover, () => import("./InboxPopover.svelte")) then loaded}
    {@const InboxPopover = loaded.default}
    {#if $inboxPanel !== null}
      <InboxPopover tab={$inboxPanel} />
    {/if}
  {:catch}
    {@render loadFailure(() => inboxPanel.set(null), again(turns, "InboxPopover"))}
  {/await}
{/if}

{#if $scheduledPanel !== null}
  {#await at(turns.ScheduledDrawer, () => import("./ScheduledDrawer.svelte")) then loaded}
    {@const ScheduledDrawer = loaded.default}
    {#if $scheduledPanel !== null}
      {#key $scheduledPanel}
        <ScheduledDrawer placeId={$scheduledPanel.placeId} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => scheduledPanel.set(null), again(turns, "ScheduledDrawer"))}
  {/await}
{/if}

{#if $reminderModal !== null}
  {#await at(turns.ReminderModal, () => import("./ReminderModal.svelte")) then loaded}
    {@const ReminderModal = loaded.default}
    {#if $reminderModal !== null}
      {#key $reminderModal}
        <ReminderModal target={$reminderModal} onclose={() => reminderModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => reminderModal.set(null), again(turns, "ReminderModal"))}
  {/await}
{/if}

{#if $exportModal !== null}
  {#await at(turns.ExportModal, () => import("./ExportModal.svelte")) then loaded}
    {#if $exportModal !== null}
      {#key $exportModal}
        <loaded.default target={$exportModal} onclose={() => exportModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => exportModal.set(null), again(turns, "ExportModal"))}
  {/await}
{/if}

{#if $voiceTools !== null}
  {#await at(turns.VoiceToolsLayer, () => import("./VoiceToolsLayer.svelte")) then loaded}
    {#if $voiceTools !== null}
      <loaded.default view={$voiceTools} onclose={() => voiceTools.set(null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => voiceTools.set(null), again(turns, "VoiceToolsLayer"))}
  {/await}
{/if}

{#if $whiteboardPanel !== null}
  {#await at(turns.WhiteboardRoom, () => import("./WhiteboardRoom.svelte")) then loaded}
    {#if $whiteboardPanel !== null}
      {#key $whiteboardPanel.channelId}
        <loaded.default target={$whiteboardPanel} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => whiteboardPanel.set(null), again(turns, "WhiteboardRoom"))}
  {/await}
{/if}

{#if $activityStage !== null && !signedOut}
  {#await at(turns.ActivityStageShell, () => import("./ActivityStageShell.svelte")) then loaded}
    {#if $activityStage !== null}
      {#key $activityStage}
        <loaded.default sessionId={$activityStage} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => activityStage.set(null), again(turns, "ActivityStageShell"))}
  {/await}
{/if}

{#if $activityLauncher !== null && !signedOut}
  {#await at(turns.ActivityLauncherModal, () => import("./ActivityLauncherModal.svelte")) then loaded}
    {#if $activityLauncher !== null}
      <loaded.default place={$activityLauncher} onclose={() => activityLauncher.set(null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => activityLauncher.set(null), again(turns, "ActivityLauncherModal"))}
  {/await}
{/if}

{#if $liveTransfers > 0 && !signedOut}
  {#await at(turns.TransfersPanel, () => import("./TransfersPanel.svelte")) then loaded}
    <loaded.default />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if $clipEditor !== null && !signedOut}
  {#await at(turns.ClipTrimmerModal, () => import("./ClipTrimmerModal.svelte")) then loaded}
    {#if $clipEditor !== null}
      {#key $clipEditor}
        <loaded.default id={$clipEditor} onclose={() => clipEditor.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => clipEditor.set(null), again(turns, "ClipTrimmerModal"))}
  {/await}
{/if}

{#if $toasts.length > 0}
  {#await at(turns.ToastStack, () => import("./ToastStack.svelte")) then loaded}
    <loaded.default />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if $groupModal !== null && homeMode}
  {#await at(turns.GroupSettings, () => import("./GroupSettings.svelte")) then loaded}
    {@const GroupSettings = loaded.default}
    {#if $groupModal !== null}
      {#key $groupModal}
        <GroupSettings dmId={$groupModal} onclose={() => groupModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => groupModal.set(null), again(turns, "GroupSettings"))}
  {/await}
{/if}

{#if $inactiveGroupsOpen && homeMode}
  {#await at(turns.InactiveGroupsModal, () => import("./InactiveGroupsModal.svelte")) then loaded}
    {@const InactiveGroupsModal = loaded.default}
    <InactiveGroupsModal onclose={() => inactiveGroupsOpen.set(false)} />
  {:catch}
    {@render loadFailure(() => inactiveGroupsOpen.set(false), again(turns, "InactiveGroupsModal"))}
  {/await}
{/if}

{#if $contextMenu !== null}
  {#await at(turns.ContextMenu, loadMenu) then loaded}
    {@const ContextMenu = loaded.default}
    {#if $contextMenu !== null}
      {#key $contextMenu}
        <ContextMenu view={$contextMenu} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(closeContextMenu, again(turns, "ContextMenu"))}
  {/await}
{/if}

{#if $app.user !== null && $app.settings.ui.onboarding_completed === false}
  {#await at(turns.OnboardingTour, () => import("./OnboardingTour.svelte")) then tour}
    <tour.default />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if $nativeDialog !== null}
  {@const dialog = $nativeDialog}
  {#await at(turns.NativeDialog, () => import("./NativeDialog.svelte")) then loaded}
    <loaded.default {dialog} onclose={() => nativeDialog.set(null)} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if $app.reportTarget !== null}
  {#await at(turns.ReportDialog, () => import("./ReportDialog.svelte")) then loaded}
    {@const ReportDialog = loaded.default}
    <ReportDialog />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

<style>
  .load-failure {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: calc(var(--z-modal) + 10);
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    max-width: min(420px, calc(100vw - 32px));
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-lg);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    box-shadow: var(--shadow-lg);
  }
  .load-failure button {
    flex-shrink: 0;
  }
</style>
