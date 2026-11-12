<script lang="ts">
  import { onMount } from "svelte";
  import { accentColor, avatarSource, displayName, formatBytes, initials } from "../lib/format";
  import {
    AVATAR_MAX_BYTES,
    app,
    changeAvatar,
    changePassword,
    clearAvatar,
    deleteOwnAccount,
    loadAccount,
  } from "../lib/store";
  import SecuritySettings from "./SecuritySettings.svelte";

  type Props = { onclose: () => void };

  type Tab = "account" | "security";

  const TABS: readonly Tab[] = ["account", "security"];
  const PASSWORD_MIN = 8;
  const PASSWORD_MAX = 128;
  const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";

  let { onclose }: Props = $props();

  let loadError = $state<string | null>(null);
  let avatarBusy = $state(false);
  let avatarError = $state<string | null>(null);
  let currentPassword = $state("");
  let newPassword = $state("");
  let passwordBusy = $state(false);
  let passwordResult = $state<string | null>(null);
  let passwordError = $state<string | null>(null);
  let deletePassword = $state("");
  let confirmingDelete = $state(false);
  let deleteBusy = $state(false);
  let deleteError = $state<string | null>(null);
  let tab = $state<Tab>("account");
  let securityVisited = $state(false);
  let accountTab = $state<HTMLButtonElement | null>(null);
  let securityTab = $state<HTMLButtonElement | null>(null);

  const user = $derived($app.user);
  const account = $derived($app.account);
  const name = $derived(displayName(user));
  const picture = $derived(avatarSource(user?.avatar_url));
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
    (next === "account" ? accountTab : securityTab)?.focus();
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

<div class="overlay">
  <button type="button" class="backdrop" aria-label="Fermer les paramètres du compte" onclick={onclose}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="account-title"
    data-testid="account-panel"
  >
    <header>
      <h2 id="account-title">Mon compte{user ? ` — ${user.username}` : ""}</h2>
      <button type="button" class="ghost" onclick={onclose}>Fermer</button>
    </header>

    <div class="tabs" role="tablist" aria-label="Sections des paramètres utilisateur">
      <button
        type="button"
        role="tab"
        class="tab"
        id="settings-tab-account"
        aria-selected={tab === "account"}
        aria-controls="settings-panel-account"
        tabindex={tab === "account" ? 0 : -1}
        data-testid="settings-tab-account"
        bind:this={accountTab}
        onclick={() => selectTab("account")}
        onkeydown={onTabKey}
      >
        Mon compte
      </button>
      <button
        type="button"
        role="tab"
        class="tab"
        id="settings-tab-security"
        aria-selected={tab === "security"}
        aria-controls="settings-panel-security"
        tabindex={tab === "security" ? 0 : -1}
        data-testid="settings-tab-security"
        bind:this={securityTab}
        onclick={() => selectTab("security")}
        onkeydown={onTabKey}
      >
        Sécurité &amp; Confidentialité
      </button>
    </div>

    <div
      class="body"
      role="tabpanel"
      id="settings-panel-account"
      aria-labelledby="settings-tab-account"
      hidden={tab !== "account"}
    >
      {#if loadError}
        <p class="error" role="alert">{loadError}</p>
      {/if}

      <fieldset disabled={avatarBusy}>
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
          <div class="avatar-actions">
            <label class="file">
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
                class="secondary"
                data-testid="avatar-remove"
                onclick={() => void dropAvatar()}
              >
                Retirer l'avatar
              </button>
            {/if}
          </div>
        </div>
        <p class="hint">
          PNG, JPEG, GIF ou WebP, {formatBytes(AVATAR_MAX_BYTES)} au maximum. L'image est recadrée au
          carré (256 × 256).
        </p>
        {#if avatarError}
          <p class="error" role="alert" data-testid="avatar-error">{avatarError}</p>
        {/if}
      </fieldset>

      <fieldset>
        <legend>Stockage</legend>
        <p class="usage" data-testid="storage-usage">{usage}</p>
        {#if usedPercent !== null}
          <div
            class="meter"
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
          <p class="hint">Taille maximale d'un fichier : {formatBytes(account.max_file_bytes)}.</p>
        {/if}
      </fieldset>

      <form onsubmit={submitPassword}>
        <fieldset disabled={passwordBusy}>
          <legend>Mot de passe</legend>
          <label>
            Mot de passe actuel
            <input
              type="password"
              bind:value={currentPassword}
              autocomplete="current-password"
              required
              data-testid="password-current"
            />
          </label>
          <label>
            Nouveau mot de passe ({PASSWORD_MIN} à {PASSWORD_MAX} caractères)
            <input
              type="password"
              bind:value={newPassword}
              autocomplete="new-password"
              maxlength={PASSWORD_MAX}
              required
              data-testid="password-new"
            />
          </label>
          <p class="hint">Vos autres sessions seront déconnectées.</p>
          {#if passwordError}
            <p class="error" role="alert" data-testid="password-error">{passwordError}</p>
          {/if}
          {#if passwordResult}
            <p class="saved" role="status" data-testid="password-result">{passwordResult}</p>
          {/if}
          <div class="actions">
            <button type="submit" data-testid="password-submit">
              {passwordBusy ? "Modification…" : "Changer le mot de passe"}
            </button>
          </div>
        </fieldset>
      </form>

      <fieldset disabled={deleteBusy}>
        <legend>Supprimer le compte</legend>
        <p class="warning">
          Votre profil est anonymisé, vos sessions sont fermées et vos fichiers effacés. Transférez ou
          supprimez d'abord les serveurs dont vous êtes propriétaire.
        </p>
        <label>
          Mot de passe
          <input
            type="password"
            bind:value={deletePassword}
            autocomplete="current-password"
            data-testid="delete-password"
          />
        </label>
        {#if deleteError}
          <p class="error" role="alert" data-testid="delete-error">{deleteError}</p>
        {/if}
        <div class="actions">
          {#if confirmingDelete}
            <p class="warning" role="alert">Cette action est définitive. Confirmer la suppression ?</p>
            <button
              type="button"
              class="danger"
              data-testid="delete-confirm"
              onclick={() => void confirmDelete()}
            >
              {deleteBusy ? "Suppression…" : "Oui, supprimer mon compte"}
            </button>
            <button type="button" class="secondary" onclick={cancelDelete}>Annuler</button>
          {:else}
            <button type="button" class="danger" data-testid="delete-account" onclick={requestDelete}>
              Supprimer mon compte
            </button>
          {/if}
        </div>
      </fieldset>
    </div>

    <div
      class="body"
      role="tabpanel"
      id="settings-panel-security"
      aria-labelledby="settings-tab-security"
      hidden={tab !== "security"}
    >
      {#if securityVisited}
        <SecuritySettings />
      {/if}
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(0, 0, 0, 0.6);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 10px;
    background: #313338;
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.6);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid #1e1f22;
  }
  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 17px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tabs {
    display: flex;
    gap: 4px;
    padding: 8px 16px 0;
    border-bottom: 1px solid #1e1f22;
  }
  .tab {
    padding: 8px 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: #b5bac1;
    font-size: 14px;
    cursor: pointer;
  }
  .tab:hover {
    color: #f2f3f5;
  }
  .tab[aria-selected="true"] {
    border-bottom-color: #5865f2;
    color: #f2f3f5;
  }
  .tab:focus-visible {
    outline: 2px solid #00a8fc;
    outline-offset: -2px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow-y: auto;
  }
  .body[hidden] {
    display: none;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 12px;
    border: 1px solid #1e1f22;
    border-radius: 8px;
  }
  legend {
    padding: 0 6px;
    color: #b5bac1;
    font-size: 12px;
    text-transform: uppercase;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
  }
  input {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #1e1f22;
    color: #f2f3f5;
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
    color: #fff;
    font-size: 26px;
    font-weight: 600;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .avatar-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .file {
    position: relative;
    padding: 8px 14px;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    font-size: 14px;
    cursor: pointer;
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .actions button,
  .avatar-actions button,
  .ghost {
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  .ghost,
  button.secondary {
    flex: none;
    background: #4e5058;
  }
  button.danger {
    background: #da373c;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .usage {
    margin: 0;
    font-size: 14px;
  }
  .meter {
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background: #1e1f22;
  }
  .meter span {
    display: block;
    height: 100%;
    background: #5865f2;
  }
  .hint {
    margin: 0;
    color: #949ba4;
    font-size: 12px;
  }
  .warning {
    margin: 0;
    color: #fbe2a4;
    font-size: 13px;
  }
  .error {
    margin: 0;
    color: #f38c8f;
    font-size: 13px;
  }
  .saved {
    margin: 0;
    color: #23a559;
    font-size: 13px;
  }
</style>
