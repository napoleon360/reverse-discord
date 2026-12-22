<script lang="ts">
  import { onMount } from "svelte";
  import type { SessionInfo, TotpSetup } from "../lib/api";
  import { saveBlob } from "../lib/download";
  import { compactCode, formatDate } from "../lib/format";
  import { qrMatrix, qrPath } from "../lib/qrcode";
  import type { QrPath } from "../lib/qrcode";
  import { app } from "../lib/store";
  import { disableTotp, enableTotp, regenerateBackupCodes, revokeOtherSessions, revokeSession, setupTotp } from "../lib/lateActions";
  import { exportAccountData, fetchSessions } from "../lib/accountActions";
  import { describeDevice } from "../lib/useragent";
  import Icon from "./Icon.svelte";

  type Scope = "sessions" | "totp" | "export";

  type Part = "all" | "sessions" | "totp" | "export";

  type Props = { onprivacy?: () => void; part?: Part };

  let { onprivacy, part = "all" }: Props = $props();

  const TOTP_DIGITS = 6;
  const BACKUP_COUNT = 8;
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
  let backupOrigin = $state<"enabled" | "renewed">("enabled");
  let revokedOnEnable = $state(0);
  let renewPassword = $state("");
  let renewCode = $state("");
  let disablePassword = $state("");
  let disableCode = $state("");
  let exportBusy = $state(false);
  let exportNotice = $state<string | null>(null);

  const user = $derived($app.user);
  const account = $derived($app.account);
  const totpEnabled = $derived(account?.totp_enabled === true);
  const outdatedCodes = $derived(totpEnabled && account?.backup_codes_outdated === true);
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
    if (part === "all" || part === "sessions") {
      void refreshSessions();
    }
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
    const code = compactCode(enableCode);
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
    backupOrigin = "enabled";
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
    const code = compactCode(disableCode);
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

  async function confirmRenew(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (totpBusy) {
      return;
    }
    failure = null;
    totpNotice = null;
    const code = compactCode(renewCode);
    if (renewPassword === "" || code.length !== TOTP_DIGITS || !/^[0-9]+$/.test(code)) {
      fail(
        "totp",
        `Saisissez votre mot de passe et le code à ${TOTP_DIGITS} chiffres de votre application`,
      );
      return;
    }
    totpBusy = true;
    const outcome = await regenerateBackupCodes(renewPassword, code);
    totpBusy = false;
    renewCode = "";
    if (!outcome.ok) {
      fail("totp", outcome.error);
      return;
    }
    renewPassword = "";
    backupCodes = outcome.value;
    backupOrigin = "renewed";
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
  {#if part === "all" || part === "sessions"}
  <fieldset class="ui-section">
    <legend>Sessions actives</legend>
    <p class="ui-hint">
      Appareils actuellement connectés à votre compte. Révoquez ceux que vous ne reconnaissez pas.
    </p>
    <ul class="sessions" data-testid="sessions-list" aria-busy={sessionsBusy}>
      {#each sessions as session (session.id)}
        {@const device = session.device ?? describeDevice(session.user_agent)}
        <li
          class="session"
          class:current={session.current}
          data-testid="session-item"
          data-session-id={session.id}
        >
          <span class="session-icon" aria-hidden="true"><Icon name={session.current ? "shield-check" : "key"} size={18} /></span>
          <div class="session-info" id={`session-${session.id}`}>
            <p class="device">
              <span title={session.user_agent ?? undefined}>{device}</span>
              {#if session.current}
                <span class="badge" data-testid="session-current">Cette session</span>
              {/if}
            </p>
            <p class="meta" data-rcord-sensitive="personal">Adresse approximative : {session.ip_addr ?? "inconnue"}</p>
            <p class="meta">Connectée le {formatDate(session.created_at)}</p>
            <p class="meta">Dernière activité le {formatDate(session.last_seen_at)}</p>
          </div>
          {#if !session.current}
            <button
              type="button"
              class="button-quiet"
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
    <div class="ui-actions">
      <button
        type="button"
        class="button-quiet"
        data-testid="sessions-refresh"
        disabled={sessionsBusy}
        onclick={() => void refreshSessions()}
      >
        Actualiser
      </button>
      <button
        type="button"
        class="button-danger"
        data-testid="sessions-revoke-others"
        disabled={sessionsBusy}
        onclick={() => void revokeOthers()}
      >
        Déconnecter toutes les autres sessions
      </button>
    </div>
    {#if sessionsNotice}
      <p class="ui-alert success" role="status" data-testid="sessions-status">{sessionsNotice}</p>
    {/if}
    {#if failure?.scope === "sessions"}
      <p class="ui-alert danger" role="alert" data-testid="security-error">{failure.message}</p>
    {/if}
  </fieldset>
  {/if}

  {#if part === "all" || part === "totp"}
  <fieldset class="ui-section" disabled={totpBusy}>
    <legend>Double authentification</legend>
    {#if account === null}
      <p class="ui-hint">Chargement…</p>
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
      <div class="backup" data-rcord-protected="backup-codes" data-testid="totp-backup">
        {#if backupOrigin === "renewed"}
          <p class="ui-alert success" role="status" data-testid="totp-backup-renewed">
            Nouveaux codes de secours générés : les anciens ne fonctionnent plus.
          </p>
        {:else}
          <p class="ui-alert success" role="status" data-testid="totp-revoked-sessions">
            Double authentification activée. {revokedSummary}
          </p>
        {/if}
        <p class="ui-alert warning">
          Notez ou téléchargez ces codes de secours maintenant : ils ne seront plus affichés. Chacun
          permet une seule connexion si vous perdez l'accès à votre application d'authentification.
        </p>
        <ol class="codes" data-testid="totp-backup-codes" data-rcord-sensitive="personal">
          {#each backupCodes as code}
            <li data-testid="totp-backup-code">{code}</li>
          {/each}
        </ol>
        <div class="ui-actions">
          <button type="button" class="button-primary" data-testid="totp-backup-download" onclick={downloadBackupCodes}>
            Télécharger les codes
          </button>
        </div>
      </div>
    {/if}

    {#if account !== null && !totpEnabled}
      {#if pending === null}
        <form onsubmit={startSetup}>
          <p class="ui-hint">
            Protégez votre compte avec un code à {TOTP_DIGITS} chiffres généré par une application
            d'authentification (TOTP). Confirmez d'abord votre mot de passe.
          </p>
          <input type="text" name="username" autocomplete="username" value={user?.username ?? ""} readonly hidden />
          <label class="ui-form-label">
            Mot de passe actuel
            <input
              class="ui-field"
              type="password"
              name="password"
              bind:value={setupPassword}
              autocomplete="current-password"
              data-testid="totp-password"
            />
          </label>
          <div class="ui-actions">
            <button type="submit" class="button-primary" data-testid="totp-setup">
              {totpBusy ? "Préparation…" : "Configurer"}
            </button>
          </div>
        </form>
      {:else}
        <form onsubmit={confirmEnable}>
          <p class="ui-hint">
            Scannez ce QR code avec votre application d'authentification, ou saisissez la clé à la
            main, puis indiquez le code à {TOTP_DIGITS} chiffres affiché.
          </p>
          <div class="enroll" data-rcord-protected="totp-key">
            {#if qr}
              <svg
                class="qr"
                data-rcord-sensitive="personal"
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
              <p class="ui-alert warning">QR code indisponible : saisissez la clé à la main.</p>
            {/if}
            <div class="manual">
              <span class="caption">Clé de configuration</span>
              <code class="secret" data-rcord-sensitive="personal" data-testid="totp-secret" data-secret={pending.secret}>{#each secretGroups as group, index (index)}<span>{group}</span>{/each}</code>
            </div>
          </div>
          <label class="ui-form-label">
            Code à {TOTP_DIGITS} chiffres
            <input
              class="ui-field"
              type="text"
              name="one-time-code"
              inputmode="numeric"
              autocomplete="one-time-code"
              maxlength="64"
              bind:value={enableCode}
              data-testid="totp-code"
            />
          </label>
          <div class="ui-actions">
            <button type="submit" class="button-primary" data-testid="totp-enable">
              {totpBusy ? "Activation…" : "Activer"}
            </button>
            <button type="button" class="button-quiet" data-testid="totp-cancel" onclick={cancelSetup}>
              Annuler
            </button>
          </div>
        </form>
      {/if}
    {:else if account !== null}
      <form onsubmit={confirmDisable}>
        <p class="ui-hint">
          Pour désactiver la double authentification, confirmez votre mot de passe et saisissez un
          code de votre application ou l'un de vos codes de secours.
        </p>
        <input type="text" name="username" autocomplete="username" value={user?.username ?? ""} readonly hidden />
        <label class="ui-form-label">
          Mot de passe actuel
          <input
            class="ui-field"
            type="password"
            name="password"
            bind:value={disablePassword}
            autocomplete="current-password"
            data-testid="totp-disable-password"
          />
        </label>
        <label class="ui-form-label">
          Code 2FA ou code de secours
          <input
            class="ui-field"
            type="text"
            name="one-time-code"
            bind:value={disableCode}
            autocomplete="one-time-code"
            autocapitalize="off"
            spellcheck="false"
            maxlength="64"
            data-testid="totp-disable-code"
          />
        </label>
        <div class="ui-actions">
          <button type="submit" class="button-danger" data-testid="totp-disable">
            {totpBusy ? "Désactivation…" : "Désactiver"}
          </button>
        </div>
      </form>
      {#if outdatedCodes}
        <p class="ui-alert warning" role="status" data-testid="totp-backup-outdated">
          Vos codes de secours ont été créés avant le renforcement de leur stockage. Ils restent
          valables, mais régénérez-les ci-dessous pour qu'ils soient enregistrés avec un sel : les
          anciens cesseront alors de fonctionner.
        </p>
      {/if}
      <form onsubmit={confirmRenew} data-testid="totp-renew-form">
        <p class="ui-hint">
          Codes de secours perdus ou presque épuisés ? Générez-en {BACKUP_COUNT} nouveaux : les anciens
          cessent aussitôt de fonctionner. Il faut votre mot de passe et un code de votre application.
        </p>
        <input type="text" name="username" autocomplete="username" value={user?.username ?? ""} readonly hidden />
        <label class="ui-form-label">
          Mot de passe actuel
          <input
            class="ui-field"
            type="password"
            name="password"
            bind:value={renewPassword}
            autocomplete="current-password"
            data-testid="totp-renew-password"
          />
        </label>
        <label class="ui-form-label">
          Code à {TOTP_DIGITS} chiffres de l'application
          <input
            class="ui-field"
            type="text"
            name="one-time-code"
            inputmode="numeric"
            autocomplete="one-time-code"
            maxlength="64"
            bind:value={renewCode}
            data-testid="totp-renew-code"
          />
        </label>
        <div class="ui-actions">
          <button type="submit" class="button-quiet" data-testid="totp-backup-regenerate">
            {totpBusy ? "Génération…" : "Régénérer les codes de secours"}
          </button>
        </div>
      </form>
    {/if}
    {#if totpNotice}
      <p class="ui-alert success" role="status" data-testid="totp-notice">{totpNotice}</p>
    {/if}
    {#if failure?.scope === "totp"}
      <p class="ui-alert danger" role="alert" data-testid="security-error">{failure.message}</p>
    {/if}
  </fieldset>
  {/if}

  {#if part === "all" || part === "export"}
  <fieldset class="ui-section">
    <legend>Confidentialité</legend>
    <p class="ui-hint">
      Téléchargez une archive JSON de vos données : profil, compte, serveurs, relations, messages,
      pièces jointes et sessions.
    </p>
    <div class="ui-actions">
      <button
        type="button"
        class="button-primary"
        data-testid="export-data"
        disabled={exportBusy || user === null}
        onclick={() => void downloadExport()}
      >
        {exportBusy ? "Préparation de l'export…" : "Exporter mes données (JSON)"}
      </button>
      {#if onprivacy}
        <button
          type="button"
          class="button-quiet"
          data-testid="account-open-privacy"
          onclick={() => onprivacy?.()}
        >
          Confidentialité &amp; Données
        </button>
      {/if}
    </div>
    {#if exportNotice}
      <p class="ui-alert success" role="status" data-testid="export-status">{exportNotice}</p>
    {/if}
    {#if failure?.scope === "export"}
      <p class="ui-alert danger" role="alert" data-testid="security-error">{failure.message}</p>
    {/if}
  </fieldset>
  {/if}
</div>

<style>
  .security {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  fieldset:disabled {
    opacity: 0.75;
  }
  .sessions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .session {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    transition: border-color var(--transition);
  }
  .session:hover {
    border-color: var(--border-strong);
  }
  .session.current {
    border-color: var(--brand);
    background-color: var(--bg-accent-faint);
  }
  .session-icon {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .session.current .session-icon {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .session-info {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .device {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 0 0 2px;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .badge {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-success-soft);
    color: var(--text-success);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .meta {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .empty {
    padding: 14px;
    color: var(--text-faint);
    font-size: 0.8125rem;
    text-align: center;
  }
  .state {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 6px 12px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-warning-soft);
    color: var(--text-warning);
    font-size: 0.8125rem;
    font-weight: 700;
  }
  .state.enabled {
    background-color: var(--bg-success-soft);
    color: var(--text-success);
  }
  .backup {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .codes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .codes li {
    padding: 8px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-strong);
    font-family: var(--font-mono);
    font-size: 0.875rem;
    text-align: center;
  }
  .enroll {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 16px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .qr {
    flex: none;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--qr-bg);
  }
  .manual {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .caption {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .secret {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    color: var(--text-strong);
    font-family: var(--font-mono);
    font-size: 0.9375rem;
    letter-spacing: 0.06em;
  }
  .secret span {
    padding: 3px 6px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-selected);
  }
  @media (max-width: 767px) {
    .session {
      flex-wrap: wrap;
    }
    .qr {
      width: 100%;
      max-width: 240px;
      height: auto;
    }
  }
</style>
