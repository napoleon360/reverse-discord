<script lang="ts">
  import { onMount } from "svelte";
  import type { DmChannel } from "../lib/api";
  import type { SafetyCode } from "../lib/e2ee";
  import { passphraseIssue } from "../lib/e2ee";
  import { formatDate } from "../lib/format";
  import {
    acknowledgeDevices,
    confirmPeerKey,
    createIdentity,
    downloadKeyring,
    inspectPeer,
    keepLocalIdentity,
    prepareIdentity,
    readdThisDevice,
    restoreBackup,
    safetyFor,
    secretState,
    upgradeKeys,
  } from "../lib/secretDm";
  import type { DeviceView } from "../lib/secretDm";
  import Icon from "./Icon.svelte";

  type Props = { channel: DmChannel; title: string };

  let { channel, title }: Props = $props();

  let open = $state(false);
  let code = $state<SafetyCode | null>(null);
  let computing = $state(false);
  let passphrase = $state("");
  let newPassphrase = $state("");
  let restorePassphrase = $state("");
  let restoreFile = $state<File | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);

  const status = $derived($secretState.status);
  const changed = $derived($secretState.changed[channel.id] === true);
  const verified = $derived($secretState.verified[channel.id] === true);
  const forward = $derived($secretState.forward[channel.id] === true);
  const deviceAlert = $derived($secretState.deviceAlerts[channel.id] ?? null);
  const peerDevices = $derived<DeviceView[]>($secretState.peerDevices[channel.id] ?? []);
  const ownDevices = $derived<DeviceView[]>($secretState.devices);
  const exportIssue = $derived(passphrase === "" ? null : passphraseIssue(passphrase));
  const newIssue = $derived(newPassphrase === "" ? null : passphraseIssue(newPassphrase));
  const chosenPassphrase = $derived(newPassphrase === "" ? null : newPassphrase);
  const statusLabel = $derived(
    status === "ready"
      ? "Clé prête"
      : status === "loading"
        ? "Préparation…"
        : status === "revoked"
          ? "Appareil retiré"
          : "Action requise",
  );

  async function revealCode(): Promise<void> {
    open = true;
    if (code !== null || computing) {
      return;
    }
    computing = true;
    try {
      code = await safetyFor(channel);
      notice = code === null ? "Clé de votre correspondant introuvable." : null;
    } catch (failure) {
      notice = failure instanceof Error ? failure.message : "Calcul impossible.";
    } finally {
      computing = false;
    }
  }

  async function act(task: () => Promise<string | null | unknown>, success: string | null = null): Promise<void> {
    busy = true;
    try {
      const outcome = await task();
      notice = typeof outcome === "string" ? outcome : success;
      if (typeof outcome !== "string") {
        code = null;
        newPassphrase = "";
      }
    } finally {
      busy = false;
    }
  }

  function pickFile(event: Event): void {
    restoreFile = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
  }

  $effect(() => {
    if (changed) {
      code = null;
    }
  });

  onMount(() => {
    void prepareIdentity();
  });

  $effect(() => {
    if (status === "ready" || status === "needs-upgrade" || status === "revoked") {
      void inspectPeer(channel);
    }
  });
</script>

{#snippet deviceList(devices: DeviceView[], label: string, testid: string)}
  {#if devices.length === 0}
    <p class="muted" data-testid={`${testid}-empty`}>Aucun appareil prêt pour la confidentialité persistante.</p>
  {:else}
    <ul class="devices" aria-label={label} data-testid={testid}>
      {#each devices as entry (entry.id)}
        <li data-device={entry.id} data-fresh={entry.fresh ? "yes" : "no"}>
          <Icon name="key" size={14} />
          <code>{entry.fingerprint}</code>
          <span class="muted">ajouté le {formatDate(entry.addedAt)}</span>
          {#if entry.current}
            <span class="state">Cet appareil</span>
          {/if}
          {#if entry.fresh}
            <span class="state fresh">Nouveau</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet newPassphraseField()}
  <span class="row">
    <input
      type="password"
      bind:value={newPassphrase}
      placeholder="Phrase de récupération (recommandée)"
      aria-label="Phrase de récupération de votre identité"
      autocomplete="new-password"
      data-testid="secret-new-passphrase"
    />
  </span>
  {#if newIssue !== null}
    <span class="muted">{newIssue}</span>
  {:else if newPassphrase === ""}
    <span class="muted" data-testid="secret-no-passphrase-warning">
      Sans phrase de récupération, perdre cet appareil rend votre identité irrécupérable.
    </span>
  {/if}
{/snippet}

<section class="secret ui-glass" aria-label="Conversation secrète" data-testid="secret-panel" data-rcord-protected="secret">
  <div class="banner">
    <span class="lock" aria-hidden="true"><Icon name="lock" size={16} /></span>
    <span class="headline">
      <strong>Conversation secrète</strong>
      <span class="muted">
        {forward
          ? "Chiffrée de bout en bout par appareil (X3DH, Double Ratchet, AES-256-GCM) : le serveur ne voit que du texte chiffré."
          : "Chiffrée de bout en bout (ECDH P-256, AES-256-GCM) : le serveur ne voit que du texte chiffré."}
      </span>
    </span>
    <span class="state" data-testid="secret-status" data-status={status}>{statusLabel}</span>
    {#if forward}
      <span class="state checked" data-testid="secret-forward-badge">
        <Icon name="shield-check" size={12} />
        Confidentialité persistante
      </span>
    {/if}
    {#if status === "ready" && !changed}
      <span class="state" class:checked={verified} data-testid="secret-verified" data-verified={verified ? "yes" : "no"}>
        {verified ? "Code vérifié" : "Code non vérifié"}
      </span>
    {/if}
    <button type="button" class="button-quiet" data-testid="secret-safety-open" onclick={() => void revealCode()}>
      <Icon name="shield-check" size={14} />
      <span>Code de sécurité et appareils</span>
    </button>
  </div>

  {#if changed}
    <p class="warning" role="alert" data-testid="secret-key-changed">
      <Icon name="alert" size={14} />
      <span>
        La clé de sécurité de {title} a changé. L'envoi est suspendu : comparez de nouveau le code avec {title}, puis
        confirmez la nouvelle clé.
      </span>
      <span class="row">
        <button type="button" class="button-quiet" data-testid="secret-key-review" onclick={() => void revealCode()}>
          Voir le code de sécurité
        </button>
        <button
          type="button"
          class="button-primary"
          disabled={busy}
          data-testid="secret-key-confirm"
          onclick={() => void act(() => confirmPeerKey(channel, false))}
        >
          Confirmer la nouvelle clé
        </button>
      </span>
    </p>
  {:else if deviceAlert !== null}
    <p class="warning" role="alert" data-testid="secret-device-alert">
      <Icon name="alert" size={14} />
      <span>{deviceAlert}. Comparez les empreintes avec {title} si vous ne vous y attendiez pas.</span>
      <span class="row">
        <button type="button" class="button-quiet" data-testid="secret-device-review" onclick={() => void revealCode()}>
          Voir les appareils
        </button>
        <button
          type="button"
          class="button-primary"
          disabled={busy}
          data-testid="secret-device-acknowledge"
          onclick={() => void act(() => acknowledgeDevices(channel), "Liste d'appareils prise en compte.")}
        >
          J'ai pris connaissance
        </button>
      </span>
    </p>
  {/if}

  {#if status === "missing"}
    <div class="action column">
      <span>Cet appareil n'a pas encore de clé de chiffrement.</span>
      {@render newPassphraseField()}
      <button
        type="button"
        class="button-primary"
        disabled={busy || newIssue !== null}
        data-testid="secret-create-key"
        onclick={() => void act(() => createIdentity(chosenPassphrase))}
      >
        Créer ma clé
      </button>
    </div>
  {:else if status === "needs-upgrade"}
    <div class="action column" data-testid="secret-upgrade-needed">
      <span>
        Activez la confidentialité persistante : chaque appareil reçoit ses propres clés, renouvelées à chaque message.
        Vos anciens messages restent lisibles.
      </span>
      {@render newPassphraseField()}
      <button
        type="button"
        class="button-primary"
        disabled={busy || newIssue !== null}
        data-testid="secret-upgrade"
        onclick={() => void act(() => upgradeKeys(chosenPassphrase), "Confidentialité persistante activée.")}
      >
        Activer la confidentialité persistante
      </button>
    </div>
  {:else if status === "revoked"}
    <p class="action" data-testid="secret-device-revoked">
      <span>Cet appareil a été retiré de votre liste d'appareils depuis un autre appareil.</span>
      <button
        type="button"
        class="button-primary"
        disabled={busy}
        data-testid="secret-device-readd"
        onclick={() => void act(readdThisDevice, "Appareil ajouté de nouveau.")}
      >
        Ajouter de nouveau cet appareil
      </button>
    </p>
  {:else if status === "devices-full"}
    <p class="action" data-testid="secret-devices-full">
      Votre compte a déjà 5 appareils de confidentialité persistante : retirez-en un depuis un appareil autorisé
      (Paramètres, Chiffrement), puis rechargez cette page.
    </p>
  {:else if status === "needs-recovery" || status === "conflict"}
    <div class="action column" data-testid="secret-recovery-needed">
      <span>
        {status === "conflict"
          ? "Une autre clé a été publiée depuis un autre appareil. Gardez la clé de cet appareil ou importez votre sauvegarde de clés."
          : "Votre clé est sur un autre appareil. Importez votre sauvegarde de clés (ou une ancienne clé de récupération) pour relire vos conversations secrètes."}
      </span>
      <span class="row">
        <input type="file" accept="application/json,.json" aria-label="Fichier de sauvegarde des clés" data-testid="secret-restore-file" onchange={pickFile} />
        <input type="password" bind:value={restorePassphrase} placeholder="Phrase de passe" aria-label="Phrase de passe de la sauvegarde" autocomplete="off" data-testid="secret-restore-passphrase" />
        <button
          type="button"
          class="button-primary"
          disabled={busy || restoreFile === null || restorePassphrase === ""}
          data-testid="secret-restore"
          onclick={() => void act(async () => (restoreFile === null ? null : (await restoreBackup(restoreFile, restorePassphrase)).error), "Clés restaurées.")}
        >
          Importer
        </button>
      </span>
      <span class="row">
        {#if status === "conflict"}
          <button type="button" class="button-quiet" disabled={busy} onclick={() => void act(keepLocalIdentity)}>
            Garder la clé de cet appareil
          </button>
        {/if}
        <button type="button" class="button-quiet danger" disabled={busy} data-testid="secret-reset-key" onclick={() => void act(() => createIdentity(null))}>
          Créer une nouvelle clé (les anciens messages deviendront illisibles)
        </button>
      </span>
    </div>
  {/if}

  {#if $secretState.error}
    <p class="error" role="alert" data-testid="secret-error">{$secretState.error}</p>
  {/if}

  {#if open}
    <div class="safety" role="dialog" aria-modal="false" aria-label="Code de sécurité et appareils" data-testid="secret-safety">
      <header>
        <Icon name="shield-check" size={18} />
        <h3>Code de sécurité avec {title}</h3>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer le code de sécurité" onclick={() => (open = false)}>
          <Icon name="close" size={14} />
        </button>
      </header>
      <p class="muted">
        Comparez ce code avec {title}, de vive voix ou en personne. S'il est identique sur vos deux appareils, aucun
        intermédiaire ne s'est glissé entre vous.
      </p>
      {#if computing}
        <p class="muted">Calcul du code…</p>
      {:else if code !== null}
        <ol class="digits" data-testid="secret-safety-digits" data-code={code.digits}>
          {#each code.groups as group, index (index)}
            <li>{group}</li>
          {/each}
        </ol>
        <div class="emojis" data-testid="secret-safety-emojis" role="img" aria-label="Grille d'emojis de sécurité">
          {#each code.emojis as emoji, index (index)}
            <span>{emoji}</span>
          {/each}
        </div>
        <span class="row">
          <button
            type="button"
            class="button-primary"
            disabled={busy || (verified && !changed)}
            data-testid="secret-mark-verified"
            onclick={() => void act(() => confirmPeerKey(channel, true), "Code marqué comme vérifié.")}
          >
            <Icon name="shield-check" size={14} />
            <span>{verified && !changed ? "Code vérifié" : "Les codes sont identiques : marquer comme vérifié"}</span>
          </button>
        </span>
      {/if}
      <div class="recovery">
        <h4><Icon name="users" size={14} /> Appareils de {title}</h4>
        {@render deviceList(peerDevices, `Appareils de ${title}`, "secret-peer-devices")}
        <h4><Icon name="key" size={14} /> Vos appareils</h4>
        {@render deviceList(ownDevices, "Vos appareils", "secret-own-devices")}
        <p class="muted">
          Chaque message est chiffré séparément pour chacun de ces appareils. Un appareil ajouté ne peut pas lire les
          messages envoyés avant son ajout.
        </p>
      </div>
      <div class="recovery">
        <h4><Icon name="key" size={14} /> Sauvegarde des clés</h4>
        <p class="muted">
          {$secretState.protectedKeys
            ? "Saisissez votre phrase de récupération : elle déchiffre votre identité sur cet appareil puis chiffre le fichier (PBKDF2, 600 000 itérations). Le fichier contient aussi les clés de vos correspondants et les codes déjà vérifiés."
            : "Votre identité n'est protégée par aucune phrase de récupération : elle ne peut pas être sauvegardée. Protégez-la depuis Paramètres, Chiffrement."}
        </p>
        <span class="row">
          <input
            type="password"
            bind:value={passphrase}
            placeholder="Phrase de récupération (10 caractères ou plus)"
            aria-label="Phrase de récupération pour la sauvegarde des clés"
            autocomplete="current-password"
            data-testid="secret-recovery-passphrase"
          />
          <button
            type="button"
            class="button-primary"
            disabled={busy || (status !== "ready" && status !== "needs-upgrade") || passphrase === "" || exportIssue !== null}
            data-testid="secret-recovery-download"
            onclick={() => void act(() => downloadKeyring(passphrase), "Sauvegarde des clés téléchargée.")}
          >
            <Icon name="download" size={14} />
            <span>Télécharger</span>
          </button>
        </span>
        {#if exportIssue}
          <span class="muted">{exportIssue}</span>
        {/if}
      </div>
      {#if notice}
        <p class="notice" role="status" data-testid="secret-notice">{notice}</p>
      {/if}
    </div>
  {/if}
</section>

<style>
  .secret {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 8px 16px 0;
    padding: 10px 12px;
    border-radius: var(--rcord-radius-md, 10px);
    border: 1px solid color-mix(in srgb, var(--rcord-success, #22c55e) 45%, transparent);
  }
  .banner,
  .action,
  .row,
  .warning,
  .safety header {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .column {
    flex-direction: column;
    align-items: flex-start;
  }
  .lock {
    display: inline-flex;
    color: var(--rcord-success, #22c55e);
  }
  .headline {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 200px;
  }
  .muted {
    color: var(--text-muted);
    font-size: 0.85rem;
  }
  .state {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    font-size: 0.75rem;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-tertiary, rgba(255, 255, 255, 0.06));
    color: var(--rcord-text-strong);
  }
  .state[data-status="ready"],
  .state.checked {
    color: color-mix(in srgb, var(--rcord-text-success, #22c55e) 60%, var(--rcord-text-strong));
  }
  .warning,
  .error {
    margin: 0;
    color: var(--rcord-text-warning, #f59e0b);
  }
  .error {
    color: var(--rcord-text-danger, #fb7185);
  }
  .safety {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle, rgba(255, 255, 255, 0.08));
  }
  .safety h3 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
  }
  .digits {
    display: grid;
    grid-template-columns: repeat(4, max-content);
    gap: 6px 18px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 1.05rem;
    letter-spacing: 0.08em;
  }
  .emojis {
    display: grid;
    grid-template-columns: repeat(4, 2.2rem);
    gap: 6px;
    font-size: 1.6rem;
    line-height: 2.2rem;
    text-align: center;
  }
  .recovery h4 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
  .recovery input,
  .action input {
    min-width: 220px;
  }
  .danger {
    color: var(--rcord-danger, #ef4444);
  }
  .notice {
    margin: 0;
  }
  .devices {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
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
  .devices code {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
  }
  .state.fresh {
    color: var(--rcord-text-warning, #f59e0b);
  }
  .recovery {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
