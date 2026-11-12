<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    app,
    clearError,
    dismissMfaChallenge,
    enableNotifications,
    loadInstance,
    restoreSession,
    setNotificationPreference,
    setPresenceStatus,
    signIn,
    signOut,
    testNotificationSound,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import { PRESENCE_LABELS, isPresenceChoice } from "../lib/preferences";

  type Props = {
    onaccount?: () => void;
    onadmin?: () => void;
    onprivacy?: (serverUrl: string) => void;
  };

  let { onaccount, onadmin, onprivacy }: Props = $props();

  let baseUrl = $state("http://127.0.0.1:8080");
  let username = $state("");
  let password = $state("");
  let inviteCode = $state("");
  let totpCode = $state("");
  let totpInput = $state<HTMLInputElement | null>(null);
  let busy = $state(false);
  let instanceTimer: ReturnType<typeof setTimeout> | null = null;

  const INSTANCE_DELAY_MS = 400;
  const PRESENCE_ORDER: readonly PresenceStatus[] = ["online", "idle", "dnd", "offline"];

  const registration = $derived($app.instance?.registration_mode ?? "open");
  const mfaChallenge = $derived($app.mfaChallenge);

  const statusLabel = $derived(
    $app.gatewayStatus === "online"
      ? "connecté"
      : $app.gatewayStatus === "connecting"
        ? "connexion…"
        : "hors ligne",
  );

  const permission = $derived($app.notifications.permission);
  const permissionLabel = $derived(
    permission === "granted"
      ? "autorisées"
      : permission === "denied"
        ? "bloquées par le navigateur"
        : permission === "unsupported"
          ? "non prises en charge"
          : "non autorisées",
  );

  const signedOut = $derived($app.user === null);
  const serverUrl = $derived($app.baseUrl);

  onMount(() => {
    const restoring = restoreSession();
    baseUrl = $app.baseUrl;
    void restoring;
  });

  $effect(() => {
    if (signedOut) {
      void loadInstance(serverUrl);
    }
  });

  $effect(() => {
    totpInput?.focus();
  });

  onDestroy(cancelInstanceRefresh);

  function forgetChallenge(): void {
    if (mfaChallenge !== null) {
      totpCode = "";
      dismissMfaChallenge();
    }
  }

  function onServerInput(): void {
    forgetChallenge();
    scheduleInstanceRefresh();
  }

  function cancelInstanceRefresh(): void {
    if (instanceTimer !== null) {
      clearTimeout(instanceTimer);
      instanceTimer = null;
    }
  }

  function refreshInstance(): void {
    cancelInstanceRefresh();
    void loadInstance(baseUrl);
  }

  function scheduleInstanceRefresh(): void {
    cancelInstanceRefresh();
    instanceTimer = setTimeout(refreshInstance, INSTANCE_DELAY_MS);
  }

  function toggleDesktop(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    if (input.checked && permission === "default") {
      void enableNotifications();
    } else {
      setNotificationPreference("desktop", input.checked);
    }
  }

  function pickPresence(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    if (isPresenceChoice(value)) {
      setPresenceStatus(value);
    }
  }

  function toggleSound(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    setNotificationPreference("sound", input.checked);
    if (input.checked) {
      void testNotificationSound();
    }
  }

  async function submit(mode: "login" | "register"): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const code = mode === "register" && registration === "invite_only" ? inviteCode : null;
    const totp = mode === "login" && mfaChallenge !== null ? totpCode : null;
    const signedIn = await signIn(mode, baseUrl, username, password, code, totp);
    busy = false;
    if (signedIn) {
      password = "";
      inviteCode = "";
    }
    totpCode = "";
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void submit("login");
  }
</script>

<section class="settings">
  {#if $app.error}
    <p class="error" role="alert" data-testid={$app.user ? "app-error" : "auth-error"}>
      <span>{$app.error}</span>
      <button type="button" class="ghost" onclick={clearError}>Fermer</button>
    </p>
  {/if}

  {#if $app.user}
    <p class="who">Connecté en tant que <strong>{$app.user.username}</strong></p>
    <p class="status">Temps réel : {statusLabel}</p>
    <label class="presence">
      <span class="presence-label">
        <span class={`dot ${$app.selfStatus}`} aria-hidden="true"></span>
        Statut
      </span>
      <select data-testid="status-select" value={$app.selfStatus} onchange={pickPresence}>
        {#each PRESENCE_ORDER as status (status)}
          <option value={status} data-testid={`status-${status}`}>{PRESENCE_LABELS[status]}</option>
        {/each}
      </select>
    </label>
    {#if $app.selfStatus === "dnd"}
      <p class="dnd" data-testid="dnd-notice">Ne pas déranger : aucun son ni notification.</p>
    {/if}
    <div class="actions panels">
      <button type="button" class="secondary" data-testid="open-settings" onclick={() => onaccount?.()}>
        Mon compte
      </button>
      {#if $app.isInstanceAdmin}
        <button type="button" class="secondary" data-testid="open-admin" onclick={() => onadmin?.()}>
          Administration
        </button>
      {/if}
    </div>
    <fieldset class="notifications">
      <legend>Notifications</legend>
      <p class="status">Notifications du système : {permissionLabel}</p>
      {#if permission === "default"}
        <button type="button" class="secondary" onclick={() => void enableNotifications()}>
          Activer les notifications
        </button>
      {/if}
      <label class="check">
        <input
          type="checkbox"
          checked={$app.notifications.desktop && permission === "granted"}
          disabled={permission === "denied" || permission === "unsupported"}
          onchange={toggleDesktop}
        />
        Notifier les mentions et les messages privés
      </label>
      <label class="check">
        <input type="checkbox" checked={$app.notifications.sound} onchange={toggleSound} />
        Jouer un son
      </label>
    </fieldset>
    <button type="button" onclick={() => void signOut()}>Déconnexion</button>
  {:else}
    <form onsubmit={onSubmit}>
      <label>
        Serveur
        <input
          type="url"
          bind:value={baseUrl}
          placeholder="http://127.0.0.1:8080"
          required
          oninput={onServerInput}
          onchange={refreshInstance}
        />
      </label>
      <label>
        Nom d'utilisateur
        <input
          type="text"
          bind:value={username}
          autocomplete="username"
          required
          data-testid="login-username"
          oninput={forgetChallenge}
        />
      </label>
      <label>
        Mot de passe
        <input
          type="password"
          bind:value={password}
          autocomplete="current-password"
          required
          data-testid="login-password"
        />
      </label>
      {#if mfaChallenge !== null}
        <label>
          Code 2FA ou code de secours
          <input
            type="text"
            bind:value={totpCode}
            bind:this={totpInput}
            autocomplete="one-time-code"
            autocapitalize="off"
            spellcheck="false"
            maxlength="64"
            required
            data-testid="login-totp"
          />
        </label>
        <p class="status" data-testid="login-totp-hint">
          Le compte « {mfaChallenge} » est protégé par la double authentification : saisissez le code
          à 6 chiffres de votre application ou l'un de vos codes de secours.
        </p>
      {/if}
      {#if registration === "invite_only"}
        <label>
          Code d'invitation (inscription)
          <input
            type="text"
            bind:value={inviteCode}
            autocomplete="off"
            maxlength="64"
            data-testid="register-invite"
          />
        </label>
      {/if}
      <div class="actions">
        <button type="submit" disabled={busy} data-testid="login-submit">Connexion</button>
        {#if registration !== "closed"}
          <button
            type="button"
            class="secondary"
            disabled={busy || username.trim() === "" || password === ""}
            data-testid="register-submit"
            onclick={() => void submit("register")}
          >
            Inscription
          </button>
        {/if}
      </div>
      {#if registration === "closed"}
        <p class="status" data-testid="registration-closed">
          Les inscriptions sont fermées sur ce serveur.
        </p>
      {:else if registration === "invite_only"}
        <p class="status">Inscription sur invitation uniquement.</p>
      {/if}
      <button type="button" class="link" data-testid="open-privacy" onclick={() => onprivacy?.(baseUrl)}>
        Confidentialité &amp; Données
      </button>
    </form>
  {/if}
</section>

<style>
  .settings {
    padding: 12px;
    border-top: 1px solid var(--border-faint);
    font-size: 0.8125rem;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
  }
  input {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-input);
    color: inherit;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions.panels {
    flex-wrap: wrap;
    margin: 0 0 8px;
  }
  button {
    flex: 1;
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.secondary {
    background: var(--button-secondary-bg);
  }
  button.ghost {
    flex: none;
    padding: 2px 6px;
    background: transparent;
    color: inherit;
    text-decoration: underline;
  }
  button.link {
    flex: none;
    padding: 6px;
    background: transparent;
    color: var(--text-link);
    text-decoration: underline;
  }
  .error {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin: 0 0 8px;
    padding: 8px;
    border-radius: 6px;
    background: var(--bg-danger-soft);
  }
  .notifications {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 8px;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
  }
  .notifications legend {
    padding: 0 4px;
    color: var(--text-muted);
    font-size: 0.6875rem;
    text-transform: uppercase;
  }
  .notifications .status {
    margin: 0;
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
  }
  .check input {
    padding: 0;
  }
  .who,
  .status {
    margin: 0 0 8px;
  }
  .presence {
    margin: 0 0 8px;
  }
  .presence-label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .presence select {
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-strong);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--status-offline);
  }
  .dot.online {
    background: var(--status-online);
  }
  .dot.idle {
    background: var(--status-idle);
  }
  .dot.dnd {
    background: var(--status-dnd);
  }
  .dnd {
    margin: 0 0 8px;
    color: var(--text-danger);
  }
  .status {
    color: var(--text-muted);
  }
</style>
