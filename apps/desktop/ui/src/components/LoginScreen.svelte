<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { SERVED_ORIGIN, serverAddressIssue } from "../lib/api";
  import { VAULT_KEY, accountsOn, readVault } from "../lib/accountVault";
  import { DESKTOP } from "../lib/platform";
  import { accountSwitcher } from "../lib/profileModal";
  import { app, clearError, dismissMfaChallenge, loadInstance, signIn } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { onprivacy?: (serverUrl: string) => void };

  let { onprivacy }: Props = $props();

  let baseUrl = $state(SERVED_ORIGIN ?? "");
  let username = $state("");
  let password = $state("");
  let inviteCode = $state("");
  let totpCode = $state("");
  let totpInput = $state<HTMLInputElement | null>(null);
  let busy = $state(false);
  let intent = $state<"login" | "register">("login");
  let instanceTimer: ReturnType<typeof setTimeout> | null = null;

  const INSTANCE_DELAY_MS = 400;

  const serverIssue = $derived(
    SERVED_ORIGIN !== null || baseUrl.trim() === "" ? null : serverAddressIssue(baseUrl),
  );
  const registration = $derived($app.instance?.registration_mode ?? "open");
  const mfaChallenge = $derived($app.mfaChallenge);
  const resuming = $derived($app.token !== null && $app.user === null && !$app.error);

  onMount(() => {
    baseUrl = $app.baseUrl;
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
    if (serverAddressIssue(baseUrl) === null) {
      void loadInstance(baseUrl);
    }
  }

  function scheduleInstanceRefresh(): void {
    cancelInstanceRefresh();
    instanceTimer = setTimeout(refreshInstance, INSTANCE_DELAY_MS);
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

  function aim(next: "login" | "register"): void {
    intent = next;
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    const submitter = event.submitter;
    const registering =
      registration !== "closed" &&
      submitter instanceof HTMLButtonElement &&
      submitter.value === "register";
    void submit(registering ? "register" : "login");
  }

  function countSaved(): number {
    try {
      const server = $app.baseUrl === "" ? window.location.origin : $app.baseUrl;
      return accountsOn(readVault(localStorage.getItem(VAULT_KEY)), server).length;
    } catch {
      return 0;
    }
  }

  let savedCount = $state(countSaved());
</script>

<svelte:window onstorage={() => (savedCount = countSaved())} />

<div class="auth" id="members-drawer" data-testid="members-drawer">
  <section class="settings ui-card" aria-labelledby="auth-title">
    <header class="brand">
      <span class="mark" aria-hidden="true"><Icon name="message" size={26} /></span>
      <div class="brand-text">
        <h1 id="auth-title">rcord</h1>
        <p class="tagline">Votre espace de discussion, hébergé chez vous.</p>
      </div>
    </header>

    {#if $app.error}
      <p class="error" role="alert" data-testid="auth-error">
        <span>{$app.error}</span>
        <button type="button" class="ghost" onclick={clearError}>Fermer</button>
      </p>
    {:else if resuming}
      <p class="status resume" role="status">Reprise de votre session…</p>
    {/if}

    {#if savedCount > 0}
      <button
        type="button"
        class="button-secondary saved-accounts"
        data-testid="login-saved-accounts"
        onclick={() => accountSwitcher.set(true)}
      >
        <Icon name="users" size={16} />
        <span>Comptes enregistrés sur cet appareil ({savedCount})</span>
      </button>
    {/if}

    <form onsubmit={onSubmit}>
      {#if SERVED_ORIGIN !== null}
        <p class="server-fixed" data-testid="login-server-fixed">
          <Icon name="server" size={14} />
          <span>Serveur : {SERVED_ORIGIN}</span>
        </p>
      {:else}
        <label>
          Serveur
          <input
            class="ui-field"
            type="url"
            bind:value={baseUrl}
            placeholder={DESKTOP ? "https://mon-serveur.exemple" : "http://127.0.0.1:8080"}
            autocomplete="url"
            autocapitalize="off"
            spellcheck="false"
            required
            aria-invalid={serverIssue !== null}
            aria-describedby={serverIssue !== null ? "login-server-issue" : undefined}
            data-testid="login-server"
            oninput={onServerInput}
            onchange={refreshInstance}
          />
        </label>
        {#if serverIssue !== null}
          <p class="ui-alert warning" id="login-server-issue" role="status" data-testid="login-server-issue">
            {serverIssue}
          </p>
        {/if}
        {#if DESKTOP}
          <p class="status" data-testid="login-server-hint">
            Adresse HTTPS de votre serveur rcord, par exemple https://pi.tailnet.ts.net. Le http:// n'est
            accepté que pour localhost et 127.0.0.1. L'adresse reste mémorisée sur ce poste.
          </p>
        {/if}
      {/if}
      <label>
        Nom d'utilisateur
        <input
          class="ui-field"
          type="text"
          name="username"
          bind:value={username}
          autocomplete="username"
          autocapitalize="off"
          spellcheck="false"
          required
          data-testid="login-username"
          oninput={forgetChallenge}
        />
      </label>
      <label>
        Mot de passe
        <input
          class="ui-field"
          type="password"
          name="password"
          bind:value={password}
          autocomplete={intent === "register" ? "new-password" : "current-password"}
          required
          data-testid="login-password"
          onfocus={() => (intent = "login")}
        />
      </label>
      <p class="ui-hint" data-testid="password-policy">
        Nouveau compte : 12 caractères au moins, ni mot de passe courant, ni suite ; s'il reprend votre nom
        d'utilisateur, ajoutez-y au moins 6 autres lettres ou chiffres.
      </p>
      {#if mfaChallenge !== null}
        <label>
          Code 2FA ou code de secours
          <input
            class="ui-field"
            type="text"
            name="one-time-code"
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
            class="ui-field"
            type="text"
            bind:value={inviteCode}
            autocomplete="off"
            maxlength="64"
            data-testid="register-invite"
          />
        </label>
      {/if}
      <div class="actions">
        <button
          type="submit"
          name="intent"
          value="login"
          class="button-primary"
          disabled={busy}
          data-testid="login-submit"
          onpointerdown={() => aim("login")}
          onfocus={() => aim("login")}
        >
          Connexion
        </button>
        {#if registration !== "closed"}
          <button
            type="submit"
            name="intent"
            value="register"
            formnovalidate
            class="button-quiet"
            disabled={busy || username.trim() === "" || password === ""}
            data-testid="register-submit"
            onpointerdown={() => aim("register")}
            onfocus={() => aim("register")}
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
        <Icon name="lock" size={14} />
        <span>Confidentialité &amp; Données</span>
      </button>
    </form>
  </section>
</div>

<style>
  .saved-accounts {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
  }
  .auth {
    display: flex;
    grid-column: 1 / -1;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    min-height: 0;
    padding: 24px 16px;
    overflow-y: auto;
    background-color: var(--surface-rail);
    background-image:
      radial-gradient(42rem 28rem at 12% -8%, var(--glow-brand), transparent 70%),
      radial-gradient(36rem 26rem at 96% 108%, var(--bg-accent-soft), transparent 70%);
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
    box-sizing: border-box;
    width: min(26rem, 100%);
    margin: auto;
    padding: 28px;
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    font-size: 0.8125rem;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 3rem;
    height: 3rem;
    border-radius: 15px;
    background-color: var(--accent);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    box-shadow: 0 8px 22px var(--glow-brand);
  }
  .brand-text {
    min-width: 0;
  }
  h1 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.5rem;
    font-weight: 800;
    letter-spacing: -0.02em;
    line-height: 1.15;
  }
  .tagline {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .ui-field {
    min-height: 2.5rem;
    font-size: 0.875rem;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  .actions button {
    flex: 1;
    min-height: 2.5rem;
  }
  .status {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .server-fixed {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .resume {
    color: var(--text-accent);
  }
  .error {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-md);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
  }
  .ghost {
    flex: none;
    padding: 0 4px;
    border: 0;
    background-color: transparent;
    color: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .link {
    display: inline-flex;
    align-items: center;
    align-self: center;
    justify-content: center;
    gap: 6px;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-link);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  @media (max-width: 767px) {
    .auth {
      align-items: flex-start;
      padding: 12px;
    }
    .settings {
      gap: 12px;
      padding: 18px 16px;
    }
    form {
      gap: 10px;
    }
    .ui-field,
    .actions button {
      min-height: 44px;
    }
  }
</style>
