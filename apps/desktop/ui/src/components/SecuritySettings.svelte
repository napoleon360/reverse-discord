<script lang="ts">
  import { onMount } from "svelte";
  import type { SessionInfo, TotpSetup } from "../lib/api";
  import { saveBlob } from "../lib/download";
  import { formatDate } from "../lib/format";
  import { qrMatrix, qrPath } from "../lib/qrcode";
  import type { QrPath } from "../lib/qrcode";
  import {
    app,
    disableTotp,
    enableTotp,
    exportAccountData,
    fetchSessions,
    revokeOtherSessions,
    revokeSession,
    setupTotp,
  } from "../lib/store";
  import { describeDevice } from "../lib/useragent";

  type Scope = "sessions" | "totp" | "export";

  type Props = { onprivacy?: () => void };

  let { onprivacy }: Props = $props();

  const TOTP_DIGITS = 6;
  const SECRET_GROUP = 4;
  const QR_PIXELS = 200;
  const BACKUP_FILENAME = "rcord-codes-de-secours.txt";

  let sessions = $state<SessionInfo[]>([]);
  let sessionsLoaded = $state(false);
  let sessionsBusy = $state(false);
  let sessionsNotice = $state<string | null>(null);
  let failure = $state<{ scope: Scope; message: string } | null>(null);
  let totpBusy = $state(false);
  let totpNotice = $state<string | null>(null);
  let setupPassword = $state("");
  let pending = $state<TotpSetup | null>(null);
  let enableCode = $state("");
  let backupCodes = $state<string[] | null>(null);
  let revokedOnEnable = $state(0);
  let disablePassword = $state("");
  let disableCode = $state("");
  let exportBusy = $state(false);
  let exportNotice = $state<string | null>(null);

  const user = $derived($app.user);
  const account = $derived($app.account);
  const totpEnabled = $derived(account?.totp_enabled === true);
  const secretGroups = $derived(pending === null ? [] : groupSecret(pending.secret));
  const qr = $derived.by((): QrPath | null => {
    if (pending === null) {
      return null;
    }
    try {
      return qrPath(qrMatrix(pending.uri));
    } catch {
      return null;
    }
  });
  const revokedSummary = $derived(
    revokedOnEnable === 0
      ? "Aucune autre session n'était ouverte."
      : `${revokedOnEnable} autre${revokedOnEnable > 1 ? "s" : ""} session${revokedOnEnable > 1 ? "s ont" : " a"} été déconnectée${revokedOnEnable > 1 ? "s" : ""}.`,
  );

  onMount(() => {
    void refreshSessions();
  });

  function groupSecret(secret: string): string[] {
    const groups: string[] = [];
    for (let offset = 0; offset < secret.length; offset += SECRET_GROUP) {
      groups.push(secret.slice(offset, offset + SECRET_GROUP));
    }
    return groups;
  }

  function fail(scope: Scope, message: string): void {
    failure = { scope, message };
  }

  async function loadSessions(): Promise<void> {
    const outcome = await fetchSessions();
    if (outcome.ok) {
      sessions = outcome.value;
      sessionsLoaded = true;
    } else {
      fail("sessions", outcome.error);
    }
  }

  async function sessionAction(task: () => Promise<string | null>): Promise<void> {
    if (sessionsBusy) {
      return;
    }
    sessionsBusy = true;
    failure = null;
    sessionsNotice = null;
    const notice = await task();
    await loadSessions();
    sessionsNotice = notice;
    sessionsBusy = false;
  }

  function refreshSessions(): Promise<void> {
    return sessionAction(async () => null);
  }

  function revoke(session: SessionInfo): Promise<void> {
    return sessionAction(async () => {
      const outcome = await revokeSession(session.id);
      if (!outcome.ok) {
        fail("sessions", outcome.error);
        return null;
      }
      return "Session révoquée";
    });
  }

  function revokeOthers(): Promise<void> {
    return sessionAction(async () => {
      const outcome = await revokeOtherSessions();
      if (!outcome.ok) {
        fail("sessions", outcome.error);
        return null;
      }
      const count = outcome.value;
      const suffix = count > 1 ? "s" : "";
      return count === 0
        ? "Aucune autre session à déconnecter"
        : `${count} autre${suffix} session${suffix} déconnectée${suffix}`;
    });
  }

  async function startSetup(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (totpBusy) {
      return;
    }
    failure = null;
    totpNotice = null;
    if (setupPassword === "") {
      fail("totp", "Saisissez votre mot de passe");
      return;
    }
    totpBusy = true;
    const outcome = await setupTotp(setupPassword);
    totpBusy = false;
    if (outcome.ok) {
      pending = outcome.value;
      setupPassword = "";
      enableCode = "";
      backupCodes = null;
    } else {
      fail("totp", outcome.error);
    }
  }

  function cancelSetup(): void {
    pending = null;
    enableCode = "";
    failure = null;
  }

  async function confirmEnable(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (totpBusy || pending === null) {
      return;
    }
    failure = null;
    const code = enableCode.replace(/\s+/g, "");
    if (code.length !== TOTP_DIGITS || !/^[0-9]+$/.test(code)) {
      fail("totp", `Saisissez le code à ${TOTP_DIGITS} chiffres affiché par votre application`);
      return;
    }
    totpBusy = true;
    const outcome = await enableTotp(code);
    totpBusy = false;
    enableCode = "";
    if (!outcome.ok) {
      fail("totp", outcome.error);
      return;
    }
    backupCodes = outcome.value.backup_codes;
    revokedOnEnable = outcome.value.revoked_sessions;
    pending = null;
    void refreshSessions();
  }

  async function confirmDisable(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (totpBusy) {
      return;
    }
    failure = null;
    totpNotice = null;
    const code = disableCode.trim();
    if (disablePassword === "" || code === "") {
      fail("totp", "Saisissez votre mot de passe et un code de vérification");
      return;
    }
    totpBusy = true;
    const outcome = await disableTotp(disablePassword, code);
    totpBusy = false;
    disableCode = "";
    if (!outcome.ok) {
      fail("totp", outcome.error);
      return;
    }
    disablePassword = "";
    backupCodes = null;
    totpNotice = "Double authentification désactivée";
  }

  function downloadBackupCodes(): void {
    if (backupCodes === null) {
      return;
    }
    const owner = user === null ? "" : ` pour ${user.username}`;
    const lines = [
      `Codes de secours rcord${owner}`,
      "Chaque code ne peut servir qu'une seule fois.",
      "",
      ...backupCodes,
      "",
    ];
    saveBlob(new Blob([lines.join("\n")], { type: "text/plain;charset=utf-8" }), BACKUP_FILENAME);
  }

  async function downloadExport(): Promise<void> {
    if (exportBusy || user === null) {
      return;
    }
    const userId = user.id;
    failure = null;
    exportNotice = null;
    exportBusy = true;
    const outcome = await exportAccountData();
    exportBusy = false;
    if (!outcome.ok) {
      fail("export", outcome.error);
      return;
    }
    saveBlob(outcome.value, `rcord-export-${userId}.json`);
    exportNotice = "Export téléchargé";
  }
</script>

<div class="security" data-testid="security-settings">
  <fieldset>
    <legend>Sessions actives</legend>
    <p class="hint">
      Appareils actuellement connectés à votre compte. Révoquez ceux que vous ne reconnaissez pas.
    </p>
    <ul class="sessions" data-testid="sessions-list" aria-busy={sessionsBusy}>
      {#each sessions as session (session.id)}
        {@const device = describeDevice(session.user_agent)}
        <li
          class="session"
          class:current={session.current}
          data-testid="session-item"
          data-session-id={session.id}
        >
          <div class="session-info" id={`session-${session.id}`}>
            <p class="device">
              <span title={session.user_agent ?? undefined}>{device}</span>
              {#if session.current}
                <span class="badge" data-testid="session-current">Cette session</span>
              {/if}
            </p>
            <p class="meta">Adresse approximative : {session.ip_addr ?? "inconnue"}</p>
            <p class="meta">Connectée le {formatDate(session.created_at)}</p>
            <p class="meta">Dernière activité le {formatDate(session.last_seen_at)}</p>
          </div>
          {#if !session.current}
            <button
              type="button"
              class="secondary"
              data-testid="session-revoke"
              aria-describedby={`session-${session.id}`}
              disabled={sessionsBusy}
              onclick={() => void revoke(session)}
            >
              Révoquer
            </button>
          {/if}
        </li>
      {:else}
        <li class="empty">{sessionsLoaded ? "Aucune session active" : "Chargement…"}</li>
      {/each}
    </ul>
    <div class="actions">
      <button
        type="button"
        class="secondary"
        data-testid="sessions-refresh"
        disabled={sessionsBusy}
        onclick={() => void refreshSessions()}
      >
        Actualiser
      </button>
      <button
        type="button"
        class="danger"
        data-testid="sessions-revoke-others"
        disabled={sessionsBusy}
        onclick={() => void revokeOthers()}
      >
        Déconnecter toutes les autres sessions
      </button>
    </div>
    {#if sessionsNotice}
      <p class="saved" role="status" data-testid="sessions-status">{sessionsNotice}</p>
    {/if}
    {#if failure?.scope === "sessions"}
      <p class="error" role="alert" data-testid="security-error">{failure.message}</p>
    {/if}
  </fieldset>

  <fieldset disabled={totpBusy}>
    <legend>Double authentification</legend>
    {#if account === null}
      <p class="hint">Chargement…</p>
    {:else}
      <p
        class="state"
        class:enabled={totpEnabled}
        data-testid="totp-status"
        data-enabled={totpEnabled ? "true" : "false"}
      >
        Double authentification {totpEnabled ? "activée" : "désactivée"}
      </p>
    {/if}

    {#if backupCodes !== null}
      <div class="backup" data-testid="totp-backup">
        <p class="saved" role="status" data-testid="totp-revoked-sessions">
          Double authentification activée. {revokedSummary}
        </p>
        <p class="warning">
          Notez ou téléchargez ces codes de secours maintenant : ils ne seront plus affichés. Chacun
          permet une seule connexion si vous perdez l'accès à votre application d'authentification.
        </p>
        <ol class="codes" data-testid="totp-backup-codes">
          {#each backupCodes as code}
            <li data-testid="totp-backup-code">{code}</li>
          {/each}
        </ol>
        <div class="actions">
          <button type="button" data-testid="totp-backup-download" onclick={downloadBackupCodes}>
            Télécharger les codes
          </button>
        </div>
      </div>
    {/if}

    {#if account !== null && !totpEnabled}
      {#if pending === null}
        <form onsubmit={startSetup}>
          <p class="hint">
            Protégez votre compte avec un code à {TOTP_DIGITS} chiffres généré par une application
            d'authentification (TOTP). Confirmez d'abord votre mot de passe.
          </p>
          <label>
            Mot de passe actuel
            <input
              type="password"
              bind:value={setupPassword}
              autocomplete="current-password"
              data-testid="totp-password"
            />
          </label>
          <div class="actions">
            <button type="submit" data-testid="totp-setup">
              {totpBusy ? "Préparation…" : "Configurer"}
            </button>
          </div>
        </form>
      {:else}
        <form onsubmit={confirmEnable}>
          <p class="hint">
            Scannez ce QR code avec votre application d'authentification, ou saisissez la clé à la
            main, puis indiquez le code à {TOTP_DIGITS} chiffres affiché.
          </p>
          <div class="enroll">
            {#if qr}
              <svg
                class="qr"
                data-testid="totp-qr"
                role="img"
                aria-label="QR code de configuration de la double authentification"
                viewBox={qr.viewBox}
                width={QR_PIXELS}
                height={QR_PIXELS}
              >
                <rect width={qr.size} height={qr.size} fill="#fff" />
                <path d={qr.d} fill="#000" shape-rendering="crispEdges" />
              </svg>
            {:else}
              <p class="warning">QR code indisponible : saisissez la clé à la main.</p>
            {/if}
            <div class="manual">
              <span class="caption">Clé de configuration</span>
              <code class="secret" data-testid="totp-secret" data-secret={pending.secret}>{#each secretGroups as group, index (index)}<span>{group}</span>{/each}</code>
            </div>
          </div>
          <label>
            Code à {TOTP_DIGITS} chiffres
            <input
              type="text"
              inputmode="numeric"
              autocomplete="one-time-code"
              bind:value={enableCode}
              data-testid="totp-code"
            />
          </label>
          <div class="actions">
            <button type="submit" data-testid="totp-enable">
              {totpBusy ? "Activation…" : "Activer"}
            </button>
            <button type="button" class="secondary" data-testid="totp-cancel" onclick={cancelSetup}>
              Annuler
            </button>
          </div>
        </form>
      {/if}
    {:else if account !== null}
      <form onsubmit={confirmDisable}>
        <p class="hint">
          Pour désactiver la double authentification, confirmez votre mot de passe et saisissez un
          code de votre application ou l'un de vos codes de secours.
        </p>
        <label>
          Mot de passe actuel
          <input
            type="password"
            bind:value={disablePassword}
            autocomplete="current-password"
            data-testid="totp-disable-password"
          />
        </label>
        <label>
          Code 2FA ou code de secours
          <input
            type="text"
            bind:value={disableCode}
            autocomplete="one-time-code"
            data-testid="totp-disable-code"
          />
        </label>
        <div class="actions">
          <button type="submit" class="danger" data-testid="totp-disable">
            {totpBusy ? "Désactivation…" : "Désactiver"}
          </button>
        </div>
      </form>
    {/if}
    {#if totpNotice}
      <p class="saved" role="status" data-testid="totp-notice">{totpNotice}</p>
    {/if}
    {#if failure?.scope === "totp"}
      <p class="error" role="alert" data-testid="security-error">{failure.message}</p>
    {/if}
  </fieldset>

  <fieldset>
    <legend>Confidentialité</legend>
    <p class="hint">
      Téléchargez une archive JSON de vos données : profil, compte, serveurs, relations, messages,
      pièces jointes et sessions.
    </p>
    <div class="actions">
      <button
        type="button"
        data-testid="export-data"
        disabled={exportBusy || user === null}
        onclick={() => void downloadExport()}
      >
        {exportBusy ? "Préparation de l'export…" : "Exporter mes données (JSON)"}
      </button>
      {#if onprivacy}
        <button
          type="button"
          class="secondary"
          data-testid="account-open-privacy"
          onclick={() => onprivacy?.()}
        >
          Confidentialité &amp; Données
        </button>
      {/if}
    </div>
    {#if exportNotice}
      <p class="saved" role="status" data-testid="export-status">{exportNotice}</p>
    {/if}
    {#if failure?.scope === "export"}
      <p class="error" role="alert" data-testid="security-error">{failure.message}</p>
    {/if}
  </fieldset>
</div>

<style>
  .security {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
  }
  legend {
    padding: 0 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  input {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  .sessions {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .session {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--bg-secondary);
  }
  .session.current {
    outline: 1px solid var(--status-online);
  }
  .session-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .device {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .badge {
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--success);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 600;
  }
  .meta {
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .empty {
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  button {
    flex: none;
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  button.secondary {
    background: var(--button-secondary-bg);
  }
  button.danger {
    background: var(--danger);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }
  .state {
    margin: 0;
    color: var(--text-warning);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .state.enabled {
    color: var(--text-success);
  }
  .enroll {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 16px;
  }
  .qr {
    flex: none;
    width: 200px;
    height: 200px;
    border-radius: 4px;
    background: var(--qr-bg);
  }
  .manual {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .caption {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .secret {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 0.75ch;
    padding: 8px;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 0.875rem;
    letter-spacing: 0.05em;
    user-select: all;
  }
  .backup {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: 6px;
    background: var(--bg-secondary);
  }
  .codes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 6px 16px;
    margin: 0;
    padding: 0 0 0 20px;
    color: var(--text-strong);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 0.875rem;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .warning {
    margin: 0;
    color: var(--text-warning);
    font-size: 0.8125rem;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  .saved {
    margin: 0;
    color: var(--text-success);
    font-size: 0.8125rem;
  }
</style>
