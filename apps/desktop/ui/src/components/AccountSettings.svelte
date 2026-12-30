<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { SERVED_ORIGIN } from "../lib/api";
  import { display } from "../lib/displayPrefs";
  import { accentColor, avatarPicture, displayName, formatBytes, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { DESKTOP } from "../lib/platform";
  import { searchSettings } from "../lib/settingsCatalog";
  import type { SettingsEntry } from "../lib/settingsCatalog";
  import { GROUP_TITLES, SHELL_LABELS, entryOf, groupedEntries, sectionFor } from "../lib/settingsTree";
  import { lookClears } from "../lib/lookCleared";
  import type { TreeEntry, UserSection } from "../lib/settingsTree";
  import { app, signOut } from "../lib/store";
  import { changePassword, loadAccount } from "../lib/lateActions";
  import { deleteOwnAccount, setReceiveSystemAnnouncements } from "../lib/accountActions";
  import Icon from "./Icon.svelte";
  import NotificationControls from "./NotificationControls.svelte";
  import PrivacySettings from "./PrivacySettings.svelte";
  import SecuritySettings from "./SecuritySettings.svelte";
  import ServerSettings from "./ServerSettings.svelte";
  import SettingsShell from "./SettingsShell.svelte";
  import { modsTab, tabForAnchor } from "../lib/mods/modsTab";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = {
    onclose: () => void;
    initialTab?: string;
    onprivacy?: () => void;
    onadmin?: () => void;
  };

  const CONTEXT = { desktop: DESKTOP, customServer: SERVED_ORIGIN === null };
  const PASSWORD_MIN = 12;
  const PASSWORD_MAX = 128;
  const ANCHOR_ATTEMPTS = 40;
  const VOICE_ANCHORS = [
    { label: "Voix", anchor: "voice" },
    { label: "Caméra", anchor: "camera" },
    { label: "Streaming", anchor: "streaming" },
    { label: "Sons", anchor: "sounds" },
  ];

  const loadProfiles = () => import("./settings/ProfilesSettings.svelte");
  const loadSafety = () => import("./settings/SafetySettings.svelte");
  const loadFamily = () => import("./settings/FamilySettings.svelte");
  const loadIdentity = () => import("./settings/AccountIdentitySettings.svelte");
  const loadQrApproval = () => import("./settings/QrApprovalSettings.svelte");
  const loadConnections = () => import("./settings/ConnectionsSettings.svelte");
  const loadData = () => import("./settings/DataSettings.svelte");
  const loadEncryption = () => import("./settings/E2eeBackupSettings.svelte");
  const loadAppearance = () => import("./settings/AppearanceSettings.svelte");
  const loadCustomCss = () => import("./settings/CustomCssSettings.svelte");
  const loadAccessibility = () => import("./settings/AccessibilitySettings.svelte");
  const loadVoice = () => import("./VoiceSettings.svelte");
  const loadChat = () => import("./settings/ChatSettings.svelte");
  const loadCloseFriends = () => import("./CloseFriendsSettings.svelte");
  const loadOnlineAlerts = () => import("./OnlineAlertsSettings.svelte");
  const loadPush = () => import("./settings/PushSettings.svelte");
  const loadKeybinds = () => import("./settings/KeybindSettings.svelte");
  const loadShortcuts = () => import("./ShortcutHelp.svelte");
  const loadLanguage = () => import("./settings/LanguageSettings.svelte");
  const loadStreamer = () => import("./settings/StreamerSettings.svelte");
  const loadAdvanced = () => import("./settings/AdvancedSettings.svelte");
  const loadActivity = () => import("./settings/ActivitySettings.svelte");
  const loadDeveloper = () => import("./settings/DeveloperSettings.svelte");

  let { onclose, initialTab = "account", onprivacy, onadmin }: Props = $props();

  let loadError = $state<string | null>(null);
  let currentPassword = $state("");
  let newPassword = $state("");
  let passwordBusy = $state(false);
  let passwordResult = $state<string | null>(null);
  let passwordError = $state<string | null>(null);
  let deletePassword = $state("");
  let confirmingDelete = $state(false);
  let deleteBusy = $state(false);
  let deleteError = $state<string | null>(null);
  let section = $state<UserSection>(untrack(() => sectionFor(initialTab, CONTEXT)));
  let query = $state("");

  const locale = $derived($display.locale);
  const labels = $derived(SHELL_LABELS[locale]);
  const user = $derived($app.user);
  const account = $derived($app.account);
  const name = $derived(displayName(user));
  const picture = $derived(avatarPicture(user?.avatar_url, { motion: $motion, always: true }));
  const groups = $derived(groupedEntries(CONTEXT));
  const listed = $derived(groups.flatMap((group) => group.entries));
  const shown = $derived(listed.some((entry) => entry.id === section) ? section : "account");
  const searchable = $derived<SettingsEntry[]>(
    listed.map((entry) => ({ id: entry.id, label: entry.label[locale], options: entry.options })),
  );
  const searching = $derived(query.trim() !== "");
  const hits = $derived(searching ? searchSettings(searchable, query) : []);
  const title = $derived(entryOf(shown)?.label[locale] ?? labels.title);
  const usage = $derived.by((): string => {
    if (account === null) {
      return loadError === null ? labels.loading : "Indisponible";
    }
    const used = formatBytes(account.storage_used_bytes);
    return account.storage_quota_bytes === null
      ? `${used} utilisés (aucune limite)`
      : `${used} utilisés sur ${formatBytes(account.storage_quota_bytes)}`;
  });
  const usedPercent = $derived(
    account === null || account.storage_quota_bytes === null || account.storage_quota_bytes <= 0
      ? null
      : Math.min(100, Math.round((account.storage_used_bytes / account.storage_quota_bytes) * 100)),
  );

  onMount(() => {
    void refresh();
  });

  async function refresh(): Promise<void> {
    const outcome = await loadAccount();
    loadError = outcome.ok ? null : outcome.error;
  }

  function reveal(anchor: string, attempts: number): void {
    const target = document.getElementById(`settings-anchor-${anchor}`);
    if (target !== null) {
      target.scrollIntoView({ block: "start" });
    } else if (attempts > 0) {
      requestAnimationFrame(() => reveal(anchor, attempts - 1));
    }
  }

  function goTo(next: string, anchor: string | null): void {
    section = sectionFor(next, CONTEXT);
    const tab = section === "custom-css" ? tabForAnchor(anchor) : null;
    if (tab !== null) {
      modsTab.set(tab);
    }
    if (anchor !== null) {
      requestAnimationFrame(() => reveal(anchor, ANCHOR_ATTEMPTS));
    }
  }

  function onSearchKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && query !== "") {
      event.preventDefault();
      event.stopPropagation();
      query = "";
    }
  }

  function openAdmin(): void {
    onclose();
    onadmin?.();
  }

  async function submitPassword(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (passwordBusy) {
      return;
    }
    passwordResult = null;
    passwordError = null;
    const length = Array.from(newPassword).length;
    if (length < PASSWORD_MIN || length > PASSWORD_MAX) {
      passwordError = `Le nouveau mot de passe doit contenir entre ${PASSWORD_MIN} et ${PASSWORD_MAX} caractères`;
      return;
    }
    passwordBusy = true;
    const outcome = await changePassword(currentPassword, newPassword);
    passwordBusy = false;
    if (outcome.ok) {
      const revoked = outcome.value;
      const plural = revoked > 1 ? "s" : "";
      passwordResult = `Mot de passe modifié : ${revoked} autre${plural} session${plural} révoquée${plural}.`;
      currentPassword = "";
      newPassword = "";
    } else {
      passwordError = outcome.error;
    }
  }

  function submitDelete(event: SubmitEvent): void {
    event.preventDefault();
    deleteError = null;
    confirmingDelete = true;
  }

  async function confirmDelete(): Promise<void> {
    if (deleteBusy) {
      return;
    }
    if (deletePassword === "") {
      deleteError = "Saisissez votre mot de passe pour confirmer";
      return;
    }
    deleteBusy = true;
    deleteError = null;
    const outcome = await deleteOwnAccount(deletePassword);
    deleteBusy = false;
    if (!outcome.ok) {
      deleteError = outcome.error;
    }
  }
</script>

{#snippet navItem(entry: TreeEntry)}
  <button
    type="button"
    class="settings-item"
    class:active={shown === entry.id}
    aria-current={shown === entry.id ? "page" : undefined}
    data-testid={`settings-tab-${entry.id}`}
    onclick={() => goTo(entry.id, null)}
  >
    <Icon name={entry.icon} size={16} />
    <span>{entry.label[locale]}</span>
  </button>
{/snippet}

{#snippet failed()}
  <p class="ui-alert danger" role="alert">{labels.failed}</p>
{/snippet}

{#snippet loading(screen?: string)}
  <p class="ui-hint" data-rcord-protected={screen}>{labels.loading}</p>
{/snippet}

<SettingsShell title={title} label={labels.title} testid="account-panel" section={shown} landing={initialTab === "account"} {onclose}>
  {#snippet sidebar()}
    <div class="card" data-testid="settings-user-card">
      <span class="card-avatar" style:background={picture === null && user ? accentColor(user.id) : undefined}>
        {#if picture}
          <img src={picture} alt="" referrerpolicy="no-referrer" />
        {:else}
          {initials(name)}
        {/if}
      </span>
      <span class="card-text">
        <strong>{name}</strong>
        <button type="button" class="card-link" data-testid="settings-edit-profile" onclick={() => goTo("profiles", "avatar")}>
          {labels.editProfile}
        </button>
      </span>
    </div>
    <label class="settings-search">
      <Icon name="search" size={14} />
      <span class="sr-only">{labels.searchLabel}</span>
      <input
        type="search"
        placeholder={labels.search}
        maxlength="64"
        bind:value={query}
        data-testid="settings-search"
        onkeydown={onSearchKey}
      />
    </label>
    {#if searching}
      <p class="settings-group" aria-live="polite" data-testid="settings-search-count">
        {hits.length} section{hits.length > 1 ? "s" : ""}
      </p>
      {#each hits as hit (hit.id)}
        {@const entry = entryOf(hit.id)}
        {#if entry}
          {@render navItem(entry)}
        {/if}
        {#each hit.options as option (option.label)}
          <button
            type="button"
            class="settings-subitem"
            data-testid="settings-search-hit"
            data-section={hit.id}
            onclick={() => goTo(hit.id, option.anchor ?? null)}
          >
            {option.label}
          </button>
        {/each}
      {:else}
        <p class="settings-empty" data-testid="settings-search-empty">{labels.empty}</p>
      {/each}
    {:else}
      {#each groups as group, index (group.id)}
        {#if index > 0}
          <hr class="settings-separator" />
        {/if}
        <p class="settings-group" data-testid={`settings-group-${group.id}`}>{GROUP_TITLES[group.id][locale]}</p>
        {#each group.entries as entry (entry.id)}
          {@render navItem(entry)}
          {#if entry.id === "voice"}
            {#each VOICE_ANCHORS as anchor (anchor.anchor)}
              <button
                type="button"
                class="settings-subitem"
                data-testid={`settings-anchor-link-${anchor.anchor}`}
                onclick={() => goTo("voice", anchor.anchor)}
              >
                {anchor.label}
              </button>
            {/each}
          {/if}
        {/each}
      {/each}
      {#if $app.isInstanceAdmin}
        <hr class="settings-separator" />
        <p class="settings-group">{labels.admin}</p>
        <button type="button" class="settings-item" data-testid="open-admin" onclick={openAdmin}>
          <Icon name="server" size={16} />
          <span>{labels.openAdmin}</span>
        </button>
      {/if}
    {/if}
    <hr class="settings-separator" />
    <button type="button" class="settings-item danger" data-testid="settings-logout" onclick={() => void signOut()}>
      <Icon name="logout" size={16} />
      <span>{labels.logout}</span>
    </button>
  {/snippet}

  <div class="pane" hidden={shown !== "account"} data-testid="settings-panel-account">
    {#if loadError}
      <p class="ui-alert danger" role="alert">{loadError}</p>
    {/if}
    {#if shown === "account"}
      {#await loadIdentity()}
        {@render loading()}
      {:then loaded}
        <loaded.default />
      {:catch}
        {@render failed()}
      {/await}
    {/if}
    <form id="settings-anchor-password" onsubmit={submitPassword}>
      <fieldset class="ui-section" disabled={passwordBusy}>
        <legend>Mot de passe</legend>
        <input type="text" name="username" autocomplete="username" value={user?.username ?? ""} readonly hidden />
        <label class="ui-form-label">
          Mot de passe actuel
          <input
            class="ui-field"
            type="password"
            name="current-password"
            bind:value={currentPassword}
            autocomplete="current-password"
            required
            data-testid="password-current"
          />
        </label>
        <label class="ui-form-label">
          Nouveau mot de passe ({PASSWORD_MIN} à {PASSWORD_MAX} caractères)
          <input
            class="ui-field"
            type="password"
            name="new-password"
            bind:value={newPassword}
            autocomplete="new-password"
            maxlength={PASSWORD_MAX}
            required
            data-testid="password-new"
          />
        </label>
        <p class="ui-hint">Vos autres sessions seront déconnectées.</p>
        {#if passwordError}
          <p class="ui-alert danger" role="alert" data-testid="password-error">{passwordError}</p>
        {/if}
        {#if passwordResult}
          <p class="ui-alert success" role="status" data-testid="password-result">{passwordResult}</p>
        {/if}
        <div class="ui-actions">
          <button type="submit" class="button-primary" data-testid="password-submit">
            {passwordBusy ? "Modification…" : "Changer le mot de passe"}
          </button>
        </div>
      </fieldset>
    </form>

    <div id="settings-anchor-totp">
      {#if shown === "account"}
        <SecuritySettings part="totp" />
      {/if}
    </div>

    <fieldset class="ui-section" id="settings-anchor-storage">
      <legend>Stockage</legend>
      <p class="usage" data-testid="storage-usage">{usage}</p>
      {#if usedPercent !== null}
        <div
          class="ui-meter"
          role="progressbar"
          aria-label="Espace de stockage utilisé"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={usedPercent}
        >
          <span style:width={`${usedPercent}%`}></span>
        </div>
      {/if}
      {#if account}
        <p class="ui-hint">Taille maximale d'un fichier : {formatBytes(account.max_file_bytes)}.</p>
      {/if}
    </fieldset>

    <form id="settings-anchor-delete" onsubmit={submitDelete}>
      <fieldset class="ui-section danger-zone" disabled={deleteBusy}>
        <legend>Supprimer le compte</legend>
        <p class="ui-alert warning">
          Votre profil est anonymisé, vos sessions sont fermées et vos fichiers effacés. Transférez ou supprimez
          d'abord les serveurs dont vous êtes propriétaire.
        </p>
        <input type="text" name="username" autocomplete="username" value={user?.username ?? ""} readonly hidden />
        <label class="ui-form-label">
          Mot de passe
          <input
            class="ui-field"
            type="password"
            name="password"
            bind:value={deletePassword}
            autocomplete="current-password"
            data-testid="delete-password"
          />
        </label>
        {#if deleteError}
          <p class="ui-alert danger" role="alert" data-testid="delete-error">{deleteError}</p>
        {/if}
        <div class="ui-actions">
          {#if confirmingDelete}
            <p class="ui-alert danger confirm" role="alert">Cette action est définitive. Confirmer la suppression ?</p>
            <button type="button" class="button-danger" data-testid="delete-confirm" onclick={() => void confirmDelete()}>
              {deleteBusy ? "Suppression…" : "Oui, supprimer mon compte"}
            </button>
            <button type="button" class="button-secondary" onclick={() => (confirmingDelete = false)}>Annuler</button>
          {:else}
            <button type="submit" class="button-danger" data-testid="delete-account">
              <Icon name="trash" size={16} />
              Supprimer mon compte
            </button>
          {/if}
        </div>
      </fieldset>
    </form>
  </div>

  {#if shown === "profiles"}
    {#await loadProfiles()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "privacy"}
    <div class="pane" data-testid="settings-panel-privacy">
      <PrivacySettings />
      {#await loadSafety()}
        {@render loading()}
      {:then loaded}
        <loaded.default onfamily={() => goTo("family", null)} />
      {:catch}
        {@render failed()}
      {/await}
    </div>
  {:else if shown === "family"}
    <div class="pane" data-testid="settings-panel-family">
      {#await loadFamily()}
        {@render loading()}
      {:then loaded}
        <loaded.default onsafety={() => goTo("privacy", "protected-account")} />
      {:catch}
        {@render failed()}
      {/await}
    </div>
  {:else if shown === "devices"}
    <div class="pane" data-testid="settings-panel-devices">
      {#await loadQrApproval()}
        {@render loading("qr-code")}
      {:then loaded}
        <loaded.default />
      {:catch}
        {@render failed()}
      {/await}
      <SecuritySettings part="sessions" />
    </div>
  {:else if shown === "encryption"}
    {#await loadEncryption()}
      {@render loading("encryption")}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "connections"}
    {#await loadConnections()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "data"}
    {#await loadData()}
      {@render loading()}
    {:then loaded}
      <loaded.default {onprivacy} />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "appearance"}
    {#await loadAppearance()}
      {@render loading()}
    {:then loaded}
      <loaded.default ongo={(next) => goTo(next, null)} />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "custom-css"}
    {#await loadCustomCss()}
      {@render loading()}
    {:then loaded}
      {#key $lookClears}
        <loaded.default ongo={(next: "voice", anchor: string) => goTo(next, anchor)} />
      {/key}
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "accessibility"}
    {#await loadAccessibility()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "voice"}
    <div class="pane" data-testid="voice-settings">
      {#await loadVoice()}
        {@render loading()}
      {:then loaded}
        {#key $lookClears}
          <loaded.default ongo={(next: "custom-css", anchor: string) => goTo(next, anchor)} />
        {/key}
      {:catch}
        {@render failed()}
      {/await}
    </div>
  {:else if shown === "chat"}
    {#await loadChat()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "notifications"}
    <div class="pane" data-testid="notif-settings-global">
      <p class="ui-hint">
        Réglage global, appliqué à tous les serveurs et salons qui n'ont pas leur propre réglage, et aux messages
        privés (seuls « Rien » et la sourdine les concernent).
      </p>
      <NotificationControls scope="global" scopeId={null} />
      <fieldset class="ui-section" data-testid="system-announcements-setting">
        <legend>Annonces de l'instance</legend>
        <div data-setting="Recevoir les annonces générales de l'instance">
          <RcordSwitch
            label="Recevoir les annonces générales de l'instance"
            hint="Les annonces d'information et de maintenance publiées par le compte officiel rcord. Les alertes de sécurité (nouvelle connexion, mot de passe, double authentification, export) restent toujours actives."
            checked={$app.settings.ui.receive_system_announcements !== false}
            testid="receive-system-announcements"
            onchange={(on) => setReceiveSystemAnnouncements(on)}
          />
        </div>
      </fieldset>
      {#await loadPush() then loaded}
        <loaded.default />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Réglages des notifications push indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
      {#await loadCloseFriends()}
        {@render loading()}
      {:then loaded}
        <loaded.default />
      {:catch}
        {@render failed()}
      {/await}
      {#await loadOnlineAlerts()}
        {@render loading()}
      {:then loaded}
        <loaded.default />
      {:catch}
        {@render failed()}
      {/await}
    </div>
  {:else if shown === "keybinds"}
    {#await loadKeybinds()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
    <div class="pane" data-testid="settings-panel-shortcuts">
      {#await loadShortcuts() then loaded}
        <loaded.default embedded />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Réglages des raccourcis indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    </div>
  {:else if shown === "language"}
    {#await loadLanguage()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "streamer"}
    {#await loadStreamer()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "desktop"}
    <div class="pane" data-testid="settings-panel-desktop">
      <ServerSettings part="desktop" />
    </div>
  {:else if shown === "server"}
    <div class="pane" data-testid="settings-panel-server">
      <ServerSettings part="server" />
    </div>
  {:else if shown === "advanced"}
    {#await loadAdvanced()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "activity-privacy" || shown === "games" || shown === "game-overlay" || shown === "clips"}
    {#await loadActivity()}
      {@render loading()}
    {:then loaded}
      {#key shown}
        <loaded.default
          part={shown === "activity-privacy" ? "privacy" : shown === "games" ? "games" : shown === "game-overlay" ? "overlay" : "clips"}
        />
      {/key}
    {:catch}
      {@render failed()}
    {/await}
  {:else if shown === "developer"}
    {#await loadDeveloper()}
      {@render loading()}
    {:then loaded}
      <loaded.default />
    {:catch}
      {@render failed()}
    {/await}
  {/if}
</SettingsShell>

<style>
  .card {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-state-hover);
  }
  .card-avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--rcord-text-on-accent);
    font-size: 0.875rem;
    font-weight: 700;
  }
  .card-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .card-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .card-text strong {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card-link {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--rcord-text-link);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .card-link:hover {
    text-decoration: underline;
  }
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .pane[hidden] {
    display: none;
  }
  fieldset:disabled {
    opacity: 0.7;
  }
  .usage {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .confirm {
    flex: 1 1 100%;
  }
</style>
