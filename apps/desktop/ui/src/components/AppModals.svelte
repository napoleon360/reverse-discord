<script module lang="ts">
  export function warmScreens(): Promise<unknown> {
    return Promise.allSettled([
      import("./AccountSettings.svelte"),
      import("./GuildSettings.svelte"),
      import("./ChannelPermissions.svelte"),
      import("./UserPanel.svelte"),
    ]);
  }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { again, at } from "../lib/loadTurns";
  import type { LoadTurns } from "../lib/loadTurns";
  import type { AccountTab, ChannelDraft, GuildSection, NotificationTarget, PrivacyView } from "../lib/appModals";
  import type { Id } from "../lib/api";
  import { onboardingPanel } from "../lib/panels";
  import { app, closeOverwriteEditor } from "../lib/store";

  type Props = {
    failure: Snippet<[() => void, () => void]>;
    onadmin: () => void;
    settingsOpen: boolean;
    guildSection: GuildSection;
    accountOpen: boolean;
    accountTab: AccountTab;
    privacy: PrivacyView | null;
    notificationTarget: NotificationTarget | null;
    editedFolderId: number | null;
    editedChannelId: Id | null;
    channelDraft: ChannelDraft | null;
    inviteOpen: boolean;
    topicChannelId: Id | null;
    screeningOpen: boolean;
    followChannelId: Id | null;
  };

  let {
    failure,
    onadmin,
    settingsOpen = $bindable(),
    guildSection,
    accountOpen = $bindable(),
    accountTab = $bindable(),
    privacy = $bindable(),
    notificationTarget = $bindable(),
    editedFolderId = $bindable(),
    editedChannelId = $bindable(),
    channelDraft = $bindable(),
    inviteOpen = $bindable(),
    topicChannelId = $bindable(),
    screeningOpen = $bindable(),
    followChannelId = $bindable(),
  }: Props = $props();

  const turns = $state<LoadTurns>({});

  const homeMode = $derived($app.mode === "home");
  const activeGuild = $derived(
    homeMode ? null : ($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null),
  );
  const notificationName = $derived.by((): string | null => {
    const target = notificationTarget;
    if (target === null) {
      return null;
    }
    if (target.scope === "guild") {
      return $app.guilds.find((entry) => entry.id === target.id)?.name ?? null;
    }
    return $app.channels.find((entry) => entry.id === target.id)?.name ?? null;
  });

  function openAccount(tab: AccountTab): void {
    accountTab = tab;
    accountOpen = true;
  }

  function openAccountPrivacy(): void {
    accountOpen = false;
    privacy = { serverUrl: $app.baseUrl, returnTab: "data" };
  }

  function closePrivacy(): void {
    const returnTab = privacy?.returnTab ?? null;
    privacy = null;
    if (returnTab !== null && $app.user !== null) {
      openAccount(returnTab);
    }
  }

  function leavePrivacyFor(tab: AccountTab): void {
    privacy = null;
    if ($app.user !== null) {
      openAccount(tab);
    }
  }
</script>

{#if settingsOpen && !homeMode && $app.activeGuildId !== null}
  {#await at(turns.GuildSettings, () => import("./GuildSettings.svelte")) then view}
    <view.default initialSection={guildSection} onclose={() => (settingsOpen = false)} />
  {:catch}
    {@render failure(() => (settingsOpen = false), again(turns, "GuildSettings"))}
  {/await}
{/if}

{#if $app.overwriteEditor !== null && !homeMode && $app.activeGuildId !== null}
  {#await at(turns.ChannelPermissions, () => import("./ChannelPermissions.svelte")) then view}
    {#key $app.overwriteEditor?.channelId}
      <view.default onclose={closeOverwriteEditor} />
    {/key}
  {:catch}
    {@render failure(closeOverwriteEditor, again(turns, "ChannelPermissions"))}
  {/await}
{/if}

{#if channelDraft !== null && !homeMode && $app.activeGuildId !== null}
  {#await import("./ChannelCreate.svelte") then loaded}
    {@const ChannelCreate = loaded.default}
    {#if channelDraft !== null}
      <ChannelCreate
        parentId={channelDraft.parentId}
        initialKind={channelDraft.kind}
        onclose={() => (channelDraft = null)}
      />
    {/if}
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Création de salon indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

{#if inviteOpen && activeGuild !== null}
  {#await at(turns.InviteModal, () => import("./InviteModal.svelte")) then loaded}
    {@const InviteModal = loaded.default}
    {#if inviteOpen && activeGuild !== null}
      {#key activeGuild.id}
        <InviteModal
          guildId={activeGuild.id}
          guildName={activeGuild.name}
          onclose={() => (inviteOpen = false)}
        />
      {/key}
    {/if}
  {:catch}
    {@render failure(() => (inviteOpen = false), again(turns, "InviteModal"))}
  {/await}
{/if}

{#if accountOpen && $app.user !== null}
  {#await at(turns.AccountSettings, () => import("./AccountSettings.svelte")) then view}
    <view.default
      initialTab={accountTab}
      onclose={() => (accountOpen = false)}
      onprivacy={openAccountPrivacy}
      onadmin={onadmin}
    />
  {:catch}
    {@render failure(() => (accountOpen = false), again(turns, "AccountSettings"))}
  {/await}
{/if}

{#if privacy !== null}
  {#await import("./PrivacyNotice.svelte") then loaded}
    {@const PrivacyNotice = loaded.default}
    {#if privacy !== null}
      <PrivacyNotice
        serverUrl={privacy.serverUrl}
        signedIn={$app.user !== null}
        onclose={closePrivacy}
        onexport={() => leavePrivacyFor("data")}
        ondelete={() => leavePrivacyFor("account")}
      />
    {/if}
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Avis de confidentialité indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

{#if notificationTarget !== null && notificationName !== null && !homeMode}
  {#await at(turns.NotificationSettings, () => import("./NotificationSettings.svelte")) then loaded}
    {@const NotificationSettings = loaded.default}
    {#if notificationTarget !== null && notificationName !== null}
      <NotificationSettings
        scope={notificationTarget.scope}
        scopeId={notificationTarget.id}
        name={notificationName}
        onclose={() => (notificationTarget = null)}
      />
    {/if}
  {:catch}
    {@render failure(() => (notificationTarget = null), again(turns, "NotificationSettings"))}
  {/await}
{/if}

{#if editedFolderId !== null}
  {#await at(turns.FolderSettings, () => import("./FolderSettings.svelte")) then loaded}
    {@const FolderSettings = loaded.default}
    {#if editedFolderId !== null}
      <FolderSettings folderId={editedFolderId} onclose={() => (editedFolderId = null)} />
    {/if}
  {:catch}
    {@render failure(() => (editedFolderId = null), again(turns, "FolderSettings"))}
  {/await}
{/if}

{#if editedChannelId !== null && !homeMode}
  {#await at(turns.ChannelEdit, () => import("./ChannelEdit.svelte")) then loaded}
    {@const ChannelEdit = loaded.default}
    {#if editedChannelId !== null}
      {#key editedChannelId}
        <ChannelEdit channelId={editedChannelId} onclose={() => (editedChannelId = null)} />
      {/key}
    {/if}
  {:catch}
    {@render failure(() => (editedChannelId = null), again(turns, "ChannelEdit"))}
  {/await}
{/if}

{#if (screeningOpen || followChannelId !== null || $app.rolePreview !== null || $onboardingPanel !== null) && !homeMode}
  {#await import("./ChannelToolsLayer.svelte") then layer}
    <layer.default
      screening={screeningOpen}
      followChannelId={followChannelId}
      onclosescreening={() => (screeningOpen = false)}
      onclosefollow={() => (followChannelId = null)}
    />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if topicChannelId !== null && !homeMode}
  {#await at(turns.ChannelTopicModal, () => import("./ChannelTopicModal.svelte")) then loaded}
    {@const ChannelTopicModal = loaded.default}
    {#if topicChannelId !== null}
      <ChannelTopicModal channelId={topicChannelId} onclose={() => (topicChannelId = null)} />
    {/if}
  {:catch}
    {@render failure(() => (topicChannelId = null), again(turns, "ChannelTopicModal"))}
  {/await}
{/if}
