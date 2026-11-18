<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { onMount, untrack } from "svelte";
  import { accentColor, avatarSource, displayName, formatBytes, initials } from "../lib/format";
  import { BANNER_MAX_BYTES, SERVED_ORIGIN } from "../lib/api";
  import { hexOf, parseHex } from "../lib/accent";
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
  } from "../lib/store";
  import { FONT_SCALES, THEMES, THEME_LABELS, appearance } from "../lib/appearance";
  import type { FontScale, Theme } from "../lib/appearance";
  import Icon from "./Icon.svelte";
  import NotificationControls from "./NotificationControls.svelte";
  import SecuritySettings from "./SecuritySettings.svelte";
  import ServerSettings from "./ServerSettings.svelte";
  import VoiceSettings from "./VoiceSettings.svelte";

  type Props = { onclose: () => void; initialTab?: Tab; onprivacy?: () => void };

  type Tab = "account" | "security" | "appearance" | "notifications" | "voice";

  const TABS: readonly Tab[] = ["account", "security", "appearance", "notifications", "voice"];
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

  let { onclose, initialTab = "account", onprivacy }: Props = $props();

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
  let tab = $state<Tab>(untrack(() => initialTab));
  let securityVisited = $state(untrack(() => initialTab) === "security");
  let tabButtons = $state<Record<Tab, HTMLButtonElement | null>>({
    account: null,
    security: null,
    appearance: null,
    notifications: null,
    voice: null,
  });

  const user = $derived($app.user);
  const account = $derived($app.account);
  const name = $derived(displayName(user));
  const picture = $derived(avatarSource(user?.avatar_url));
  const bannerPicture = $derived(avatarSource(user?.banner_url));
  const accentValue = $derived(
    accentDraft ?? ($appearance.accent === null ? "#6366f1" : hexOf($appearance.accent)),
  );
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

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  function selectTab(next: Tab): void {
    tab = next;
    if (next === "security") {
      securityVisited = true;
    }
  }

  function onTabKey(event: KeyboardEvent): void {
    const index = TABS.indexOf(tab);
    let next: Tab;
    if (event.key === "ArrowRight") {
      next = TABS[(index + 1) % TABS.length];
    } else if (event.key === "ArrowLeft") {
      next = TABS[(index + TABS.length - 1) % TABS.length];
    } else if (event.key === "Home") {
      next = TABS[0];
    } else if (event.key === "End") {
      next = TABS[TABS.length - 1];
    } else {
      return;
    }
    event.preventDefault();
    selectTab(next);
    tabButtons[next]?.focus();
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

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer les paramètres du compte" onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="account-title"
    data-testid="account-panel"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="user" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="account-title">Mon compte{user ? ` — ${user.username}` : ""}</h2>
        <p class="ui-dialog-subtitle">Profil, sécurité, apparence, notifications et voix</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    <div class="ui-tabs" role="tablist" aria-label="Sections des paramètres utilisateur">
      <button
        type="button"
        role="tab"
        class="ui-tab"
        id="settings-tab-account"
        aria-selected={tab === "account"}
        aria-controls="settings-panel-account"
        tabindex={tab === "account" ? 0 : -1}
        data-testid="settings-tab-account"
        bind:this={tabButtons.account}
        onclick={() => selectTab("account")}
        onkeydown={onTabKey}
      >
        <Icon name="user" size={16} />
        Mon compte
      </button>
      <button
        type="button"
        role="tab"
        class="ui-tab"
        id="settings-tab-security"
        aria-selected={tab === "security"}
        aria-controls="settings-panel-security"
        tabindex={tab === "security" ? 0 : -1}
        data-testid="settings-tab-security"
        bind:this={tabButtons.security}
        onclick={() => selectTab("security")}
        onkeydown={onTabKey}
      >
        <Icon name="shield-check" size={16} />
        Sécurité &amp; Confidentialité
      </button>
      <button
        type="button"
        role="tab"
        class="ui-tab"
        id="settings-tab-appearance"
        aria-selected={tab === "appearance"}
        aria-controls="settings-panel-appearance"
        tabindex={tab === "appearance" ? 0 : -1}
        data-testid="settings-tab-appearance"
        bind:this={tabButtons.appearance}
        onclick={() => selectTab("appearance")}
        onkeydown={onTabKey}
      >
        <Icon name="sparkle" size={16} />
        Apparence
      </button>
      <button
        type="button"
        role="tab"
        class="ui-tab"
        id="settings-tab-notifications"
        aria-selected={tab === "notifications"}
        aria-controls="settings-panel-notifications"
        tabindex={tab === "notifications" ? 0 : -1}
        data-testid="settings-tab-notifications"
        bind:this={tabButtons.notifications}
        onclick={() => selectTab("notifications")}
        onkeydown={onTabKey}
      >
        <Icon name="bell" size={16} />
        Notifications
      </button>
      <button
        type="button"
        role="tab"
        class="ui-tab"
        id="settings-tab-voice"
        aria-selected={tab === "voice"}
        aria-controls="settings-panel-voice"
        tabindex={tab === "voice" ? 0 : -1}
        data-testid="settings-tab-voice"
        bind:this={tabButtons.voice}
        onclick={() => selectTab("voice")}
        onkeydown={onTabKey}
      >
        <Icon name="mic" size={16} />
        Voix
      </button>
    </div>

    <div
      class="ui-dialog-body"
      role="tabpanel"
      id="settings-panel-account"
      aria-labelledby="settings-tab-account"
      hidden={tab !== "account"}
    >
      {#if loadError}
        <p class="ui-alert danger" role="alert">{loadError}</p>
      {/if}

      <fieldset class="ui-section" disabled={avatarBusy}>
        <legend>Avatar</legend>
        <div class="avatar-row">
          <span
            class="avatar"
            style:background={picture === null && user ? accentColor(user.id) : undefined}
          >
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
                <button
                  type="button"
                  class="button-quiet"
                  data-testid="avatar-remove"
                  onclick={() => void dropAvatar()}
                >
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

      <fieldset class="ui-section" disabled={avatarBusy}>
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

      <fieldset class="ui-section">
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

      {#if SERVED_ORIGIN === null}
        <ServerSettings />
      {/if}

      <form onsubmit={submitPassword}>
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

      <form onsubmit={submitDelete}>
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
              <button
                type="button"
                class="button-danger"
                data-testid="delete-confirm"
                onclick={() => void confirmDelete()}
              >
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

    <div
      class="ui-dialog-body"
      role="tabpanel"
      id="settings-panel-security"
      aria-labelledby="settings-tab-security"
      hidden={tab !== "security"}
    >
      {#if securityVisited}
        <SecuritySettings {onprivacy} />
      {/if}
    </div>

    <div
      class="ui-dialog-body"
      role="tabpanel"
      id="settings-panel-appearance"
      aria-labelledby="settings-tab-appearance"
      hidden={tab !== "appearance"}
    >
      <fieldset class="ui-section">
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
      <fieldset class="ui-section">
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
      <fieldset class="ui-section">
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
    </div>

    <div
      class="ui-dialog-body"
      role="tabpanel"
      id="settings-panel-notifications"
      aria-labelledby="settings-tab-notifications"
      hidden={tab !== "notifications"}
      data-testid="notif-settings-global"
    >
      <p class="ui-hint">
        Réglage global, appliqué à tous les serveurs et salons qui n'ont pas leur propre réglage, et
        aux messages privés (seuls « Rien » et la sourdine les concernent).
      </p>
      <NotificationControls scope="global" scopeId={null} />
    </div>

    <div
      class="ui-dialog-body"
      role="tabpanel"
      id="settings-panel-voice"
      aria-labelledby="settings-tab-voice"
      hidden={tab !== "voice"}
      data-testid="voice-settings"
    >
      <VoiceSettings />
    </div>
  </div>
</div>

<style>
  .panel {
    width: min(720px, 100%);
    height: min(740px, 100%);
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
    .panel {
      width: 100%;
      height: 100%;
    }
    .avatar-row {
      align-items: flex-start;
    }
    .avatar {
      width: 64px;
      height: 64px;
    }
  }
</style>
