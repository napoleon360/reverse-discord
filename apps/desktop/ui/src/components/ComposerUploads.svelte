<script lang="ts">
  import { formatBytes } from "../lib/format";
  import Icon from "./Icon.svelte";

  type Upload = {
    key: number;
    file: File;
    name: string;
    size: number;
    preview: string | null;
    progress: number;
    status: "uploading" | "done" | "error";
    error: string | null;
    spoiler: boolean;
  };

  type Props = {
    uploads: readonly Upload[];
    onannotate: (key: number, file: File) => void;
    onspoiler: (key: number, spoiler: boolean) => void;
    onremove: (key: number) => void;
    sealed?: boolean;
  };

  let { uploads, onannotate, onspoiler, onremove, sealed = false }: Props = $props();
</script>

<ul class="uploads" aria-label="Pièces jointes à envoyer">
  {#each uploads as upload (upload.key)}
    <li class="upload" class:failed={upload.status === "error"} class:veiled={upload.spoiler}>
      {#if upload.preview}
        <img src={upload.preview} alt={`Aperçu de ${upload.name}`} />
      {:else}
        <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
      {/if}
      <span class="upload-text">
        <span class="upload-name">{upload.name}</span>
        <span class="upload-meta">
          {#if upload.status === "error"}
            {upload.error}
          {:else if upload.status === "uploading"}
            Envoi… {Math.round(upload.progress * 100)} %
          {:else}
            {formatBytes(upload.size)} · prêt
          {/if}
        </span>
        {#if upload.status === "uploading"}
          <progress max="1" value={upload.progress} aria-label={`Progression de l'envoi de ${upload.name}`}></progress>
        {/if}
      </span>
      {#if upload.preview && upload.status !== "error"}
        <button
          type="button"
          class="icon-button"
          title="Annoter"
          aria-label={`Annoter ${upload.name}`}
          data-testid="upload-annotate"
          onclick={() => onannotate(upload.key, upload.file)}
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
      {/if}
      <button
        type="button"
        class="icon-button remove"
        title="Retirer"
        aria-label={`Retirer ${upload.name}`}
        onclick={() => onremove(upload.key)}
      >
        <Icon name="close" size={14} />
      </button>
    </li>
  {/each}
</ul>

<style>
  .uploads {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    background-color: var(--bg-secondary);
    list-style: none;
  }
  .upload {
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    width: min(280px, 100%);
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
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .upload.failed .upload-meta {
    color: var(--text-danger);
  }
  progress {
    width: 100%;
    height: 4px;
    accent-color: var(--brand);
  }
  .remove {
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 50%;
  }
  @media (max-width: 767px) {
    .remove {
      width: 44px;
      height: 44px;
    }
  }
</style>
