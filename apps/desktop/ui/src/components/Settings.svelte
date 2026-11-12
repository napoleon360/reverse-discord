<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    app,
    clearError,
    enableNotifications,
    loadInstance,
    restoreSession,
    setNotificationPreference,
    signIn,
    signOut,
    testNotificationSound,
  } from "../lib/store";

  type Props = { onaccount?: () => void; onadmin?: () => void };

  let { onaccount, onadmin }: Props = $props();

  let baseUrl = $state("http://127.0.0.1:8080");
  let username = $state("");
  let password = $state("");
  let inviteCode = $state("");
  let busy = $state(false);
  let instanceTimer: ReturnType<typeof setTimeout> | null = null;

  const INSTANCE_DELAY_MS = 400;

  const registration = $derived($app.instance?.registration_mode ?? "open");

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

  onDestroy(cancelInstanceRefresh);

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
    const signedIn = await signIn(mode, baseUrl, username, password, code);
    busy = false;
    if (signedIn) {
      password = "";
      inviteCode = "";
    }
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
          oninput={scheduleInstanceRefresh}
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
    </form>
  {/if}
</section>

<style>
  .settings {
    padding: 12px;
    border-top: 1px solid #2b2d31;
    font-size: 13px;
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
    color: #b5bac1;
  }
  input {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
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
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.secondary {
    background: #4e5058;
  }
  button.ghost {
    flex: none;
    padding: 2px 6px;
    background: transparent;
    text-decoration: underline;
  }
  .error {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin: 0 0 8px;
    padding: 8px;
    border-radius: 6px;
    background: #5c2b2e;
  }
  .notifications {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 8px;
    padding: 8px;
    border: 1px solid #1e1f22;
    border-radius: 6px;
  }
  .notifications legend {
    padding: 0 4px;
    color: #b5bac1;
    font-size: 11px;
    text-transform: uppercase;
  }
  .notifications .status {
    margin: 0;
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    color: #dbdee1;
  }
  .check input {
    padding: 0;
  }
  .who,
  .status {
    margin: 0 0 8px;
  }
  .status {
    color: #b5bac1;
  }
</style>
