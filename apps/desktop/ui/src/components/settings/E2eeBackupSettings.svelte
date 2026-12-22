<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { passphraseIssue } from "../../lib/e2ee";
  import { formatDate } from "../../lib/format";
  import type { SecretVaultStatus } from "../../lib/secretGate";
  import Icon from "../Icon.svelte";

  type Kit = typeof import("../../lib/secretDm");
  type DeviceView = import("../../lib/secretDm").DeviceView;

  const STATUS_LABELS: Readonly<Record<SecretVaultStatus, string>> = {
    loading: "Vérification de la clé de cet appareil…",
    ready: "Une clé de chiffrement est active sur cet appareil.",
    missing: "Cet appareil n'a pas encore de clé de chiffrement : elle sera créée à votre première conversation secrète.",
    "needs-recovery": "Votre clé est sur un autre appareil : restaurez votre sauvegarde pour relire vos conversations secrètes ici.",
    "needs-upgrade": "Votre clé date d'avant la confidentialité persistante : activez-la pour écrire de nouveau dans vos conversations secrètes.",
    revoked: "Cet appareil a été retiré de votre liste d'appareils depuis un autre appareil.",
    "devices-full": "Votre compte a déjà 5 appareils : retirez-en un depuis un appareil autorisé.",
    conflict: "Une autre clé a été publiée depuis un autre appareil : restaurez la sauvegarde de la clé que vous voulez garder.",
    error: "La clé de cet appareil n'a pas pu être lue.",
  };

  let kit = $state<Kit | null>(null);
  let status = $state<SecretVaultStatus>("loading");
  let keyId = $state<string | null>(null);
  let signingKeyId = $state<string | null>(null);
  let protectedKeys = $state(false);
  let devices = $state<DeviceView[]>([]);
  let currentPassphrase = $state("");
  let nextPassphrase = $state("");
  let nextConfirmation = $state("");
  let protectPassphrase = $state("");
  let protectConfirmation = $state("");
  let removing = $state<string | null>(null);
  let size = $state<{ peers: number; trusted: number } | null>(null);
  let passphrase = $state("");
  let confirmation = $state("");
  let restoreFile = $state<File | null>(null);
  let restorePassphrase = $state("");
  let busy = $state<"export" | "restore" | "change" | "protect" | "device" | null>(null);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let unsubscribe: (() => void) | null = null;

  const exportIssue = $derived(
    passphrase === ""
      ? null
      : (passphraseIssue(passphrase) ?? (confirmation !== "" && confirmation !== passphrase ? "Les deux phrases de passe diffèrent." : null)),
  );
  const canExport = $derived(
    kit !== null &&
      (status === "ready" || status === "needs-upgrade") &&
      busy === null &&
      passphrase !== "" &&
      confirmation === passphrase &&
      exportIssue === null,
  );
  const shownKey = $derived(keyId === null ? null : (keyId.match(/.{1,4}/g) ?? []).join(" "));
  const shownSigning = $derived(signingKeyId === null ? null : (signingKeyId.match(/.{1,4}/g) ?? []).join(" "));
  const changeIssue = $derived(
    nextPassphrase === ""
      ? null
      : (passphraseIssue(nextPassphrase) ??
          (nextConfirmation !== "" && nextConfirmation !== nextPassphrase ? "Les deux phrases de passe diffèrent." : null)),
  );
  const canChange = $derived(
    kit !== null &&
      protectedKeys &&
      busy === null &&
      currentPassphrase !== "" &&
      nextPassphrase !== "" &&
      nextConfirmation === nextPassphrase &&
      changeIssue === null,
  );
  const protectIssue = $derived(
    protectPassphrase === ""
      ? null
      : (passphraseIssue(protectPassphrase) ??
          (protectConfirmation !== "" && protectConfirmation !== protectPassphrase ? "Les deux phrases de passe diffèrent." : null)),
  );
  const canProtect = $derived(
    kit !== null && busy === null && protectPassphrase !== "" && protectConfirmation === protectPassphrase && protectIssue === null,
  );

  async function refreshSize(loaded: Kit): Promise<void> {
    size = await loaded.keyringSize();
  }

  onMount(() => {
    void import("../../lib/secretDm")
      .then(async (loaded) => {
        kit = loaded;
        unsubscribe = loaded.secretState.subscribe((value) => {
          status = value.status;
          keyId = value.keyId;
          signingKeyId = value.signingKeyId;
          protectedKeys = value.protectedKeys;
          devices = value.devices;
        });
        await loaded.prepareIdentity();
        await refreshSize(loaded);
      })
      .catch(() => {
        status = "error";
        failure = "Module de chiffrement indisponible hors ligne : reconnectez-vous puis réessayez.";
      });
  });

  onDestroy(() => unsubscribe?.());

  async function create(): Promise<void> {
    if (kit === null) {
      return;
    }
    await kit.createIdentity(null);
    await refreshSize(kit);
  }

  async function run(kind: "change" | "protect" | "device", task: () => Promise<string | null>, success: string): Promise<boolean> {
    busy = kind;
    notice = null;
    failure = null;
    const outcome = await task();
    busy = null;
    if (outcome === null) {
      notice = success;
      return true;
    }
    failure = outcome;
    return false;
  }

  async function changePhrase(): Promise<void> {
    const loaded = kit;
    if (!canChange || loaded === null) {
      return;
    }
    if (await run("change", () => loaded.changePassphrase(currentPassphrase, nextPassphrase), "Phrase de récupération changée sur cet appareil.")) {
      currentPassphrase = "";
      nextPassphrase = "";
      nextConfirmation = "";
    }
  }

  async function protect(): Promise<void> {
    const loaded = kit;
    if (!canProtect || loaded === null) {
      return;
    }
    const task =
      status === "needs-upgrade"
        ? () => loaded.upgradeKeys(protectPassphrase)
        : async () => {
            const outcome = await loaded.createIdentity(protectPassphrase);
            return outcome === "error" ? "La nouvelle identité n'a pas pu être créée." : null;
          };
    if (await run("protect", task, "Identité protégée par votre phrase de récupération.")) {
      protectPassphrase = "";
      protectConfirmation = "";
    }
  }

  async function removeDevice(id: string): Promise<void> {
    const loaded = kit;
    if (loaded === null) {
      return;
    }
    if (removing !== id) {
      removing = id;
      return;
    }
    removing = null;
    await run("device", () => loaded.removeOwnDevice(id), "Appareil retiré : il ne reçoit plus les nouveaux messages.");
  }

  function pick(event: Event): void {
    restoreFile = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
  }

  async function exportKeys(): Promise<void> {
    if (!canExport || kit === null) {
      return;
    }
    busy = "export";
    notice = null;
    failure = null;
    const outcome = await kit.downloadKeyring(passphrase);
    busy = null;
    if (outcome === null) {
      notice = "Sauvegarde téléchargée. Rangez le fichier hors de cet appareil et retenez la phrase de passe : rcord ne peut pas la retrouver.";
      passphrase = "";
      confirmation = "";
    } else {
      failure = outcome;
    }
  }

  async function restore(): Promise<void> {
    if (kit === null || restoreFile === null || restorePassphrase === "" || busy !== null) {
      return;
    }
    busy = "restore";
    notice = null;
    failure = null;
    const outcome = await kit.restoreBackup(restoreFile, restorePassphrase);
    busy = null;
    if (outcome.error === null) {
      notice =
        outcome.peers === 0 && outcome.trusted === 0
          ? "Clé restaurée sur cet appareil."
          : `Clés restaurées : ${outcome.peers} clé${outcome.peers > 1 ? "s" : ""} de correspondants et ${outcome.trusted} décision${outcome.trusted > 1 ? "s" : ""} de confiance.`;
      restorePassphrase = "";
      await refreshSize(kit);
    } else {
      failure = outcome.error;
    }
  }
</script>

<div class="pane" data-testid="settings-panel-encryption" data-rcord-protected="encryption">
  <fieldset class="ui-section">
    <legend>Clé de cet appareil</legend>
    <p class="status" data-testid="e2ee-backup-status" data-status={status}>
      <Icon name={status === "ready" ? "shield-check" : "lock"} size={16} />
      <span>{STATUS_LABELS[status]}</span>
    </p>
    {#if shownKey !== null && status === "ready"}
      <p class="ui-hint">Empreinte : <code data-testid="e2ee-backup-key">{shownKey}</code></p>
    {/if}
    {#if shownSigning !== null && status === "ready"}
      <p class="ui-hint" data-testid="e2ee-forward-active">
        Confidentialité persistante active. Clé de signature : <code data-testid="e2ee-signing-key">{shownSigning}</code>
      </p>
    {/if}
    {#if (status === "ready" || status === "needs-upgrade") && !protectedKeys}
      <p class="issue" role="note" data-testid="e2ee-unprotected-warning">
        Aucune phrase de récupération ne protège votre identité : si vous perdez cet appareil, elle sera irrécupérable et
        vos correspondants devront vérifier une nouvelle clé.
      </p>
    {/if}
    {#if size !== null}
      <p class="ui-hint" data-testid="e2ee-backup-size">
        Trousseau local : {size.peers} correspondant{size.peers > 1 ? "s" : ""} connu{size.peers > 1 ? "s" : ""},
        {size.trusted} code{size.trusted > 1 ? "s" : ""} de sécurité vérifié{size.trusted > 1 ? "s" : ""}.
      </p>
    {/if}
    {#if status === "missing" && kit !== null}
      <button
        type="button"
        class="button-secondary ui-compact"
        disabled={busy !== null}
        data-testid="e2ee-backup-create"
        onclick={() => void create()}
      >
        Créer ma clé maintenant
      </button>
    {/if}
  </fieldset>

  {#if (status === "ready" || status === "needs-upgrade") && !protectedKeys}
    <fieldset class="ui-section" data-testid="e2ee-protect">
      <legend>{status === "needs-upgrade" ? "Activer la confidentialité persistante" : "Protéger par une phrase de récupération"}</legend>
      <p class="ui-hint">
        {status === "needs-upgrade"
          ? "Votre clé reçoit une clé de signature et cet appareil ses propres clés. La phrase de récupération chiffre votre identité (PBKDF2-SHA256, 600 000 itérations) pour pouvoir la sauvegarder ; elle n'est jamais envoyée au serveur."
          : "Votre identité actuelle a été créée sans phrase et ne peut plus être exportée : une nouvelle identité protégée la remplace. Vos correspondants verront un changement de clé et vos anciens messages de confidentialité persistante resteront illisibles sur les nouveaux appareils."}
      </p>
      <div class="fields">
        <label class="field">
          <span>Phrase de récupération</span>
          <input type="password" bind:value={protectPassphrase} autocomplete="new-password" placeholder="10 caractères ou plus" data-testid="e2ee-protect-passphrase" />
        </label>
        <label class="field">
          <span>Confirmation</span>
          <input type="password" bind:value={protectConfirmation} autocomplete="new-password" data-testid="e2ee-protect-confirm" />
        </label>
      </div>
      {#if protectIssue !== null}
        <p class="issue" role="alert">{protectIssue}</p>
      {/if}
      <button type="button" class="button-primary ui-compact" disabled={!canProtect} data-testid="e2ee-protect-submit" onclick={() => void protect()}>
        <Icon name="shield-check" size={14} />
        <span>
          {busy === "protect"
            ? "Protection de l'identité…"
            : status === "needs-upgrade"
              ? "Activer avec cette phrase"
              : "Créer une identité protégée"}
        </span>
      </button>
    </fieldset>
  {/if}

  {#if devices.length > 0}
    <fieldset class="ui-section" data-testid="e2ee-devices">
      <legend>Vos appareils</legend>
      <p class="ui-hint">
        Chaque message secret est chiffré séparément pour chacun de ces appareils (5 au plus). Retirer un appareil cesse de
        lui chiffrer les nouveaux messages ; pour exclure un appareil perdu ou volé, créez aussi une nouvelle identité.
      </p>
      <ul class="devices" aria-label="Vos appareils">
        {#each devices as entry (entry.id)}
          <li data-device={entry.id}>
            <code>{entry.fingerprint}</code>
            <span class="ui-hint">ajouté le {formatDate(entry.addedAt)}</span>
            {#if entry.current}
              <span class="tag">Cet appareil</span>
            {:else}
              <button
                type="button"
                class="button-secondary ui-compact"
                class:danger={removing === entry.id}
                disabled={busy !== null || status !== "ready"}
                data-testid="e2ee-device-remove"
                onclick={() => void removeDevice(entry.id)}
              >
                {removing === entry.id ? "Confirmer le retrait" : "Retirer"}
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    </fieldset>
  {/if}

  {#if protectedKeys}
    <fieldset class="ui-section" data-testid="e2ee-passphrase-change">
      <legend>Changer la phrase de récupération</legend>
      <p class="ui-hint">
        L'ancienne phrase est demandée. Les sauvegardes déjà téléchargées restent chiffrées par l'ancienne phrase :
        téléchargez-en une nouvelle ensuite.
      </p>
      <div class="fields">
        <label class="field">
          <span>Phrase actuelle</span>
          <input type="password" bind:value={currentPassphrase} autocomplete="current-password" data-testid="e2ee-passphrase-current" />
        </label>
        <label class="field">
          <span>Nouvelle phrase</span>
          <input type="password" bind:value={nextPassphrase} autocomplete="new-password" placeholder="10 caractères ou plus" data-testid="e2ee-passphrase-next" />
        </label>
        <label class="field">
          <span>Confirmation</span>
          <input type="password" bind:value={nextConfirmation} autocomplete="new-password" data-testid="e2ee-passphrase-confirm" />
        </label>
      </div>
      {#if changeIssue !== null}
        <p class="issue" role="alert">{changeIssue}</p>
      {/if}
      <button type="button" class="button-secondary ui-compact" disabled={!canChange} data-testid="e2ee-passphrase-submit" onclick={() => void changePhrase()}>
        <Icon name="key" size={14} />
        <span>{busy === "change" ? "Changement de la phrase…" : "Changer la phrase"}</span>
      </button>
    </fieldset>
  {/if}

  <fieldset class="ui-section">
    <legend>Sauvegarder le trousseau</legend>
    <p class="ui-hint">
      La sauvegarde regroupe votre identité, les clés de vos correspondants et vos codes de sécurité vérifiés. Saisissez
      votre phrase de récupération : elle déchiffre votre identité sur cet appareil puis chiffre le fichier
      (PBKDF2-SHA256, 600 000 itérations, AES-256-GCM). Le serveur ne reçoit jamais la sauvegarde.
    </p>
    <div class="fields">
      <label class="field">
        <span>Phrase de passe</span>
        <input
          type="password"
          bind:value={passphrase}
          autocomplete="new-password"
          placeholder="10 caractères ou plus"
          data-testid="e2ee-backup-passphrase"
        />
      </label>
      <label class="field">
        <span>Confirmation</span>
        <input type="password" bind:value={confirmation} autocomplete="new-password" data-testid="e2ee-backup-confirm" />
      </label>
    </div>
    {#if exportIssue !== null}
      <p class="issue" role="alert">{exportIssue}</p>
    {/if}
    <button type="button" class="button-primary ui-compact" disabled={!canExport} data-testid="e2ee-backup-download" onclick={() => void exportKeys()}>
      <Icon name="download" size={14} />
      <span>{busy === "export" ? "Chiffrement de la sauvegarde…" : "Télécharger la sauvegarde chiffrée"}</span>
    </button>
  </fieldset>

  <fieldset class="ui-section">
    <legend>Restaurer sur cet appareil</legend>
    <p class="ui-hint">
      Importez une sauvegarde de ce compte (ou une ancienne clé de récupération). Son intégrité est vérifiée avant toute
      écriture : une sauvegarde altérée, d'un autre compte ou trop faible est refusée.
    </p>
    <div class="fields">
      <label class="field">
        <span>Fichier de sauvegarde</span>
        <input type="file" accept="application/json,.json" data-testid="e2ee-restore-file" onchange={pick} />
      </label>
      <label class="field">
        <span>Phrase de passe</span>
        <input type="password" bind:value={restorePassphrase} autocomplete="off" data-testid="e2ee-restore-passphrase" />
      </label>
    </div>
    <button
      type="button"
      class="button-secondary ui-compact"
      disabled={kit === null || restoreFile === null || restorePassphrase === "" || busy !== null}
      data-testid="e2ee-restore"
      onclick={() => void restore()}
    >
      <Icon name="key" size={14} />
      <span>{busy === "restore" ? "Vérification et restauration…" : "Restaurer"}</span>
    </button>
  </fieldset>

  {#if notice !== null}
    <p class="notice" role="status" data-testid="e2ee-backup-notice">{notice}</p>
  {/if}
  {#if failure !== null}
    <p class="issue" role="alert" data-testid="e2ee-backup-error">{failure}</p>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .status {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    color: var(--text-normal);
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    margin: 8px 0 12px;
  }
  .field {
    display: flex;
    flex: 1 1 220px;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .field input {
    min-width: 0;
  }
  code {
    font-variant-numeric: tabular-nums;
  }
  .notice {
    margin: 0;
    color: var(--text-normal);
  }
  .issue {
    margin: 0 0 8px;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  .devices {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  .devices li {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }
  .tag {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-tertiary, rgba(255, 255, 255, 0.06));
    color: var(--text-normal);
    font-size: 0.75rem;
  }
  .danger {
    color: var(--text-danger);
  }
</style>
