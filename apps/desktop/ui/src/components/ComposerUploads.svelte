<script lang="ts">
  import { formatBytes } from "../lib/format";
  import { pausable, percentOf, transferStatus } from "../lib/transferText";
  import { fetchLimits, pauseTransfer, resumeTransfer, resumeWith, transfers } from "../lib/transfers";
  import type { Transfer, UploadLimits } from "../lib/transfers";
  import Icon from "./Icon.svelte";

  type Upload = {
    key: number;
    file: File | null;
    transfer: number | null;
    name: string;
    size: number;
    preview: string | null;
    progress: number;
    status: "uploading" | "done" | "error";
    error: string | null;
    spoiler: boolean;
    sensitive: boolean;
  };

  type Props = {
    uploads: readonly Upload[];
    onannotate: (key: number, file: File) => void;
    onspoiler: (key: number, spoiler: boolean) => void;
    onsensitive: (key: number, sensitive: boolean) => void;
    onremove: (key: number) => void;
    sealed?: boolean;
  };

  let { uploads, onannotate, onspoiler, onsensitive, onremove, sealed = false }: Props = $props();

  let limits = $state<UploadLimits | null>(null);
  let resumeFor = $state<number | null>(null);
  let resumeError = $state<string | null>(null);
  let picker = $state<HTMLInputElement>();

  const tracked = $derived(new Map($transfers.map((entry) => [entry.key, entry])));

  function entryOf(upload: Upload): Transfer | null {
    return upload.transfer === null ? null : (tracked.get(upload.transfer) ?? null);
  }

  function chooseAgain(transfer: number): void {
    resumeFor = transfer;
    resumeError = null;
    picker?.click();
  }

  async function picked(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    const transfer = resumeFor;
    resumeFor = null;
    if (file !== null && transfer !== null) {
      resumeError = await resumeWith(transfer, file);
    }
  }

  let asked = 0;

  const footprint = $derived(
    `${uploads.length}:${uploads.filter((upload) => upload.status !== "uploading").length}:${uploads.filter((upload) => entryOf(upload)?.sessionId != null).length}`,
  );

  $effect(() => {
    void footprint;
    asked += 1;
    const ask = asked;
    fetchLimits().then(
      (loaded) => {
        if (ask === asked) {
          limits = loaded;
        }
      },
      () => {
        if (ask === asked) {
          limits = null;
        }
      },
    );
  });
</script>

<div class="uploads-box">
  {#if limits !== null}
    {@const room = limits.allowance_bytes < limits.max_file_bytes ? limits.allowance_bytes : limits.storage_remaining_bytes}
    <p class="limits" data-testid="upload-limits">
      Jusqu'à {formatBytes(limits.max_file_bytes)} par fichier{room === null ? "" : ` · ${formatBytes(Math.max(0, room))} d'espace restant`}
    </p>
  {/if}
  {#if resumeError !== null}
    <p class="limits failed" role="alert" data-testid="upload-resume-error">{resumeError}</p>
  {/if}
  <ul class="uploads" aria-label="Pièces jointes à envoyer">
    {#each uploads as upload (upload.key)}
      {@const entry = entryOf(upload)}
      {@const failed = upload.status === "error" || entry?.state === "failed"}
      <li class="upload" class:failed class:veiled={upload.spoiler} class:broken={entry?.state === "interrupted"} data-testid="upload-item" data-transfer-state={entry?.state ?? upload.status}>
        {#if upload.preview}
          <img src={upload.preview} alt={`Aperçu de ${upload.name}`} />
        {:else}
          <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
        {/if}
        <span class="upload-text">
          <span class="upload-name">{upload.name}</span>
          <span class="upload-meta" data-testid="upload-meta" aria-live="polite">
            {#if upload.status === "error"}
              {upload.error}
            {:else if entry !== null && upload.status === "uploading"}
              {transferStatus(entry)}
            {:else if upload.status === "uploading"}
              Envoi… {Math.round(upload.progress * 100)} %
            {:else}
              {formatBytes(upload.size)} · prêt
            {/if}
          </span>
          {#if upload.status === "uploading"}
            <progress
              max="100"
              value={entry === null ? Math.round(upload.progress * 100) : entry.state === "hashing" ? Math.floor(entry.hashed * 100) : percentOf(entry)}
              aria-label={`Progression de l'envoi de ${upload.name}`}
            ></progress>
          {/if}
        </span>
        {#if entry !== null && upload.status === "uploading"}
          {#if pausable(entry)}
            <button
              type="button"
              class="icon-button control"
              title="Mettre en pause"
              aria-label={`Mettre en pause l'envoi de ${upload.name}`}
              data-testid="upload-pause"
              onclick={() => pauseTransfer(entry.key)}
            >
              <Icon name="pause" size={14} />
            </button>
          {:else if entry.state === "paused"}
            <button
              type="button"
              class="icon-button control"
              title="Reprendre"
              aria-label={`Reprendre l'envoi de ${upload.name}`}
              data-testid="upload-resume"
              onclick={() => resumeTransfer(entry.key)}
            >
              <Icon name="play" size={14} />
            </button>
          {:else if entry.state === "interrupted"}
            <button
              type="button"
              class="button-secondary ui-compact"
              data-testid="upload-choose-again"
              onclick={() => chooseAgain(entry.key)}
            >
              Choisir le fichier
            </button>
          {/if}
        {/if}
        {#if upload.preview && upload.file !== null && upload.status !== "error"}
          {@const original = upload.file}
          <button
            type="button"
            class="icon-button"
            title="Annoter"
            aria-label={`Annoter ${upload.name}`}
            data-testid="upload-annotate"
            onclick={() => onannotate(upload.key, original)}
          >
            <Icon name="pencil" size={14} />
          </button>
        {/if}
        {#if sealed}
          <span class="spoiler-toggle sealed" title="Chiffré sur cet appareil avant l'envoi" data-testid="upload-sealed">
            <Icon name="lock" size={12} />
            <span>Chiffré</span>
          </span>
        {:else}
          <label class="spoiler-toggle" title="Marquer comme spoiler">
            <input
              type="checkbox"
              checked={upload.spoiler}
              aria-label={`Marquer ${upload.name} comme spoiler`}
              data-testid="upload-spoiler"
              onchange={(event) => onspoiler(upload.key, (event.currentTarget as HTMLInputElement).checked)}
            />
            <span>Spoiler</span>
          </label>
          <label class="spoiler-toggle" title="Média sensible : masqué chez les autres jusqu'à leur clic">
            <input
              type="checkbox"
              checked={upload.sensitive}
              aria-label={`Marquer ${upload.name} comme sensible`}
              data-testid="upload-sensitive"
              onchange={(event) => onsensitive(upload.key, (event.currentTarget as HTMLInputElement).checked)}
            />
            <span>Sensible</span>
          </label>
        {/if}
        <button
          type="button"
          class="icon-button remove"
          title={upload.status === "uploading" ? "Annuler l'envoi" : "Retirer"}
          aria-label={upload.status === "uploading" ? `Annuler l'envoi de ${upload.name}` : `Retirer ${upload.name}`}
          data-testid="upload-remove"
          onclick={() => onremove(upload.key)}
        >
          <Icon name="close" size={14} />
        </button>
      </li>
    {/each}
  </ul>
  <input bind:this={picker} type="file" class="picker" tabindex="-1" aria-hidden="true" onchange={picked} />
</div>

<style>
  .uploads-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    background-color: var(--bg-secondary);
  }
  .limits {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .limits.failed {
    color: var(--text-danger);
  }
  .uploads {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .upload {
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    width: min(320px, 100%);
    padding: 6px;
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    background-color: var(--bg-primary);
  }
  .upload.failed {
    border-color: var(--danger-line);
  }
  .upload img,
  .file-icon {
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: var(--radius-md);
  }
  .upload img {
    object-fit: cover;
  }
  .upload.veiled img {
    filter: blur(6px);
  }
  .spoiler-toggle {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-weight: 600;
    cursor: pointer;
  }
  .upload.veiled .spoiler-toggle {
    color: var(--text-accent);
  }
  .file-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .upload-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .upload-name {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .upload-meta {
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
  }
  .upload.failed .upload-meta {
    color: var(--text-danger);
  }
  .upload.broken {
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .upload.broken .upload-text {
    flex: 1 1 calc(100% - 58px);
  }
  progress {
    width: 100%;
    height: 4px;
    accent-color: var(--brand);
  }
  .control,
  .remove {
    flex: none;
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 50%;
  }
  .picker {
    display: none;
  }
  @media (max-width: 767px) {
    .upload {
      flex-wrap: wrap;
      justify-content: flex-end;
      width: 100%;
    }
    .upload-text {
      flex: 1 1 calc(100% - 58px);
    }
    .control,
    .remove {
      width: 44px;
      height: 44px;
    }
  }
</style>
