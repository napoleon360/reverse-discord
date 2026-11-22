<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { accentColor, avatarSource, displayName, formatBytes, initials } from "../lib/format";
  import { BANNER_MAX_BYTES, SERVED_ORIGIN } from "../lib/api";
  import { hexOf, parseHex } from "../lib/accent";
  import type { IconName } from "../lib/icons";
  import { DESKTOP } from "../lib/platform";
  import { searchSettings } from "../lib/settingsCatalog";
  import type { SettingsEntry, SettingsOption } from "../lib/settingsCatalog";
  import {
    AVATAR_MAX_BYTES,
    app,
    changeAvatar,
    changeBanner,
    changePassword,
    chooseAppearance,
    clearAvatar,
    deleteOwnAccount,
    loadAccount,
    setShowEmbeds,
    signOut,
  } from "../lib/store";
  import { FONT_SCALES, THEMES, THEME_LABELS, appearance } from "../lib/appearance";
  import type { FontScale, Theme } from "../lib/appearance";
  import Icon from "./Icon.svelte";
  import NotificationControls from "./NotificationControls.svelte";
  import PrivacySettings from "./PrivacySettings.svelte";
  import SecuritySettings from "./SecuritySettings.svelte";
  import ServerSettings from "./ServerSettings.svelte";
  import SettingsShell from "./SettingsShell.svelte";

  type Section =
    | "account"
    | "security"
    | "privacy"
    | "notifications"
    | "voice"
    | "appearance"
    | "shortcuts"
    | "desktop"
    | "server";

  type Props = {
    onclose: () => void;
    initialTab?: Section;
    onprivacy?: () => void;
    onadmin?: () => void;
  };

  type NavEntry = SettingsEntry & { id: Section; icon: IconName; anchors?: readonly SettingsOption[] };

  type NavGroup = { title: string; entries: NavEntry[] };

  const VOICE_ANCHORS: readonly SettingsOption[] = [
    { label: "Voix", anchor: "voice" },
    { label: "Caméra", anchor: "camera" },
    { label: "Streaming", anchor: "streaming" },
    { label: "Sons", anchor: "sounds" },
  ];
  const ENTRIES: Readonly<Record<Section, NavEntry>> = {
    account: {
      id: "account",
      label: "Compte",
      icon: "user",
      options: [
        { label: "Avatar", anchor: "avatar" },
        { label: "Bannière", anchor: "banner" },
        { label: "Stockage et taille des fichiers", anchor: "storage" },
        { label: "Mot de passe", anchor: "password" },
        { label: "Supprimer le compte", anchor: "delete" },
      ],
    },
    security: {
      id: "security",
      label: "Sécurité & Confidentialité",
      icon: "shield-check",
      options: [
        { label: "Sessions actives et appareils" },
        { label: "Double authentification (TOTP)" },
        { label: "Codes de secours" },
        { label: "Export de mes données" },
        { label: "Politique de confidentialité" },
      ],
    },
    privacy: {
      id: "privacy",
      label: "Données et confidentialité",
      icon: "lock",
      options: [
        { label: "Qui peut m'envoyer un message privé" },
        { label: "Qui peut m'envoyer une demande d'ami" },
      ],
    },
    notifications: {
      id: "notifications",
      label: "Notifications",
      icon: "bell",
      options: [
        { label: "Niveau de notification" },
        { label: "Mettre en sourdine" },
        { label: "Mentions de tout le monde" },
        { label: "Exceptions Ne pas déranger (Amis proches)" },
        { label: "Amis proches" },
      ],
    },
    voice: {
      id: "voice",
      label: "Voix & Vidéo",
      icon: "mic",
      anchors: VOICE_ANCHORS,
      options: [
        { label: "Micro", anchor: "voice" },
        { label: "Haut-parleur", anchor: "voice" },
        { label: "Volume du micro", anchor: "voice" },
        { label: "Volume du haut-parleur", anchor: "voice" },
        { label: "Test du micro", anchor: "voice" },
        { label: "Profil d'entrée audio", anchor: "voice" },
        { label: "Isolement de la voix", anchor: "voice" },
        { label: "Studio", anchor: "voice" },
        { label: "Sensibilité du micro", anchor: "voice" },
        { label: "Appuyer-pour-parler", anchor: "voice" },
        { label: "Délai de relâchement", anchor: "voice" },
        { label: "Suppression de bruit", anchor: "voice" },
        { label: "Annulation d'écho", anchor: "voice" },
        { label: "Contrôle automatique du gain", anchor: "voice" },
        { label: "Caméra et aperçu vidéo", anchor: "camera" },
        { label: "Qualité de partage d'écran", anchor: "streaming" },
        { label: "Son du système partagé", anchor: "streaming" },
        { label: "Volume du soundboard", anchor: "sounds" },
        { label: "Profil sonore", anchor: "sounds" },
        { label: "Volume global des effets sonores", anchor: "sounds" },
        { label: "Effets sonores", anchor: "sounds" },
      ],
    },
    appearance: {
      id: "appearance",
      label: "Apparence",
      icon: "sparkle",
      options: [
        { label: "Thème", anchor: "theme" },
        { label: "Couleur d'accentuation", anchor: "accent" },
        { label: "Taille du texte", anchor: "font" },
        { label: "Aperçus de liens et lecteurs intégrés", anchor: "embeds" },
      ],
    },
    shortcuts: {
      id: "shortcuts",
      label: "Raccourcis clavier",
      icon: "keyboard",
      options: [{ label: "Palette de navigation" }, { label: "Composeur de messages" }, { label: "Salon vocal" }],
    },
    desktop: {
      id: "desktop",
      label: "Bureau Windows",
      icon: "layout",
      options: [{ label: "Démarrage avec Windows" }, { label: "Raccourcis globaux" }, { label: "Mini-overlay vocal" }],

    },
    server: {
      id: "server",
      label: "Serveur",
      icon: "server",
      options: [{ label: "Adresse du serveur" }, { label: "Changer de serveur" }],
    },
  };
  const THEME_CHOICES: ReadonlyArray<{ id: Theme; label: string }> = THEMES.map((id) => ({
    id,
    label: THEME_LABELS[id],
  }));
  const ACCENT_PRESETS: readonly string[] = [
    "#6366f1",
    "#8b5cf6",
    "#ec4899",
    "#f43f5e",
    "#f97316",
    "#eab308",
    "#10b981",
    "#06b6d4",
  ];
  const PASSWORD_MIN = 8;
  const PASSWORD_MAX = 128;
  const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";
  const ANCHOR_ATTEMPTS = 40;

  const loadVoice = () => import("./VoiceSettings.svelte");
  const loadCloseFriends = () => import("./CloseFriendsSettings.svelte");
  const loadShortcuts = () => import("./ShortcutHelp.svelte");

  let { onclose, initialTab = "account", onprivacy, onadmin }: Props = $props();

  let loadError = $state<string | null>(null);
  let avatarBusy = $state(false);
  let avatarError = $state<string | null>(null);
  let bannerError = $state<string | null>(null);
  let accentDraft = $state<string | null>(null);
  let currentPassword = $state("");
  let newPassword = $state("");
  let passwordBusy = $state(false);
  let passwordResult = $state<string | null>(null);
  let passwordError = $state<string | null>(null);
  let deletePassword = $state("");
  let confirmingDelete = $state(false);
  let deleteBusy = $state(false);
  let deleteError = $state<string | null>(null);
  let section = $state<Section>(untrack(() => initialTab));
  let query = $state("");

  const user = $derived($app.user);
  const account = $derived($app.account);
  const name = $derived(displayName(user));
  const picture = $derived(avatarSource(user?.avatar_url));
  const bannerPicture = $derived(avatarSource(user?.banner_url));
  const accentValue = $derived(
    accentDraft ?? ($appearance.accent === null ? "#6366f1" : hexOf($appearance.accent)),
  );
  const groups = $derived.by((): NavGroup[] => {
    const experience: NavEntry[] = [ENTRIES.voice, ENTRIES.appearance, ENTRIES.shortcuts];
    if (DESKTOP) {
      experience.push(ENTRIES.desktop);
    }
    if (SERVED_ORIGIN === null) {
      experience.push(ENTRIES.server);
    }
    return [
      {
        title: "Paramètres utilisateur",
        entries: [ENTRIES.account, ENTRIES.security, ENTRIES.privacy, ENTRIES.notifications],
      },
      { title: "Expérience", entries: experience },
    ];
  });
  const listed = $derived(groups.flatMap((group) => group.entries));
  const shown = $derived(listed.some((entry) => entry.id === section) ? section : "account");
  const searching = $derived(query.trim() !== "");
  const hits = $derived(searching ? searchSettings(listed, query) : []);
  const usage = $derived.by((): string => {
    if (account === null) {
      return loadError === null ? "Chargement…" : "Indisponible";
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

  function goTo(next: Section, anchor: string | null): void {
    section = next;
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

  function pickTheme(theme: Theme): void {
    chooseAppearance({ theme });
  }

  function pickFontScale(fontScale: FontScale): void {
    chooseAppearance({ fontScale });
  }

  function pickAccent(raw: string): void {
    const value = parseHex(raw);
    accentDraft = null;
    if (value !== null) {
      chooseAppearance({ accent: value });
    }
  }

  function resetAccent(): void {
    accentDraft = null;
    chooseAppearance({ accent: null });
  }

  async function pickBanner(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null || avatarBusy) {
      return;
    }
    avatarBusy = true;
    bannerError = null;
    const outcome = await changeBanner(file);
    avatarBusy = false;
    bannerError = outcome.ok ? null : outcome.error;
  }

  async function dropBanner(): Promise<void> {
    if (avatarBusy) {
      return;
    }
    avatarBusy = true;
    bannerError = null;
    const outcome = await changeBanner(null);
    avatarBusy = false;
    bannerError = outcome.ok ? null : outcome.error;
  }

  async function pickAvatar(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null || avatarBusy) {
      return;
    }
    avatarBusy = true;
    avatarError = null;
    const outcome = await changeAvatar(file);
    avatarBusy = false;
    if (!outcome.ok) {
      avatarError = outcome.error;
    }
  }

  async function dropAvatar(): Promise<void> {
    if (avatarBusy) {
      return;
    }
    avatarBusy = true;
    avatarError = null;
    const outcome = await clearAvatar();
    avatarBusy = false;
    if (!outcome.ok) {
      avatarError = outcome.error;
    }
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

  function requestDelete(): void {
    deleteError = null;
    confirmingDelete = true;
  }

  function cancelDelete(): void {
    confirmingDelete = false;
    deleteError = null;
  }

  function submitDelete(event: SubmitEvent): void {
    event.preventDefault();
    requestDelete();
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

{#snippet navItem(entry: NavEntry)}
  <button
    type="button"
    class="settings-item"
    class:active={shown === entry.id}
    aria-current={shown === entry.id ? "page" : undefined}
    data-testid={`settings-tab-${entry.id}`}
    onclick={() => goTo(entry.id, null)}
  >
    <Icon name={entry.icon} size={16} />
    <span>{entry.label}</span>
  </button>
{/snippet}

<SettingsShell
  title={ENTRIES[shown].label}
  label="Paramètres utilisateur"
  testid="account-panel"
  section={shown}
  {onclose}
>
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
        <button type="button" class="card-link" data-testid="settings-edit-profile" onclick={() => goTo("account", "avatar")}>
          Modifier les profils
        </button>
      </span>
    </div>
    <label class="settings-search">
      <Icon name="search" size={14} />
      <span class="sr-only">Rechercher dans les paramètres</span>
      <input
        type="search"
        placeholder="Rechercher"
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
        {@render navItem(ENTRIES[hit.id as Section])}
        {#each hit.options as option (option.label)}
          <button
            type="button"
            class="settings-subitem"
            data-testid="settings-search-hit"
            data-section={hit.id}
            onclick={() => goTo(hit.id as Section, option.anchor ?? null)}
          >
            {option.label}
          </button>
        {/each}
      {:else}
        <p class="settings-empty" data-testid="settings-search-empty">Aucun paramètre ne correspond.</p>
      {/each}
    {:else}
      {#each groups as group, index (group.title)}
        {#if index > 0}
          <hr class="settings-separator" />
        {/if}
        <p class="settings-group">{group.title}</p>
        {#each group.entries as entry (entry.id)}
          {@render navItem(entry)}
          {#each entry.anchors ?? [] as anchor (anchor.label)}
            <button
              type="button"
              class="settings-subitem"
              data-testid={`settings-anchor-link-${anchor.anchor}`}
              onclick={() => goTo(entry.id, anchor.anchor ?? null)}
            >
              {anchor.label}
            </button>
          {/each}
        {/each}
      {/each}
      {#if $app.isInstanceAdmin}
        <hr class="settings-separator" />
        <p class="settings-group">Administration</p>
        <button type="button" class="settings-item" data-testid="open-admin" onclick={openAdmin}>
          <Icon name="server" size={16} />
          <span>Administration de l'instance</span>
        </button>
      {/if}
    {/if}
    <hr class="settings-separator" />
    <button type="button" class="settings-item danger" data-testid="settings-logout" onclick={() => void signOut()}>
      <Icon name="logout" size={16} />
      <span>Déconnexion</span>
    </button>
  {/snippet}

  <div class="pane" hidden={shown !== "account"} data-testid="settings-panel-account">
    {#if loadError}
      <p class="ui-alert danger" role="alert">{loadError}</p>
    {/if}

    <fieldset class="ui-section first" id="settings-anchor-avatar" disabled={avatarBusy}>
      <legend>Avatar</legend>
      <div class="avatar-row">
        <span class="avatar" style:background={picture === null && user ? accentColor(user.id) : undefined}>
          {#if picture}
            <img src={picture} alt="Avatar actuel" data-testid="avatar-preview" />
          {:else}
            <span data-testid="avatar-placeholder">{initials(name)}</span>
          {/if}
        </span>
        <div class="avatar-side">
          <div class="ui-actions">
            <label class="button-primary file">
              <Icon name="upload" size={16} />
              {avatarBusy ? "Envoi…" : "Choisir une image"}
              <input
                type="file"
                accept={IMAGE_TYPES}
                data-testid="avatar-input"
                onchange={(event) => void pickAvatar(event)}
              />
            </label>
            {#if picture}
              <button type="button" class="button-quiet" data-testid="avatar-remove" onclick={() => void dropAvatar()}>
                Retirer l'avatar
              </button>
            {/if}
          </div>
          <p class="ui-hint">
            PNG, JPEG, GIF (animé) ou WebP, {formatBytes(AVATAR_MAX_BYTES)} au maximum. L'image est
            recadrée au carré (256 × 256) ; un GIF animé s'anime au survol et quand vous parlez.
          </p>
        </div>
      </div>
      {#if avatarError}
        <p class="ui-alert danger" role="alert" data-testid="avatar-error">{avatarError}</p>
      {/if}
    </fieldset>

    <fieldset class="ui-section" id="settings-anchor-banner" disabled={avatarBusy}>
      <legend>Bannière</legend>
      <span
        class="banner-preview"
        style:background-image={bannerPicture === null ? undefined : `url("${bannerPicture}")`}
        data-testid="banner-preview"
      ></span>
      <div class="ui-actions">
        <label class="button-primary file">
          <Icon name="upload" size={16} />
          {avatarBusy ? "Envoi…" : "Choisir une bannière"}
          <input
            type="file"
            accept={IMAGE_TYPES}
            data-testid="banner-upload"
            onchange={(event) => void pickBanner(event)}
          />
        </label>
        {#if bannerPicture}
          <button type="button" class="button-quiet" data-testid="banner-remove" onclick={() => void dropBanner()}>
            Retirer la bannière
          </button>
        {/if}
      </div>
      <p class="ui-hint">
        PNG, JPEG, WebP ou GIF animé, {formatBytes(BANNER_MAX_BYTES)} au maximum, réduite à 960 × 540.
      </p>
      {#if bannerError}
        <p class="ui-alert danger" role="alert">{bannerError}</p>
      {/if}
    </fieldset>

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

    <form id="settings-anchor-delete" onsubmit={submitDelete}>
      <fieldset class="ui-section danger-zone" disabled={deleteBusy}>
        <legend>Supprimer le compte</legend>
        <p class="ui-alert warning">
          Votre profil est anonymisé, vos sessions sont fermées et vos fichiers effacés. Transférez ou
          supprimez d'abord les serveurs dont vous êtes propriétaire.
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
            <p class="ui-alert danger confirm" role="alert">
              Cette action est définitive. Confirmer la suppression ?
            </p>
            <button type="button" class="button-danger" data-testid="delete-confirm" onclick={() => void confirmDelete()}>
              {deleteBusy ? "Suppression…" : "Oui, supprimer mon compte"}
            </button>
            <button type="button" class="button-quiet" onclick={cancelDelete}>Annuler</button>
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

  {#if shown === "security"}
    <div class="pane" data-testid="settings-panel-security">
      <SecuritySettings {onprivacy} />
    </div>
  {:else if shown === "privacy"}
    <div class="pane" data-testid="settings-panel-privacy">
      <PrivacySettings />
    </div>
  {:else if shown === "notifications"}
    <div class="pane" data-testid="notif-settings-global">
      <p class="ui-hint">
        Réglage global, appliqué à tous les serveurs et salons qui n'ont pas leur propre réglage, et
        aux messages privés (seuls « Rien » et la sourdine les concernent).
      </p>
      <NotificationControls scope="global" scopeId={null} />
      {#await loadCloseFriends()}
        <p class="ui-hint">Chargement…</p>
      {:then loaded}
        {@const CloseFriendsSettings = loaded.default}
        <CloseFriendsSettings />
      {:catch}
        <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
      {/await}
    </div>
  {:else if shown === "voice"}
    <div class="pane" data-testid="voice-settings">
      {#await loadVoice()}
        <p class="ui-hint">Chargement…</p>
      {:then loaded}
        {@const VoiceSettings = loaded.default}
        <VoiceSettings />
      {:catch}
        <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
      {/await}
    </div>
  {:else if shown === "appearance"}
    <div class="pane" data-testid="settings-panel-appearance">
      <fieldset class="ui-section first" id="settings-anchor-theme">
        <legend>Thème</legend>
        <div class="choices">
          {#each THEME_CHOICES as choice (choice.id)}
            <label class="ui-choice theme">
              <input
                type="radio"
                name="appearance-theme"
                value={choice.id}
                checked={$appearance.theme === choice.id}
                data-testid={`theme-${choice.id}`}
                onchange={() => pickTheme(choice.id)}
              />
              <span class="swatch {choice.id}" aria-hidden="true"><span></span></span>
              {choice.label}
            </label>
          {/each}
        </div>
      </fieldset>
      <fieldset class="ui-section" id="settings-anchor-accent">
        <legend>Couleur d'accentuation</legend>
        <div class="choices">
          {#each ACCENT_PRESETS as preset (preset)}
            <button
              type="button"
              class="accent-swatch"
              class:chosen={$appearance.accent !== null && hexOf($appearance.accent) === preset}
              style:background-color={preset}
              aria-label={`Accent ${preset}`}
              aria-pressed={$appearance.accent !== null && hexOf($appearance.accent) === preset}
              onclick={() => pickAccent(preset)}
            ></button>
          {/each}
          <label class="ui-choice">
            <input
              class="accent-input"
              type="color"
              value={accentValue}
              data-testid="accent-color"
              oninput={(event) => (accentDraft = (event.currentTarget as HTMLInputElement).value)}
              onchange={(event) => pickAccent((event.currentTarget as HTMLInputElement).value)}
            />
            Personnalisée
          </label>
          <button
            type="button"
            class="button-quiet"
            disabled={$appearance.accent === null}
            data-testid="accent-reset"
            onclick={resetAccent}
          >
            Couleur du thème
          </button>
        </div>
        <p class="ui-hint">
          Les textes et boutons accentués gardent un contraste d'au moins 4,5:1 : la teinte est
          éclaircie ou foncée au besoin.
        </p>
      </fieldset>
      <fieldset class="ui-section" id="settings-anchor-font">
        <legend>Taille du texte</legend>
        <div class="choices">
          {#each FONT_SCALES as scale (scale)}
            <label class="ui-choice">
              <input
                type="radio"
                name="appearance-font-scale"
                value={scale}
                checked={$appearance.fontScale === scale}
                data-testid={`font-scale-${scale}`}
                onchange={() => pickFontScale(scale)}
              />
              {`${scale} %`}
            </label>
          {/each}
        </div>
      </fieldset>
      <p class="ui-hint">
        Le thème, l'accent et la taille du texte s'appliquent aussitôt à toute l'interface et sont
        enregistrés sur le serveur pour toutes vos sessions.
      </p>
      <fieldset class="ui-section" id="settings-anchor-embeds">
        <legend>Liens et médias</legend>
        <div class="choices">
          <label class="ui-choice">
            <input
              type="checkbox"
              checked={$app.showEmbeds}
              data-testid="embeds-toggle"
              onchange={(event) => setShowEmbeds((event.currentTarget as HTMLInputElement).checked)}
            />
            Afficher les aperçus de liens et lecteurs intégrés
          </label>
        </div>
        <p class="ui-hint">
          Les aperçus et leurs miniatures viennent de votre serveur rcord : aucun site tiers n'est
          contacté tant que vous ne lancez pas vous-même une lecture, qui charge alors le lecteur de
          youtube-nocookie.com. Ce choix est gardé sur cet appareil.
        </p>
      </fieldset>
    </div>
  {:else if shown === "shortcuts"}
    <div class="pane" data-testid="settings-panel-shortcuts">
      {#await loadShortcuts()}
        <p class="ui-hint">Chargement…</p>
      {:then loaded}
        {@const ShortcutHelp = loaded.default}
        <ShortcutHelp embedded />
      {:catch}
        <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
      {/await}
    </div>
  {:else if shown === "desktop"}
    <div class="pane" data-testid="settings-panel-desktop">
      <ServerSettings part="desktop" />
    </div>
  {:else if shown === "server"}
    <div class="pane" data-testid="settings-panel-server">
      <ServerSettings part="server" />
    </div>
  {/if}
</SettingsShell>

<style>
  .card {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--bg-hover);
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
    color: var(--text-on-accent);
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
    color: var(--text-strong);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card-link {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--text-link);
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
  .avatar-row {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 80px;
    height: 80px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 1.625rem;
    font-weight: 700;
    box-shadow:
      0 0 0 3px var(--surface-raised),
      0 0 0 5px var(--brand);
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .avatar-side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .file {
    position: relative;
    overflow: hidden;
    font-size: 0.8333333rem;
  }
  .file input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  fieldset:disabled {
    opacity: 0.7;
  }
  .usage {
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .confirm {
    flex: 1 1 100%;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .swatch {
    display: flex;
    flex: none;
    align-items: flex-end;
    justify-content: flex-end;
    width: 2.25rem;
    height: 1.5rem;
    padding: 3px;
    border: 1px solid var(--border-neutral);
    border-radius: var(--radius-sm);
    box-sizing: border-box;
  }
  .swatch > span {
    width: 0.625rem;
    height: 0.625rem;
    border-radius: 50%;
    background-color: var(--brand);
  }
  .swatch.dark {
    background-color: var(--swatch-dark);
  }
  .swatch.light {
    background-color: var(--swatch-light);
  }
  .swatch.midnight_obsidian {
    background-color: var(--swatch-midnight-obsidian);
  }
  .swatch.midnight_obsidian > span {
    background-color: var(--swatch-midnight-obsidian-mark);
  }
  .swatch.abyssal_cyan {
    background-color: var(--swatch-abyssal-cyan);
  }
  .swatch.abyssal_cyan > span {
    background-color: var(--swatch-abyssal-cyan-mark);
  }
  .swatch.crimson_eclipse {
    background-color: var(--swatch-crimson-eclipse);
  }
  .swatch.crimson_eclipse > span {
    background-color: var(--swatch-crimson-eclipse-mark);
  }
  .swatch.emerald_forest {
    background-color: var(--swatch-emerald-forest);
  }
  .swatch.emerald_forest > span {
    background-color: var(--swatch-emerald-forest-mark);
  }
  .accent-swatch {
    width: 2rem;
    height: 2rem;
    padding: 0;
    border: 2px solid var(--border-muted);
    border-radius: 50%;
    cursor: pointer;
  }
  .accent-swatch.chosen {
    border-color: var(--text-strong);
    box-shadow: 0 0 0 2px var(--focus-ring);
  }
  .accent-input {
    width: 2.5rem;
    height: 2rem;
    padding: 0;
    border: 0;
    background: transparent;
  }
  .banner-preview {
    display: block;
    width: 100%;
    max-width: 480px;
    aspect-ratio: 16 / 5;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    background-position: center;
    background-size: cover;
  }
  @media (max-width: 767px) {
    .avatar-row {
      align-items: flex-start;
    }
    .avatar {
      width: 64px;
      height: 64px;
    }
  }
</style>
