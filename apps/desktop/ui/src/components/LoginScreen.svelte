<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { SERVED_ORIGIN, serverAddressIssue } from "../lib/api";
  import { VAULT_KEY, accountsOn, readVault } from "../lib/accountVault";
  import {
    BACKUP_CODE_CHARS,
    PASSWORD_MIN_CHARS,
    TOTP_DIGITS,
    backupCode,
    issueMessage,
    loginPasswordIssue,
    passwordChecks,
    passwordIssue,
    passwordStrength,
    pastedCode,
    serverLabel,
    totpDigits,
    usernameIssue,
  } from "../lib/authForm";
  import type { AuthMode } from "../lib/authForm";
  import { DESKTOP } from "../lib/platform";
  import { accountSwitcher } from "../lib/profileModal";
  import { app, clearError, loadInstance } from "../lib/store";
  import { dismissMfaChallenge, signIn } from "../lib/accountActions";
  import Icon from "./StartIcon.svelte";

  type Props = { onprivacy?: (serverUrl: string) => void };

  let { onprivacy }: Props = $props();

  const INSTANCE_DELAY_MS = 400;
  const MOBILE_QUERY = "(max-width: 767px)";

  let baseUrl = $state(SERVED_ORIGIN ?? "");
  let username = $state("");
  let password = $state("");
  let inviteCode = $state("");
  let sheltered = $state(false);
  let totpCode = $state("");
  let useBackup = $state(false);
  let busy = $state(false);
  let mode = $state<AuthMode>("login");
  let revealed = $state(false);
  let capsLock = $state(false);
  let attempted = $state(false);
  let codeAttempted = $state(false);
  let nameTouched = $state(false);
  let secretTouched = $state(false);
  let pasted = $state(false);
  let browserOnline = $state(navigator.onLine);
  let checking = $state(false);
  let serverInput = $state<HTMLInputElement | null>(null);
  let usernameInput = $state<HTMLInputElement | null>(null);
  let passwordInput = $state<HTMLInputElement | null>(null);
  let codeInput = $state<HTMLInputElement | null>(null);
  let loginTab = $state<HTMLButtonElement | null>(null);
  let registerTab = $state<HTMLButtonElement | null>(null);
  let instanceTimer: ReturnType<typeof setTimeout> | null = null;
  const loadAlternatives = () => import("./AuthAlternatives.svelte");

  const registration = $derived($app.instance?.registration_mode ?? "open");
  const registerOpen = $derived(registration !== "closed");
  const registering = $derived(mode === "register" && registerOpen);
  const mfaChallenge = $derived($app.mfaChallenge);
  const resuming = $derived($app.token !== null && $app.user === null && !$app.error);
  const serverIssue = $derived(
    SERVED_ORIGIN !== null || baseUrl.trim() === "" ? null : serverAddressIssue(baseUrl),
  );
  const serverMissing = $derived(SERVED_ORIGIN === null && baseUrl.trim() === "");
  const host = $derived(serverLabel(SERVED_ORIGIN ?? baseUrl));
  const reachable = $derived($app.instanceReachable);
  const settled = $derived(!checking && !serverMissing && serverIssue === null);
  const trimmedName = $derived(username.trim());
  const checks = $derived(passwordChecks(password, trimmedName));
  const strength = $derived(passwordStrength(password, trimmedName));
  const nameProblem = $derived(usernameIssue(username, registering ? "register" : "login"));
  const passwordProblem = $derived.by(() => {
    if (!registering) {
      return loginPasswordIssue(password);
    }
    if (password === "") {
      return "Choisissez un mot de passe.";
    }
    const issue = passwordIssue(password, trimmedName);
    return issue === null ? null : issueMessage(issue);
  });
  const showNameProblem = $derived(nameProblem !== null && (nameTouched || attempted));
  const showPasswordProblem = $derived(passwordProblem !== null && (secretTouched || attempted));
  const codeProblem = $derived.by(() => {
    if (useBackup) {
      return backupCode(totpCode) === null
        ? `Un code de secours compte ${BACKUP_CODE_CHARS} lettres ou chiffres, par exemple abcd-efgh-ijkl-mnop.`
        : null;
    }
    return totpDigits(totpCode).length === TOTP_DIGITS
      ? null
      : `Saisissez les ${TOTP_DIGITS} chiffres affichés par votre application d'authentification.`;
  });
  const registrationLabel = $derived(
    registration === "closed" ? "Fermées" : registration === "invite_only" ? "Sur invitation" : "Ouvertes",
  );

  onMount(() => {
    baseUrl = $app.baseUrl;
    if (!window.matchMedia(MOBILE_QUERY).matches && $app.mfaChallenge === null) {
      void tick().then(() => {
        if (SERVED_ORIGIN === null && baseUrl.trim() === "") {
          serverInput?.focus();
        } else {
          usernameInput?.focus();
        }
      });
    }
  });

  onDestroy(cancelInstanceRefresh);

  $effect(() => {
    codeInput?.focus();
  });

  $effect(() => {
    if (!registerOpen && mode === "register") {
      mode = "login";
    }
  });

  function countSaved(server: string): number {
    try {
      const origin = server === "" ? window.location.origin : server;
      return accountsOn(readVault(localStorage.getItem(VAULT_KEY)), origin).length;
    } catch {
      return 0;
    }
  }

  let storageTick = $state(0);
  const savedAccounts = $derived.by(() => (storageTick >= 0 ? countSaved($app.baseUrl) : 0));
  const criteria = $derived([
    { key: "length", met: checks.length, text: `${PASSWORD_MIN_CHARS} caractères au moins` },
    { key: "distinct", met: checks.distinct, text: "Différent de votre nom d'utilisateur" },
    { key: "varied", met: checks.varied, text: "Ni répétition, ni suite, ni rangée du clavier" },
    { key: "uncommon", met: checks.uncommon, text: "Absent des mots de passe les plus courants" },
  ]);

  function dismissError(): void {
    if ($app.error) {
      clearError();
    }
  }

  function forgetChallenge(): void {
    if (mfaChallenge !== null) {
      totpCode = "";
      useBackup = false;
      dismissMfaChallenge();
    }
  }

  function cancelInstanceRefresh(): void {
    if (instanceTimer !== null) {
      clearTimeout(instanceTimer);
      instanceTimer = null;
    }
  }

  function refreshInstance(): void {
    cancelInstanceRefresh();
    const target = SERVED_ORIGIN ?? (serverAddressIssue(baseUrl) === null ? baseUrl : null);
    if (target === null) {
      checking = false;
      return;
    }
    checking = true;
    void loadInstance(target).finally(() => {
      if (!instanceTimer) {
        checking = false;
      }
    });
  }

  function onServerInput(): void {
    forgetChallenge();
    dismissError();
    cancelInstanceRefresh();
    checking = true;
    instanceTimer = setTimeout(refreshInstance, INSTANCE_DELAY_MS);
  }

  function onNameInput(): void {
    forgetChallenge();
    dismissError();
  }

  function onPasswordInput(): void {
    dismissError();
  }

  function readCaps(event: KeyboardEvent): void {
    if (typeof event.getModifierState === "function") {
      capsLock = event.getModifierState("CapsLock");
    }
  }

  function choose(next: AuthMode): void {
    if (next === mode || (next === "register" && !registerOpen)) {
      return;
    }
    mode = next;
    attempted = false;
    nameTouched = false;
    secretTouched = false;
    dismissError();
  }

  function switchTo(next: AuthMode): void {
    choose(next);
    void tick().then(() => usernameInput?.focus());
  }

  function onTabKey(event: KeyboardEvent): void {
    const keys = ["ArrowLeft", "ArrowRight", "Home", "End"];
    if (!keys.includes(event.key)) {
      return;
    }
    event.preventDefault();
    const next: AuthMode =
      event.key === "Home"
        ? "login"
        : event.key === "End"
          ? "register"
          : mode === "login"
            ? "register"
            : "login";
    choose(next);
    void tick().then(() => (mode === "login" ? loginTab : registerTab)?.focus());
  }

  async function submitCredentials(): Promise<void> {
    attempted = true;
    if (SERVED_ORIGIN === null && serverAddressIssue(baseUrl) !== null) {
      serverInput?.focus();
      return;
    }
    if (nameProblem !== null) {
      usernameInput?.focus();
      return;
    }
    if (passwordProblem !== null) {
      passwordInput?.focus();
      return;
    }
    busy = true;
    revealed = false;
    const registeringNow = registering;
    const code = registeringNow && registration === "invite_only" ? inviteCode : null;
    const signedIn = await signIn(registeringNow ? "register" : "login", baseUrl, username, password, code, null, registeringNow && sheltered);
    busy = false;
    if (signedIn) {
      password = "";
      inviteCode = "";
      return;
    }
    if ($app.mfaChallenge !== null) {
      totpCode = "";
      useBackup = false;
      codeAttempted = false;
      return;
    }
    await tick();
    passwordInput?.focus();
  }

  async function submitCode(): Promise<void> {
    codeAttempted = true;
    const code = useBackup ? backupCode(totpCode) : totpDigits(totpCode);
    if (code === null || codeProblem !== null) {
      codeInput?.focus();
      return;
    }
    busy = true;
    const signedIn = await signIn("login", baseUrl, username, password, null, code);
    busy = false;
    totpCode = "";
    pasted = false;
    codeAttempted = false;
    if (signedIn) {
      password = "";
      return;
    }
    await tick();
    codeInput?.focus();
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    if (busy) {
      return;
    }
    void (mfaChallenge !== null ? submitCode() : submitCredentials());
  }

  function onCodeInput(event: Event): void {
    const field = event.currentTarget as HTMLInputElement;
    pasted = false;
    dismissError();
    if (useBackup) {
      totpCode = field.value;
      return;
    }
    const digits = totpDigits(field.value);
    totpCode = digits;
    field.value = digits;
  }

  function onCodePaste(event: ClipboardEvent): void {
    const found = pastedCode(event.clipboardData?.getData("text") ?? "");
    if (found === null) {
      return;
    }
    event.preventDefault();
    dismissError();
    useBackup = found.kind === "backup";
    totpCode = found.value;
    pasted = true;
  }

  function toggleBackup(): void {
    useBackup = !useBackup;
    totpCode = "";
    pasted = false;
    codeAttempted = false;
    dismissError();
    codeInput?.focus();
  }

  function backToCredentials(): void {
    forgetChallenge();
    dismissError();
    codeAttempted = false;
    pasted = false;
    void tick().then(() => passwordInput?.focus());
  }

  function networkChanged(online: boolean): void {
    browserOnline = online;
    refreshInstance();
  }
</script>

<svelte:window
  onstorage={() => (storageTick += 1)}
  ononline={() => networkChanged(true)}
  onoffline={() => networkChanged(false)}
/>

<div class="auth" data-testid="auth-screen" data-rcord-protected="login">
  <div class="frame">
    <aside class="identity" aria-label="Serveur rcord" data-testid="auth-identity">
      <div class="brand">
        <span class="mark" aria-hidden="true"><Icon name="message" size={22} /></span>
        <span class="wordmark">rcord</span>
      </div>
      <p class="tagline">Votre espace de discussion, hébergé chez vous.</p>
      <dl class="instance" data-testid="auth-instance">
        <div class="row">
          <dt>Serveur</dt>
          <dd class="host" data-testid="auth-host">{host ?? "à renseigner"}</dd>
        </div>
        {#if !serverMissing && serverIssue === null}
          <div class="row">
            <dt>État</dt>
            <dd>
              <span
                class="chip"
                class:danger={settled && !reachable}
                class:success={settled && reachable && $app.instance !== null}
                data-testid="auth-reachability"
              >
                <span class="dot" aria-hidden="true"></span>
                {#if checking}
                  Vérification…
                {:else if !reachable}
                  {browserOnline ? "Injoignable" : "Hors ligne"}
                {:else}
                  {$app.instance !== null ? "En ligne" : "Vérification…"}
                {/if}
              </span>
            </dd>
          </div>
        {/if}
        {#if $app.instance !== null}
          <div class="row">
            <dt>Inscriptions</dt>
            <dd>
              <span
                class="chip"
                class:success={registration === "open"}
                class:warning={registration === "invite_only"}
                data-testid="auth-registration"
              >
                {registrationLabel}
              </span>
            </dd>
          </div>
        {/if}
      </dl>
      <ul class="facts">
        <li><Icon name="server" size={16} /><span>Messages, fichiers et vocal restent sur ce serveur.</span></li>
        <li><Icon name="lock" size={16} /><span>Conversations secrètes chiffrées de bout en bout.</span></li>
        <li><Icon name="shield-check" size={16} /><span>Double authentification par application TOTP.</span></li>
      </ul>
      <button type="button" class="privacy" data-testid="open-privacy" onclick={() => onprivacy?.(baseUrl)}>
        <Icon name="lock" size={14} />
        <span>Confidentialité &amp; Données</span>
      </button>
    </aside>

    <section class="panel" aria-labelledby="auth-title">
      {#if mfaChallenge === null}
        {#if registerOpen}
          <div class="tabs" role="tablist" aria-label="Connexion ou inscription">
            <button
              type="button"
              role="tab"
              id="auth-tab-login"
              aria-selected={!registering}
              aria-controls="auth-tabpanel"
              tabindex={registering ? -1 : 0}
              data-testid="auth-tab-login"
              bind:this={loginTab}
              onkeydown={onTabKey}
              onclick={() => choose("login")}
            >
              Connexion
            </button>
            <button
              type="button"
              role="tab"
              id="auth-tab-register"
              aria-selected={registering}
              aria-controls="auth-tabpanel"
              tabindex={registering ? 0 : -1}
              data-testid="auth-tab-register"
              bind:this={registerTab}
              onkeydown={onTabKey}
              onclick={() => choose("register")}
            >
              Inscription
            </button>
            <span class="tab-thumb" class:right={registering} aria-hidden="true"></span>
          </div>
        {/if}
        <header class="heading">
          <h1 id="auth-title">{registering ? "Créer un compte" : "Connexion"}</h1>
          <p class="lead">
            {#if registering && registration === "invite_only"}
              Les inscriptions se font sur invitation : munissez-vous du code reçu.
            {:else if registering}
              Un nom d'utilisateur et un mot de passe solide suffisent.
            {:else}
              Retrouvez vos serveurs, vos messages et vos amis.
            {/if}
          </p>
        </header>
      {:else}
        <header class="heading">
          <span class="step" aria-hidden="true"><Icon name="shield-check" size={22} /></span>
          <h1 id="auth-title">Vérification en deux étapes</h1>
          <p class="lead" data-testid="login-totp-hint">
            Le compte « {mfaChallenge} » est protégé par la double authentification.
            {useBackup
              ? "Saisissez l'un de vos codes de secours."
              : `Saisissez le code à ${TOTP_DIGITS} chiffres de votre application.`}
          </p>
        </header>
      {/if}

      <div class="feedback" class:idle={!$app.error && !resuming}>
        <div class="live" aria-live="polite" aria-atomic="true" data-testid="auth-live">
          {#if $app.error}
            <p class="error" data-testid="auth-error">
              <Icon name="alert" size={16} />
              <span>{$app.error}</span>
            </p>
          {:else if resuming}
            <p class="status" data-testid="auth-resume">Reprise de votre session…</p>
          {/if}
        </div>
        {#if $app.error}
          <button type="button" class="dismiss" aria-label="Fermer le message" data-testid="auth-error-close" onclick={clearError}>
            <Icon name="close" size={14} />
          </button>
        {/if}
      </div>

      {#if settled && !reachable}
        <div class="offline" data-testid="auth-offline">
          <Icon name="alert" size={16} />
          <span>
            {browserOnline
              ? "Le serveur ne répond pas. Vérifiez son adresse ou votre connexion."
              : "Cet appareil est hors ligne. La connexion reprendra dès le retour du réseau."}
          </span>
          {#if browserOnline}
            <button type="button" class="button-quiet ui-compact" data-testid="auth-retry" onclick={refreshInstance}>
              <Icon name="refresh" size={14} />
              Réessayer
            </button>
          {/if}
        </div>
      {/if}

      {#if mfaChallenge === null && !registering && savedAccounts > 0}
        <button
          type="button"
          class="button-secondary saved-accounts"
          data-testid="login-saved-accounts"
          onclick={() => accountSwitcher.set(true)}
        >
          <Icon name="users" size={16} />
          <span>Comptes enregistrés sur cet appareil ({savedAccounts})</span>
        </button>
      {/if}

      <div
        class="tabpanel"
        id="auth-tabpanel"
        role={registerOpen && mfaChallenge === null ? "tabpanel" : undefined}
        aria-labelledby={registerOpen && mfaChallenge === null ? (registering ? "auth-tab-register" : "auth-tab-login") : undefined}
      >
        <form novalidate onsubmit={onSubmit} data-testid="auth-form" data-mode={mfaChallenge !== null ? "totp" : mode}>
          {#if mfaChallenge === null}
            {#if SERVED_ORIGIN !== null}
              <p class="server-fixed" data-testid="login-server-fixed">
                <Icon name="server" size={14} />
                <span>Serveur : {SERVED_ORIGIN}</span>
              </p>
            {:else}
              <div class="field">
                <label for="auth-server">Adresse du serveur</label>
                <input
                  id="auth-server"
                  class="ui-field"
                  type="url"
                  bind:value={baseUrl}
                  bind:this={serverInput}
                  placeholder={DESKTOP ? "https://mon-serveur.exemple" : "http://127.0.0.1:8080"}
                  autocomplete="url"
                  autocapitalize="off"
                  spellcheck="false"
                  aria-required="true"
                  aria-invalid={serverIssue !== null || (attempted && serverMissing)}
                  aria-describedby="login-server-issue"
                  data-testid="login-server"
                  oninput={onServerInput}
                  onchange={refreshInstance}
                />
                <p
                  class="field-note"
                  class:idle={serverIssue === null && !(attempted && serverMissing) && !DESKTOP}
                  id="login-server-issue"
                  aria-live="polite"
                >
                  {#if serverIssue !== null || (attempted && serverMissing)}
                    <span class="field-error" data-testid="login-server-issue">
                      {serverIssue ?? serverAddressIssue(baseUrl)}
                    </span>
                  {:else if DESKTOP}
                    <span data-testid="login-server-hint">
                      Adresse HTTPS de votre serveur, par exemple https://pi.tailnet.ts.net. Le http:// n'est accepté
                      que pour localhost et 127.0.0.1.
                    </span>
                  {/if}
                </p>
              </div>
            {/if}

            <div class="field">
              <label for="auth-username">Nom d'utilisateur</label>
              <input
                id="auth-username"
                class="ui-field"
                type="text"
                name="username"
                bind:value={username}
                bind:this={usernameInput}
                autocomplete="username"
                autocapitalize="off"
                spellcheck="false"
                maxlength="64"
                aria-required="true"
                aria-invalid={showNameProblem}
                aria-describedby="auth-username-note"
                data-testid="login-username"
                oninput={onNameInput}
                onblur={() => (nameTouched = username !== "" || nameTouched)}
              />
              <p class="field-note" class:idle={!showNameProblem && !registering} id="auth-username-note" aria-live="polite">
                {#if showNameProblem}
                  <span class="field-error" data-testid="username-error">{nameProblem}</span>
                {:else if registering}
                  <span>2 à 32 caractères : lettres, chiffres, « _ », « - » ou « . ».</span>
                {/if}
              </p>
            </div>

            <div class="field">
              <label for="auth-password">Mot de passe</label>
              <div class="secret">
                <input
                  id="auth-password"
                  class="ui-field"
                  type={revealed ? "text" : "password"}
                  name="password"
                  bind:value={password}
                  bind:this={passwordInput}
                  autocomplete={registering ? "new-password" : "current-password"}
                  autocapitalize="off"
                  spellcheck="false"
                  aria-required="true"
                  aria-invalid={showPasswordProblem}
                  aria-describedby={registering
                    ? "auth-password-note auth-caps password-strength-label password-criteria"
                    : "auth-password-note auth-caps"}
                  data-testid="login-password"
                  oninput={onPasswordInput}
                  onkeydown={readCaps}
                  onkeyup={readCaps}
                  onblur={() => {
                    capsLock = false;
                    secretTouched = password !== "" || secretTouched;
                  }}
                />
                <button
                  type="button"
                  class="reveal"
                  aria-label={revealed ? "Masquer le mot de passe" : "Afficher le mot de passe"}
                  aria-pressed={revealed}
                  aria-controls="auth-password"
                  title={revealed ? "Masquer le mot de passe" : "Afficher le mot de passe"}
                  data-testid="password-toggle"
                  onclick={() => (revealed = !revealed)}
                >
                  <Icon name={revealed ? "eye-off" : "eye"} size={18} />
                </button>
              </div>
              <p class="caps" class:idle={!capsLock} id="auth-caps" aria-live="polite" data-testid="caps-lock" data-on={capsLock}>
                {#if capsLock}
                  <Icon name="alert" size={14} />
                  <span>La touche Verr. Maj est activée.</span>
                {/if}
              </p>
              <p class="field-note" class:idle={!showPasswordProblem} id="auth-password-note" aria-live="polite">
                {#if showPasswordProblem}
                  <span class="field-error" data-testid="password-error">{passwordProblem}</span>
                {/if}
              </p>
            </div>

            <div class="extra" class:open={registering} inert={!registering} aria-hidden={!registering}>
              <div class="extra-inner">
                <div class="strength" data-testid="password-strength" data-score={strength.score}>
                  <div
                    class="meter"
                    role="meter"
                    aria-label="Robustesse du mot de passe"
                    aria-valuemin={0}
                    aria-valuemax={4}
                    aria-valuenow={strength.score}
                    aria-valuetext={strength.label === "" ? "Aucun mot de passe" : strength.label}
                  >
                    {#each [1, 2, 3, 4] as level (level)}
                      <span class="bar" class:lit={strength.score >= level} data-level={strength.score}></span>
                    {/each}
                  </div>
                  <span class="strength-label" id="password-strength-label">
                    Robustesse : <strong>{strength.label === "" ? "—" : strength.label}</strong>
                  </span>
                </div>
                <ul class="criteria" id="password-criteria" data-testid="password-policy" aria-label="Critères du mot de passe">
                  {#each criteria as criterion (criterion.key)}
                    <li class:met={criterion.met} data-testid={`criterion-${criterion.key}`} data-met={criterion.met}>
                      <Icon name={criterion.met ? "check" : "dot"} size={14} />
                      <span>{criterion.text}</span>
                      <span class="sr-only">{criterion.met ? "(respecté)" : "(pas encore respecté)"}</span>
                    </li>
                  {/each}
                </ul>
                {#if registering}
                  {#await import("./ShelterChoice.svelte") then loaded}
                    <loaded.default bind:checked={sheltered} />
                  {:catch}
                    <p class="field-note">Le choix « compte protégé » n'a pas pu être chargé : il reste disponible dans Confidentialité.</p>
                  {/await}
                {/if}
                {#if registration === "invite_only"}
                  <div class="field">
                    <label for="auth-invite">Code d'invitation</label>
                    <input
                      id="auth-invite"
                      class="ui-field"
                      type="text"
                      bind:value={inviteCode}
                      autocomplete="off"
                      autocapitalize="off"
                      spellcheck="false"
                      maxlength="64"
                      data-testid="register-invite"
                    />
                  </div>
                {/if}
              </div>
            </div>

            <button
              type="submit"
              class="button-primary submit"
              disabled={busy}
              aria-busy={busy}
              data-testid={registering ? "register-submit" : "login-submit"}
            >
              {#if busy}
                {registering ? "Création du compte…" : "Connexion…"}
              {:else}
                {registering ? "Créer mon compte" : "Se connecter"}
              {/if}
            </button>

            {#if !registering && settled && reachable}
              {#await loadAlternatives() then loaded}
                <loaded.default server={SERVED_ORIGIN ?? baseUrl} disabled={busy} />
              {:catch}
                <p class="aside" data-testid="auth-alternatives-offline">Autres méthodes de connexion indisponibles hors ligne.</p>
              {/await}
            {/if}
            {#if !registerOpen}
              <p class="aside" data-testid="registration-closed">Les inscriptions sont fermées sur ce serveur.</p>
            {:else if registering}
              <p class="aside">
                Déjà un compte ?
                <button type="button" class="inline" data-testid="switch-login" onclick={() => switchTo("login")}>
                  Se connecter
                </button>
              </p>
            {:else}
              <p class="aside">
                Pas encore de compte ?
                <button type="button" class="inline" data-testid="switch-register" onclick={() => switchTo("register")}>
                  Créer un compte
                </button>
              </p>
            {/if}
          {:else}
            <div class="field">
              <label for="auth-code">{useBackup ? "Code de secours" : "Code de vérification"}</label>
              <input
                id="auth-code"
                class="ui-field code"
                class:backup={useBackup}
                type="text"
                name="one-time-code"
                value={totpCode}
                bind:this={codeInput}
                inputmode={useBackup ? "text" : "numeric"}
                autocomplete="one-time-code"
                autocapitalize="off"
                spellcheck="false"
                maxlength={useBackup ? 24 : 32}
                placeholder={useBackup ? "abcd-efgh-ijkl-mnop" : "000000"}
                aria-required="true"
                aria-invalid={codeAttempted && codeProblem !== null}
                aria-describedby="auth-code-note"
                data-testid="login-totp"
                oninput={onCodeInput}
                onpaste={onCodePaste}
              />
              <p class="field-note" id="auth-code-note" aria-live="polite">
                {#if codeAttempted && codeProblem !== null}
                  <span class="field-error" data-testid="totp-error">{codeProblem}</span>
                {:else if pasted}
                  <span data-testid="totp-pasted">Code collé : validez avec Entrée.</span>
                {:else}
                  <span>Collez le code tel quel : espaces et tirets sont ignorés.</span>
                {/if}
              </p>
            </div>
            <button type="submit" class="button-primary submit" disabled={busy} aria-busy={busy} data-testid="login-submit">
              {busy ? "Vérification…" : "Vérifier"}
            </button>
            <div class="totp-actions">
              <button type="button" class="inline" data-testid="totp-back" onclick={backToCredentials}>
                <Icon name="arrow-left" size={14} />
                Retour
              </button>
              <button type="button" class="inline" data-testid="totp-mode" onclick={toggleBackup}>
                {useBackup ? "Utiliser l'application d'authentification" : "Utiliser un code de secours"}
              </button>
            </div>
          {/if}
        </form>
      </div>
    </section>
  </div>
</div>

<style>
  .auth {
    position: relative;
    display: flex;
    grid-column: 1 / -1;
    align-items: flex-start;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    min-height: 0;
    padding: 32px 24px;
    overflow-y: auto;
    isolation: isolate;
    background-color: var(--rcord-surface-rail);
    background-image:
      radial-gradient(56rem 36rem at 10% -10%, var(--rcord-bg-accent-faint), transparent 70%),
      radial-gradient(44rem 30rem at 100% 110%, var(--rcord-bg-accent-faint), transparent 70%);
  }
  .auth::before {
    position: absolute;
    inset: 0;
    z-index: -1;
    background-image:
      linear-gradient(var(--rcord-border-faint) 1px, transparent 1px),
      linear-gradient(90deg, var(--rcord-border-faint) 1px, transparent 1px);
    background-position: -1px -1px;
    background-size: 32px 32px;
    content: "";
    pointer-events: none;
    mask-image: radial-gradient(ellipse 70% 60% at 50% 45%, #000 30%, transparent 100%);
  }
  :global(:root[data-rcord-contrast="high"]) .auth::before {
    display: none;
  }
  .frame {
    display: grid;
    grid-template-columns: minmax(0, 18rem) minmax(0, 26rem);
    box-sizing: border-box;
    margin: max(0px, calc(50dvh - 32px - 21rem)) auto 0;
    overflow: hidden;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-main);
    box-shadow: var(--rcord-shadow-md);
  }
  .identity {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
    padding: 32px 28px;
    border-right: 1px solid var(--rcord-divider);
    background-color: var(--rcord-surface-sidebar);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-accent);
    background-image: var(--rcord-accent-gradient);
    color: var(--rcord-text-on-accent);
  }
  .wordmark {
    color: var(--rcord-text-strong);
    font-size: 1.375rem;
    font-weight: 800;
    letter-spacing: -0.02em;
  }
  .tagline {
    margin: -8px 0 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-md);
    line-height: var(--rcord-line-height-normal);
  }
  .instance {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 0;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-main);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
    padding: 8px 12px;
  }
  .row + .row {
    border-top: 1px solid var(--rcord-border-subtle);
  }
  dt {
    flex: none;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
  }
  dd {
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    text-align: right;
  }
  .host {
    overflow: hidden;
    font-family: var(--rcord-font-mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
    white-space: nowrap;
  }
  .chip .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background-color: var(--rcord-text-muted);
  }
  .chip.success {
    border-color: transparent;
    background-color: var(--rcord-bg-success-soft);
    color: var(--rcord-text-success);
  }
  .chip.success .dot {
    background-color: var(--rcord-text-success);
  }
  .chip.warning {
    border-color: transparent;
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-warning);
  }
  .chip.danger {
    border-color: transparent;
    background-color: var(--rcord-bg-danger-soft);
    color: var(--rcord-text-danger);
  }
  .chip.danger .dot {
    background-color: var(--rcord-text-danger);
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .facts li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-md);
    line-height: var(--rcord-line-height-tight);
  }
  .facts li :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--rcord-text-accent);
  }
  .privacy {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 6px;
    margin-top: auto;
    padding: 6px 8px;
    margin-left: -8px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-link);
    font: inherit;
    font-size: var(--rcord-font-size-md);
    cursor: pointer;
  }
  .privacy:hover {
    text-decoration: underline;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    padding: 32px;
  }
  .tabs {
    position: relative;
    display: grid;
    grid-template-columns: 1fr 1fr;
    padding: 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .tabs [role="tab"] {
    position: relative;
    z-index: 1;
    min-height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-muted);
    font: inherit;
    font-size: var(--rcord-font-size-base);
    font-weight: 600;
    cursor: pointer;
    transition: color var(--rcord-transition);
  }
  .tabs [role="tab"]:hover {
    color: var(--rcord-text-strong);
  }
  .tabs [role="tab"][aria-selected="true"] {
    color: var(--rcord-text-strong);
  }
  .tab-thumb {
    position: absolute;
    top: 4px;
    bottom: 4px;
    left: 4px;
    width: calc(50% - 4px);
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-raised);
    box-shadow: var(--rcord-shadow-sm);
    transition: transform var(--rcord-transition);
  }
  .tab-thumb.right {
    transform: translateX(100%);
  }
  .heading {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .step {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    margin-bottom: 8px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-tint);
    color: var(--rcord-text-accent);
  }
  h1 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: 1.5rem;
    font-weight: 800;
    letter-spacing: -0.02em;
    line-height: var(--rcord-line-height-tight);
  }
  .lead {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-base);
    line-height: var(--rcord-line-height-normal);
  }
  .feedback {
    position: relative;
  }
  .live {
    flex: 1;
    min-width: 0;
  }
  .feedback.idle {
    margin-top: -16px;
  }
  .error,
  .status {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--rcord-radius-md);
    font-size: var(--rcord-font-size-md);
    line-height: var(--rcord-line-height-normal);
  }
  .error {
    padding-right: 44px;
    border: 1px solid var(--rcord-danger-line);
    background-color: var(--rcord-bg-danger-soft);
    color: var(--rcord-text-strong);
  }
  .error :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--rcord-text-danger);
  }
  .status {
    border: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-accent-faint);
    color: var(--rcord-text-strong);
  }
  .dismiss {
    position: absolute;
    top: 5px;
    right: 6px;
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .dismiss:hover {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong);
  }
  .offline {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
  }
  .offline > span {
    flex: 1;
    min-width: 12rem;
  }
  .offline > :global(svg) {
    flex: none;
    color: var(--rcord-text-warning);
  }
  .saved-accounts {
    width: 100%;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  label {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: 700;
  }
  .ui-field {
    min-height: 2.75rem;
    font-size: var(--rcord-font-size-base);
  }
  .ui-field:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
    box-shadow: 0 0 0 4px var(--rcord-state-focus-glow);
  }
  .ui-field[aria-invalid="true"] {
    border-color: var(--rcord-danger-line);
  }
  .field-note,
  .caps {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    line-height: var(--rcord-line-height-normal);
  }
  .field-note.idle,
  .caps.idle {
    margin-top: -6px;
  }
  .field-error {
    color: var(--rcord-text-danger);
    font-weight: 600;
  }
  .caps {
    color: var(--rcord-text-warning);
    font-weight: 600;
  }
  .caps :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .secret {
    position: relative;
    display: flex;
  }
  .secret .ui-field {
    padding-right: 2.75rem;
  }
  .reveal {
    position: absolute;
    top: 50%;
    right: 4px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-muted);
    cursor: pointer;
    transform: translateY(-50%);
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .reveal:hover,
  .reveal[aria-pressed="true"] {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong);
  }
  .extra {
    display: grid;
    grid-template-rows: 0fr;
    margin-top: -14px;
    transition:
      grid-template-rows var(--rcord-transition),
      margin-top var(--rcord-transition);
  }
  .extra.open {
    grid-template-rows: 1fr;
    margin-top: 0;
  }
  .extra-inner {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    overflow: hidden;
  }
  .strength {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .meter {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 4px;
  }
  .bar {
    height: 4px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-border-muted);
    transition: background-color var(--rcord-transition);
  }
  .bar.lit[data-level="1"] {
    background-color: var(--rcord-text-danger);
  }
  .bar.lit[data-level="2"] {
    background-color: var(--rcord-text-warning);
  }
  .bar.lit[data-level="3"],
  .bar.lit[data-level="4"] {
    background-color: var(--rcord-text-success);
  }
  .strength-label {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .strength-label strong {
    color: var(--rcord-text-strong);
  }
  .criteria {
    display: grid;
    grid-template-columns: 1fr;
    gap: 4px;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    list-style: none;
  }
  .criteria li {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .criteria li :global(svg) {
    flex: none;
  }
  .criteria li.met {
    color: var(--rcord-text-normal);
  }
  .criteria li.met :global(svg) {
    color: var(--rcord-text-success);
  }
  .submit {
    width: 100%;
    min-height: 2.75rem;
    font-size: var(--rcord-font-size-base);
  }
  .aside {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-md);
    text-align: center;
  }
  .inline {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px;
    border: 0;
    border-radius: var(--rcord-radius-xs);
    background: none;
    color: var(--rcord-text-link);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .inline:hover {
    text-decoration: underline;
  }
  .server-fixed {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .code {
    font-family: var(--rcord-font-mono);
    font-size: 1.375rem;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.4em;
    text-align: center;
  }
  .code.backup {
    font-size: 1rem;
    letter-spacing: 0.08em;
  }
  .code::placeholder {
    color: var(--rcord-text-faint);
    opacity: 0.6;
  }
  .totp-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: var(--rcord-font-size-md);
  }
  @media (prefers-reduced-motion: reduce) {
    .tab-thumb,
    .extra,
    .bar,
    .reveal {
      transition: none;
    }
  }
  @media (max-width: 860px) {
    .frame {
      grid-template-columns: minmax(0, 28rem);
    }
    .identity {
      gap: 14px;
      padding: 20px 24px;
      border-right: 0;
      border-bottom: 1px solid var(--rcord-divider);
    }
    .facts,
    .tagline {
      display: none;
    }
    .privacy {
      margin-top: 0;
    }
    .panel {
      padding: 24px;
    }
  }
  @media (max-width: 767px) {
    .auth {
      padding: 0;
    }
    .frame {
      width: 100%;
      min-height: 100%;
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto 1fr;
      margin: 0;
      border: 0;
      border-radius: 0;
      box-shadow: none;
    }
    .identity {
      padding: 16px;
    }
    .panel {
      padding: 20px 16px 24px;
    }
    .ui-field,
    .submit,
    .tabs [role="tab"] {
      min-height: 44px;
    }
    .reveal,
    .dismiss {
      width: 44px;
      height: 44px;
    }
    .dismiss {
      top: 0;
      right: 0;
    }
    .error {
      box-sizing: border-box;
      min-height: 44px;
      padding-right: 52px;
    }
    .reveal {
      right: 0;
    }
    .inline,
    .privacy {
      min-height: 44px;
    }
  }
</style>
