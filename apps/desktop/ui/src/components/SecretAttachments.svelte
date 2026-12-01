<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import type { Attachment, DmChannel, Id } from "../lib/api";
  import type { SecretFile } from "../lib/e2ee";
  import { formatBytes } from "../lib/format";
  import { openSecretFile, saveSecretFile } from "../lib/secretDm";
  import type { OpenedFile } from "../lib/secretDm";
  import Icon from "./Icon.svelte";

  type Props = { channel: DmChannel; messageId: Id; files: SecretFile[]; attachments: Attachment[] };

  type View = { state: "idle" | "opening" | "open" | "error"; opened: OpenedFile | null; error: string | null };

  const AUTO_OPEN_BYTES = 15 * 1024 * 1024;

  let { channel, messageId, files, attachments }: Props = $props();

  let views = $state<Record<Id, View>>({});
  let saving = $state<Record<Id, boolean>>({});
  let destroyed = false;

  const listed = $derived(
    files.map((file) => ({
      file,
      attachment: attachments.find((entry) => entry.id === file.id && entry.encrypted === true) ?? null,
    })),
  );
  const orphans = $derived(
    attachments.filter((entry) => entry.encrypted === true && !files.some((file) => file.id === entry.id)),
  );

  function kindOf(file: SecretFile): "image" | "audio" | "video" | "file" {
    const family = file.type.split("/")[0];
    return family === "image" || family === "audio" || family === "video" ? family : "file";
  }

  async function open(file: SecretFile, attachment: Attachment): Promise<void> {
    const current = views[file.id];
    if (current?.state === "opening" || current?.state === "open") {
      return;
    }
    views = { ...views, [file.id]: { state: "opening", opened: null, error: null } };
    try {
      const opened = await openSecretFile(channel, messageId, file, attachment);
      if (destroyed) {
        opened.release();
        return;
      }
      views = { ...views, [file.id]: { state: "open", opened, error: null } };
    } catch (failure) {
      views = {
        ...views,
        [file.id]: { state: "error", opened: null, error: failure instanceof Error ? failure.message : "Fichier illisible." },
      };
    }
  }

  async function save(file: SecretFile, attachment: Attachment): Promise<void> {
    if (saving[file.id]) {
      return;
    }
    saving = { ...saving, [file.id]: true };
    const failure = await saveSecretFile(channel, file, attachment);
    saving = { ...saving, [file.id]: false };
    if (failure !== null) {
      views = { ...views, [file.id]: { state: "error", opened: null, error: failure } };
    }
  }

  $effect(() => {
    for (const { file, attachment } of listed) {
      if (attachment !== null && kindOf(file) !== "file" && file.size <= AUTO_OPEN_BYTES) {
        untrack(() => void open(file, attachment));
      }
    }
  });

  onDestroy(() => {
    destroyed = true;
    for (const view of Object.values(views)) {
      view.opened?.release();
    }
  });
</script>

<div class="secret-files" data-testid="secret-files">
  {#each listed as { file, attachment } (file.id)}
    {@const view = views[file.id]}
    {@const inline = view?.opened?.inline ?? null}
    <div class="secret-file" data-testid="secret-file" data-state={view?.state ?? "idle"}>
      {#if attachment === null}
        <span class="file-card unavailable">
          <span class="file-icon" aria-hidden="true"><Icon name="file" size={20} /></span>
          <span class="file-text">
            <span class="file-name">{file.name}</span>
            <span class="file-meta">Fichier chiffré indisponible</span>
          </span>
        </span>
      {:else if view?.state === "open" && view.opened !== null && inline?.startsWith("image/")}
        <figure class="media">
          <img src={view.opened.url} alt={file.name} data-testid="secret-image" />
          <figcaption>
            <span class="lock"><Icon name="lock" size={12} />Chiffré de bout en bout</span>
            <span class="file-meta">{formatBytes(file.size)}</span>
          </figcaption>
        </figure>
      {:else if view?.state === "open" && view.opened !== null && inline?.startsWith("audio/")}
        <figure class="media">
          <audio controls src={view.opened.url} aria-label={`Lecture de ${file.name}`}></audio>
          <figcaption><span class="file-name plain">{file.name}</span><span class="lock"><Icon name="lock" size={12} />Chiffré</span></figcaption>
        </figure>
      {:else if view?.state === "open" && view.opened !== null && inline?.startsWith("video/")}
        <figure class="media">
          <video controls src={view.opened.url} aria-label={`Lecture vidéo de ${file.name}`}>
            <track kind="captions" />
          </video>
          <figcaption><span class="file-name plain">{file.name}</span><span class="lock"><Icon name="lock" size={12} />Chiffré</span></figcaption>
        </figure>
      {:else}
        <div class="file-card">
          <span class="file-icon" aria-hidden="true"><Icon name={kindOf(file) === "image" ? "image" : "file"} size={20} /></span>
          <span class="file-text">
            <span class="file-name">{file.name}</span>
            <span class="file-meta">
              {formatBytes(file.size)} · {view?.state === "opening"
                ? "Déchiffrement…"
                : view?.state === "error"
                  ? (view.error ?? "Fichier illisible")
                  : "Chiffré de bout en bout"}
            </span>
          </span>
          {#if kindOf(file) !== "file" && view?.state !== "opening" && view?.state !== "error"}
            <button
              type="button"
              class="button-secondary ui-compact"
              data-testid="secret-file-open"
              onclick={() => void open(file, attachment)}
            >
              Déchiffrer
            </button>
          {/if}
        </div>
      {/if}
      {#if attachment !== null}
        <button
          type="button"
          class="icon-button save"
          title="Déchiffrer et enregistrer"
          aria-label={`Déchiffrer et enregistrer ${file.name}`}
          data-testid="secret-file-save"
          disabled={saving[file.id] === true}
          onclick={() => void save(file, attachment)}
        >
          <Icon name="download" size={16} />
        </button>
      {/if}
    </div>
  {/each}
  {#each orphans as orphan (orphan.id)}
    <span class="file-card unavailable" data-testid="secret-file-orphan">
      <span class="file-icon" aria-hidden="true"><Icon name="lock" size={20} /></span>
      <span class="file-text">
        <span class="file-name">Fichier chiffré</span>
        <span class="file-meta">Clé absente du message : contenu illisible</span>
      </span>
    </span>
  {/each}
</div>

<style>
  .secret-files {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 6px;
    min-width: 0;
  }
  .secret-file {
    display: flex;
    align-items: flex-start;
    gap: 4px;
    max-width: 100%;
    min-width: 0;
  }
  .media {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: min(440px, 100%);
    margin: 0;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
  }
  .media img,
  .media video {
    display: block;
    max-width: 100%;
    max-height: 320px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .media audio {
    width: min(360px, 100%);
  }
  figcaption {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .lock {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .file-card {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(440px, 100%);
    min-width: 0;
    padding: 10px 12px 10px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
  }
  .file-card.unavailable {
    color: var(--text-muted);
  }
  .file-icon {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.5rem;
    height: 2.5rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .file-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .file-name {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .file-name.plain {
    flex: 1;
    min-width: 0;
  }
  .file-meta {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .save {
    flex: none;
    width: 28px;
    height: 28px;
  }
  @media (max-width: 767px) {
    .save {
      width: 44px;
      height: 44px;
    }
  }
</style>
