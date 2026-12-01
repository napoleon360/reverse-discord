<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { passphraseIssue } from "../../lib/e2ee";
  import type { SecretVaultStatus } from "../../lib/secretGate";
  import Icon from "../Icon.svelte";

  type Kit = typeof import("../../lib/secretDm");

  const STATUS_LABELS: Readonly<Record<SecretVaultStatus, string>> = {
    loading: "Vérification de la clé de cet appareil…",
    ready: "Une clé de chiffrement est active sur cet appareil.",
    missing: "Cet appareil n'a pas encore de clé de chiffrement : elle sera créée à votre première conversation secrète.",
    "needs-recovery": "Votre clé est sur un autre appareil : restaurez votre sauvegarde pour relire vos conversations secrètes ici.",
    conflict: "Une autre clé a été publiée depuis un autre appareil : restaurez la sauvegarde de la clé que vous voulez garder.",
    error: "La clé de cet appareil n'a pas pu être lue.",
  };

  let kit = $state<Kit | null>(null);
  let status = $state<SecretVaultStatus>("loading");
  let keyId = $state<string | null>(null);
  let size = $state<{ peers: number; trusted: number } | null>(null);
  let passphrase = $state("");
  let confirmation = $state("");
  let restoreFile = $state<File | null>(null);
  let restorePassphrase = $state("");
  let busy = $state<"export" | "restore" | null>(null);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let unsubscribe: (() => void) | null = null;

  const exportIssue = $derived(
    passphrase === ""
      ? null
      : (passphraseIssue(passphrase) ?? (confirmation !== "" && confirmation !== passphrase ? "Les deux phrases de passe diffèrent." : null)),
  );
  const canExport = $derived(
    kit !== null && status === "ready" && busy === null && passphrase !== "" && confirmation === passphrase && exportIssue === null,
  );
  const shownKey = $derived(keyId === null ? null : (keyId.match(/.{1,4}/g) ?? []).join(" "));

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
    await kit.createIdentity();
    await refreshSize(kit);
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

<div class="pane" data-testid="settings-panel-encryption">
  <fieldset class="ui-section">
    <legend>Clé de cet appareil</legend>
    <p class="status" data-testid="e2ee-backup-status" data-status={status}>
      <Icon name={status === "ready" ? "shield-check" : "lock"} size={16} />
      <span>{STATUS_LABELS[status]}</span>
    </p>
    {#if shownKey !== null && status === "ready"}
      <p class="ui-hint">Empreinte : <code data-testid="e2ee-backup-key">{shownKey}</code></p>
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

  <fieldset class="ui-section">
    <legend>Sauvegarder le trousseau</legend>
    <p class="ui-hint">
      La sauvegarde regroupe votre clé privée, les clés de vos correspondants et vos codes de sécurité vérifiés. Elle est
      chiffrée sur cet appareil par votre phrase de passe (PBKDF2-SHA256, 600 000 itérations, AES-256-GCM) : le serveur
      ne la reçoit jamais.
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
</style>
