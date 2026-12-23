<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import {
    finishPasskeyLogin,
    qrPoll,
    qrStart,
    qrWithdraw,
    requestReset,
    startPasskeyLogin,
  } from "../lib/accountApi";
  import type { QrStart, QrState } from "../lib/accountApi";
  import { enterPasswordless, useServer } from "../lib/accountActions";
  import { passkeyFailure, passkeysUsable, usePasskey } from "../lib/passkeys";
  import { qrMatrix, qrPath } from "../lib/qrcode";
  import type { QrPath } from "../lib/qrcode";
  import { app, describe } from "../lib/store";
  import Icon from "./StartIcon.svelte";

  type Props = { server: string; disabled?: boolean };
  type Panel = "none" | "qr" | "forgot";

  let { server, disabled = false }: Props = $props();

  const POLL_MS = 2000;
  const QR_PIXELS = 200;

  let panel = $state<Panel>("none");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let resetEmail = $state("");
  let emailField = $state<HTMLInputElement | null>(null);
  let challenge = $state<QrStart | null>(null);
  let qrState = $state<QrState>("pending");
  let clock = $state(Math.floor(Date.now() / 1000));
  let pollTimer: ReturnType<typeof setInterval> | null = null;
  let clockTimer: ReturnType<typeof setInterval> | null = null;
  let polling = false;

  const instance = $derived($app.instance);
  const passkeyReady = $derived(passkeysUsable(instance, server));
  const qrReady = $derived(instance?.qr_login_enabled === true);
  const emailReady = $derived(instance?.email_enabled === true);
  const remaining = $derived(challenge === null ? 0 : Math.max(0, challenge.expires_at - clock));
  const qr = $derived.by((): QrPath | null => {
    if (challenge === null) {
      return null;
    }
    try {
      return qrPath(qrMatrix(challenge.qr_uri));
    } catch {
      return null;
    }
  });

  onDestroy(() => {
    void closeQr();
  });

  function stopTimers(): void {
    if (pollTimer !== null) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
    if (clockTimer !== null) {
      clearInterval(clockTimer);
      clockTimer = null;
    }
  }

  async function closeQr(): Promise<void> {
    stopTimers();
    const open = challenge;
    challenge = null;
    if (open !== null && (qrState === "pending" || qrState === "scanned")) {
      await qrWithdraw(open.challenge_id, open.poll_secret).catch(() => undefined);
    }
  }

  async function signInWithPasskey(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      const target = useServer(server);
      const ceremony = await startPasskeyLogin(target);
      const credential = await usePasskey(ceremony, target);
      const session = await finishPasskeyLogin(target, credential, undefined);
      await enterPasswordless(target, session);
    } catch (failure) {
      error = passkeyFailure(failure) ?? describe(failure);
    } finally {
      busy = false;
    }
  }

  async function poll(): Promise<void> {
    const open = challenge;
    if (open === null || polling) {
      return;
    }
    polling = true;
    try {
      const outcome = await qrPoll(open.challenge_id, open.poll_secret);
      if (challenge !== open) {
        return;
      }
      qrState = outcome.state;
      if (outcome.state === "approved" && outcome.session !== undefined) {
        stopTimers();
        challenge = null;
        await enterPasswordless(useServer(server), outcome.session);
      } else if (outcome.state === "cancelled" || outcome.state === "expired") {
        stopTimers();
      }
    } catch (failure) {
      error = describe(failure);
      stopTimers();
    } finally {
      polling = false;
    }
  }

  async function openQr(): Promise<void> {
    if (busy) {
      return;
    }
    await closeQr();
    panel = "qr";
    busy = true;
    error = null;
    notice = null;
    qrState = "pending";
    try {
      challenge = await qrStart(useServer(server));
      clock = Math.floor(Date.now() / 1000);
      clockTimer = setInterval(() => {
        clock = Math.floor(Date.now() / 1000);
        if (challenge !== null && challenge.expires_at <= clock && qrState !== "approved") {
          qrState = "expired";
          stopTimers();
        }
      }, 1000);
      pollTimer = setInterval(() => void poll(), POLL_MS);
    } catch (failure) {
      error = describe(failure);
    } finally {
      busy = false;
    }
  }

  async function hideQr(): Promise<void> {
    await closeQr();
    panel = "none";
  }

  async function openForgot(): Promise<void> {
    await closeQr();
    panel = "forgot";
    error = null;
    notice = null;
    await tick();
    emailField?.focus();
  }

  async function submitForgot(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const email = resetEmail.trim();
    if (busy || email === "") {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      await requestReset(useServer(server), email);
      notice =
        "Si un compte utilise cette adresse vérifiée, un lien de réinitialisation vient d'y être envoyé. Il reste valable 20 minutes.";
      resetEmail = "";
    } catch (failure) {
      error = describe(failure);
    } finally {
      busy = false;
    }
  }
</script>

{#if passkeyReady || qrReady || emailReady}
  <div class="alternatives" data-testid="auth-alternatives" data-rcord-protected="passkeys">
    {#if passkeyReady || qrReady}
      <p class="divider"><span>ou</span></p>
    {/if}
    {#if passkeyReady}
      <button
        type="button"
        class="button-secondary wide"
        disabled={busy || disabled}
        onclick={() => void signInWithPasskey()}
        data-testid="login-passkey"
      >
        <Icon name="key" size={16} />
        {busy && panel === "none" ? "En attente de l'appareil…" : "Se connecter avec une Passkey"}
      </button>
    {/if}
    {#if qrReady}
      <button
        type="button"
        class="button-secondary wide"
        disabled={busy || disabled}
        aria-expanded={panel === "qr"}
        aria-controls="auth-qr-panel"
        onclick={() => void (panel === "qr" ? hideQr() : openQr())}
        data-testid="login-qr"
      >
        <Icon name="grid" size={16} />
        {panel === "qr" ? "Masquer le QR Code" : "Se connecter avec un QR Code"}
      </button>
    {/if}
    {#if panel === "qr"}
      <div class="panel" id="auth-qr-panel" data-testid="login-qr-panel" data-state={qrState}>
        {#if challenge !== null && qr !== null && (qrState === "pending" || qrState === "scanned")}
          <svg
            class="qr"
            role="img"
            aria-label="QR Code de connexion"
            viewBox={qr.viewBox}
            width={QR_PIXELS}
            height={QR_PIXELS}
            data-testid="login-qr-code"
            data-uri={challenge.qr_uri}
          >
            <rect width={qr.size} height={qr.size} fill="#fff" />
            <path d={qr.d} fill="#000" shape-rendering="crispEdges" />
          </svg>
          <p class="countdown" aria-live="off" data-testid="login-qr-countdown">Expire dans {remaining} s</p>
        {/if}
        <p class="status" role="status" data-testid="login-qr-status">
          {#if busy}
            Génération du QR Code…
          {:else if qrState === "pending"}
            Sur un appareil déjà connecté, ouvrez Paramètres utilisateur → Appareils → « Connecter un appareil par
            QR Code », puis scannez ce code.
          {:else if qrState === "scanned"}
            QR Code scanné : validez la connexion sur votre autre appareil.
          {:else if qrState === "approved"}
            Connexion autorisée : ouverture de la session…
          {:else if qrState === "cancelled"}
            La connexion a été refusée depuis l'autre appareil.
          {:else}
            Ce QR Code a expiré.
          {/if}
        </p>
        {#if qrState === "cancelled" || qrState === "expired"}
          <button type="button" class="button-primary" onclick={() => void openQr()} data-testid="login-qr-renew">
            <Icon name="refresh" size={16} />
            Générer un nouveau QR Code
          </button>
        {/if}
      </div>
    {/if}
    {#if emailReady}
      {#if panel === "forgot"}
        <form class="panel" onsubmit={submitForgot} data-testid="forgot-panel">
          <label class="ui-form-label">
            Adresse e-mail vérifiée de votre compte
            <input
              class="ui-field"
              type="email"
              name="email"
              autocomplete="email"
              maxlength="254"
              bind:value={resetEmail}
              bind:this={emailField}
              data-testid="forgot-email"
            />
          </label>
          <p class="ui-hint">
            La réinitialisation ferme toutes vos sessions. Votre double authentification et vos passkeys restent
            actives.
          </p>
          <div class="ui-actions">
            <button type="button" class="button-quiet" onclick={() => (panel = "none")}>Annuler</button>
            <button type="submit" class="button-primary" disabled={busy || resetEmail.trim() === ""} data-testid="forgot-submit">
              {busy ? "Envoi…" : "Envoyer le lien"}
            </button>
          </div>
        </form>
      {:else}
        <button type="button" class="inline" onclick={() => void openForgot()} data-testid="forgot-open">
          Mot de passe oublié ?
        </button>
      {/if}
    {/if}
    {#if error}
      <p class="ui-alert danger" role="alert" data-testid="auth-alternatives-error">{error}</p>
    {/if}
    {#if notice}
      <p class="ui-alert success" role="status" data-testid="auth-alternatives-notice">{notice}</p>
    {/if}
  </div>
{/if}

<style>
  .alternatives {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .divider {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 4px 0 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  .divider::before,
  .divider::after {
    flex: 1;
    height: 1px;
    background-color: var(--border-subtle);
    content: "";
  }
  .wide {
    justify-content: center;
    width: 100%;
  }
  .panel {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .qr {
    align-self: center;
    max-width: 100%;
    height: auto;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--qr-bg);
  }
  .countdown {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .status {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .inline {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-link);
    font: inherit;
    font-size: 0.875rem;
    cursor: pointer;
  }
  .inline:hover {
    text-decoration: underline;
  }
  .inline:focus-visible {
    border-radius: var(--radius-sm);
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
