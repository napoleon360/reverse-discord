<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import { attachmentAlt } from "../lib/embeddedFiles";
  import { motion } from "../lib/avatarMotion";
  import type { Attachment, Id } from "../lib/api";
  import { heldBack, loadLabel } from "../lib/dataSaver";
  import { mediaVeil, stranger } from "../lib/mediaVeil";
  import type { MediaVeil } from "../lib/mediaVeil";
  import { display } from "../lib/displayPrefs";
  import { app } from "../lib/store";
  import { formatBytes } from "../lib/format";
  import { openLightbox } from "../lib/lightbox";
  import { linkClosed, reopened } from "../lib/linkAge";
  import { textPreviewLanguage } from "../lib/chatV2";
  import { favoriteKey, gifFavorites, loadFavorites, toggleFavorite } from "../lib/chatActions";
  import type { LightboxItem } from "../lib/lightbox";
  import { DESKTOP } from "../lib/platform";
  import Icon from "./Icon.svelte";
  import SensitiveTile from "./SensitiveTile.svelte";

  type MediaKind = "image" | "audio" | "video" | "file";

  type Props = {
    attachments: Attachment[];
    savedFiles: readonly Id[];
    authorId?: Id | null;
    adult?: boolean;
    onsave?: (attachmentId: Id | null) => void;
    onrefresh?: () => Promise<boolean>;
  };

  let { attachments, savedFiles, authorId = null, adult = false, onsave, onrefresh }: Props = $props();

  const IMAGE_TYPES: readonly string[] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
  const AUDIO_TYPES: readonly string[] = [
    "audio/mpeg",
    "audio/ogg",
    "audio/wav",
    "audio/flac",
    "audio/mp4",
    "audio/aac",
    "audio/webm",
  ];
  const VIDEO_TYPES: readonly string[] = ["video/mp4", "video/webm", "video/ogg"];
  const THUMB_MAX_WIDTH = 400;
  const THUMB_MAX_HEIGHT = 300;
  const REFRESH_GAP_MS = 30_000;

  let failedMedia = $state<Record<string, string>>({});
  let revealed = $state<Record<string, boolean>>({});
  let fetched = $state<Record<string, boolean>>({});
  let playing = $state<Record<string, boolean>>({});

  let uncovered = $state<Record<string, boolean>>({});

  const circle = $derived({ own: authorId !== null && authorId === $app.user?.id, stranger: stranger($app, authorId) });

  function covered(attachment: Attachment, kind: MediaKind): MediaVeil {
    return (kind !== "image" && kind !== "video") || uncovered[attachment.id] === true
      ? "none"
      : mediaVeil($app.safety, { flagged: adult || attachment.sensitive === true, ...circle });
  }

  function uncover(attachment: Attachment): void {
    uncovered = { ...uncovered, [attachment.id]: true };
  }

  const saver = $derived($app.settings.ui.data_saver_mode === true);

  function waiting(attachment: Attachment, kind: MediaKind): boolean {
    const type = attachment.animated === true ? "image/gif" : (attachment.content_type ?? null);
    return fetched[attachment.id] !== true && heldBack(saver, kind, type, attachment.size_bytes);
  }

  function stillOnly(attachment: Attachment): boolean {
    return attachment.animated === true && $motion.reduced && playing[attachment.id] !== true;
  }

  function picture(attachment: Attachment, url: string): string {
    const thumb = absoluteUrl(attachment.thumb_url) ?? url;
    return attachment.animated === true && !stillOnly(attachment) ? url : thumb;
  }

  function play(attachment: Attachment, on: boolean): void {
    if (attachment.animated === true) {
      playing = { ...playing, [attachment.id]: on };
    }
  }
  let lastRefresh = 0;
  let starNotice = $state<string | null>(null);

  const hasGif = $derived(attachments.some((attachment) => attachment.content_type === "image/gif"));

  $effect(() => {
    if (hasGif) {
      void loadFavorites().catch(() => undefined);
    }
  });

  function gifStarred(attachment: Attachment): boolean {
    return favoriteKey(attachment.id, null, $gifFavorites ?? []) !== null;
  }

  async function starGif(attachment: Attachment): Promise<void> {
    starNotice = await toggleFavorite({
      attachment_id: attachment.id,
      title: attachment.filename.replace(/\.gif$/i, ""),
      width: attachment.width ?? 0,
      height: attachment.height ?? 0,
    });
  }

  const spoilerMode = $derived($display.chat.spoilers);

  function veiled(attachment: Attachment): boolean {
    return (
      covered(attachment, mediaKind(attachment)) !== "none" ||
      (attachment.spoiler === true && spoilerMode !== "always" && revealed[attachment.id] !== true)
    );
  }

  function reveal(attachment: Attachment): void {
    if (spoilerMode === "never") {
      return;
    }
    revealed = { ...revealed, [attachment.id]: true };
  }

  function mediaKind(attachment: Attachment): MediaKind {
    const type = attachment.content_type ?? "";
    if (failedMedia[attachment.id] === attachment.url) {
      return "file";
    }
    if (IMAGE_TYPES.includes(type)) {
      return "image";
    }
    if (AUDIO_TYPES.includes(type)) {
      return "audio";
    }
    return VIDEO_TYPES.includes(type) ? "video" : "file";
  }

  function thumbSize(attachment: Attachment): { width: number; height: number } | null {
    const { width, height } = attachment;
    if (width === null || height === null || width <= 0 || height <= 0) {
      return null;
    }
    const scale = Math.min(THUMB_MAX_WIDTH / width, THUMB_MAX_HEIGHT / height, 1);
    return {
      width: Math.max(Math.round(width * scale), 1),
      height: Math.max(Math.round(height * scale), 1),
    };
  }

  async function mediaFailed(attachment: Attachment): Promise<void> {
    const failedUrl = attachment.url;
    if (failedMedia[attachment.id] === failedUrl) {
      return;
    }
    const now = Date.now();
    if (onrefresh !== undefined && now - lastRefresh > REFRESH_GAP_MS) {
      lastRefresh = now;
      const refreshed = await onrefresh();
      const current = attachments.find((entry) => entry.id === attachment.id);
      if (refreshed && current !== undefined && current.url !== failedUrl) {
        return;
      }
    }
    failedMedia = { ...failedMedia, [attachment.id]: failedUrl };
  }

  async function openAttachment(event: MouseEvent, attachment: Attachment): Promise<void> {
    const url = absoluteUrl(attachment.url);
    if (url === null || onrefresh === undefined || !linkClosed(attachment, url)) {
      return;
    }
    event.preventDefault();
    const tab = DESKTOP ? null : window.open("about:blank", "_blank");
    lastRefresh = Date.now();
    const next = await reopened(url, onrefresh, () => absoluteUrl(attachments.find((entry) => entry.id === attachment.id)?.url));
    if (next === null) {
      app.update((state) => ({ ...state, error: "Ce fichier n’a pas pu s’ouvrir : il a été supprimé, ou le serveur ne répond pas. Réessayez dans un instant." }));
    }
    if (tab === null) {
      if (DESKTOP && next !== null) {
        window.open(next, "_blank", "noopener,noreferrer");
      }
      return;
    }
    if (next === null) {
      tab.close();
      return;
    }
    tab.opener = null;
    tab.location.replace(next);
  }

  function gallery(): LightboxItem[] {
    const items: LightboxItem[] = [];
    for (const attachment of attachments) {
      const url = absoluteUrl(attachment.url);
      if (url !== null && mediaKind(attachment) === "image" && !veiled(attachment)) {
        items.push({
          key: attachment.id,
          src: url,
          fallback: absoluteUrl(attachment.thumb_url),
          original: url,
          name: attachment.filename,
          download: true,
        });
      }
    }
    return items;
  }

  async function zoomAttachment(event: MouseEvent, attachment: Attachment): Promise<void> {
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      await openAttachment(event, attachment);
      return;
    }
    event.preventDefault();
    const url = absoluteUrl(attachment.url);
    if (url !== null && onrefresh !== undefined && linkClosed(attachment, url)) {
      lastRefresh = Date.now();
      await onrefresh();
    }
    openLightbox(gallery(), attachment.id);
  }
</script>

<div class="attachments">
  {#each attachments as attachment (attachment.id)}
    {@const url = absoluteUrl(attachment.url)}
    {@const kind = mediaKind(attachment)}
    {@const size = thumbSize(attachment)}
    {@const fileSaved = savedFiles.includes(attachment.id)}
    {@const veil = covered(attachment, kind)}
    <div class="attachment-row">
      {#if url !== null && veil !== "none"}
        <SensitiveTile
          width={size?.width}
          height={size?.height}
          waiting={veil === "wait"}
          onreveal={() => uncover(attachment)}
        />
      {:else if url !== null && veiled(attachment)}
        <button
          type="button"
          class="spoiler-file"
          class:image={kind === "image"}
          class:locked={spoilerMode === "never"}
          title={spoilerMode === "never"
            ? "Spoiler masqué par vos réglages (Paramètres → Chat)"
            : "Cliquer pour afficher le spoiler"}
          aria-label={spoilerMode === "never"
            ? "Spoiler : pièce jointe masquée par vos réglages"
            : "Spoiler : afficher la pièce jointe masquée"}
          data-testid="attachment-spoiler"
          onclick={() => reveal(attachment)}
        >
          {#if kind === "image"}
            <img
              src={absoluteUrl(attachment.thumb_url) ?? url}
              alt=""
              aria-hidden="true"
              width={size?.width}
              height={size?.height}
              loading="lazy"
              draggable="false"
              onerror={() => void mediaFailed(attachment)}
            />
          {:else}
            <span class="file-icon" aria-hidden="true"><Icon name="eye-off" size={22} /></span>
            <span class="file-text">
              <span class="hidden-name">Fichier masqué</span>
              <span class="file-meta">{formatBytes(attachment.size_bytes)}</span>
            </span>
          {/if}
          <span class="spoiler-pill">Spoiler</span>
        </button>
      {:else if url === null}
        <span class="file-card">
          <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
          <span class="file-text">
            <span class="file-name">{attachment.filename}</span>
            <span class="file-meta">Fichier indisponible</span>
          </span>
        </span>
      {:else if waiting(attachment, kind)}
        <button
          type="button"
          class="file-card saver-card"
          aria-label={`Charger ${attachment.filename} (${loadLabel(attachment.size_bytes)})`}
          data-testid="data-saver-card"
          onclick={() => (fetched = { ...fetched, [attachment.id]: true })}
        >
          <span class="file-icon" aria-hidden="true"><Icon name={kind === "video" ? "play" : "image"} size={22} /></span>
          <span class="file-text">
            <span class="file-name">{attachment.filename}</span>
            <span class="file-meta">{loadLabel(attachment.size_bytes)}</span>
          </span>
        </button>
      {:else if kind === "image"}
        <a
          class="image-attachment"
          href={url}
          target="_blank"
          rel="noopener noreferrer"
          title={attachmentAlt(attachment)}
          aria-label={`Agrandir l'image ${attachmentAlt(attachment)}`}
          data-testid="image-attachment"
          data-animated={attachment.animated === true ? "true" : undefined}
          onclick={(event) => void zoomAttachment(event, attachment)}
          onpointerenter={() => play(attachment, true)}
          onpointerleave={() => play(attachment, false)}
          onfocus={() => play(attachment, true)}
          onblur={() => play(attachment, false)}
        >
          <img
            src={picture(attachment, url)}
            alt={attachmentAlt(attachment)}
            width={size?.width}
            height={size?.height}
            loading="lazy"
            onerror={() => void mediaFailed(attachment)}
          />
          {#if stillOnly(attachment)}
            <span class="anim-badge" aria-hidden="true">{attachment.content_type === "image/webp" ? "WEBP" : "GIF"}</span>
          {/if}
        </a>
        {#if attachment.content_type === "image/gif"}
          <button
            type="button"
            class="icon-button gif-star"
            class:active={gifStarred(attachment)}
            title={gifStarred(attachment) ? "Retirer des GIF favoris" : "Ajouter aux GIF favoris"}
            aria-label={gifStarred(attachment) ? `Retirer ${attachment.filename} des GIF favoris` : `Ajouter ${attachment.filename} aux GIF favoris`}
            aria-pressed={gifStarred(attachment)}
            data-testid="gif-favorite"
            onclick={() => void starGif(attachment)}
          >
            <Icon name="star" size={14} filled={gifStarred(attachment)} />
          </button>
        {/if}
      {:else if kind === "audio"}
        {#await import("./VoiceNotePlayer.svelte") then player}
          {@const VoiceNotePlayer = player.default}
          <VoiceNotePlayer
            {url}
            durationMs={attachment.duration_ms ?? 0}
            waveform={attachment.waveform ?? null}
            name={attachment.duration_ms ? null : attachment.filename}
            sizeBytes={attachment.size_bytes}
            onerror={() => void mediaFailed(attachment)}
          />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Lecteur indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      {:else if kind === "video"}
        <figure class="media">
          <video
            controls
            preload="metadata"
            src={url}
            aria-label={`Lecture vidéo de ${attachment.filename}`}
            onerror={() => void mediaFailed(attachment)}
          >
            <track kind="captions" />
          </video>
          <figcaption>
            <span class="file-name">{attachment.filename}</span>
            <span class="file-meta">{formatBytes(attachment.size_bytes)}</span>
          </figcaption>
        </figure>
      {:else}
        <a
          class="file-card"
          href={url}
          target="_blank"
          rel="noopener noreferrer"
          download={attachment.filename}
          onclick={(event) => void openAttachment(event, attachment)}
        >
          <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
          <span class="file-text">
            <span class="file-name">{attachment.filename}</span>
            <span class="file-meta">
              {formatBytes(attachment.size_bytes)} · Télécharger
            </span>
          </span>
        </a>
        {#if textPreviewLanguage(attachment.filename, attachment.size_bytes) !== undefined}
          {#await import("./TextPreview.svelte") then preview}
            <preview.default
              {url}
              filename={attachment.filename}
              language={textPreviewLanguage(attachment.filename, attachment.size_bytes) ?? null}
              {onrefresh}
            />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Aperçu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}
      {/if}
      {#if onsave}
        <button
          type="button"
          class="icon-button save-file"
          class:active={fileSaved}
          title={fileSaved ? "Retirer des signets" : "Ajouter le fichier aux signets"}
          aria-label={fileSaved
            ? `Retirer ${veiled(attachment) ? "le fichier masqué" : attachment.filename} des signets`
            : `Ajouter le fichier ${veiled(attachment) ? "masqué" : attachment.filename} aux signets`}
          aria-pressed={fileSaved}
          data-testid="save-file"
          onclick={() => onsave?.(attachment.id)}
        >
          <Icon name="bookmark" size={14} filled={fileSaved} />
        </button>
      {/if}
    </div>
  {/each}
  {#if starNotice !== null}
    <p class="star-notice" role="alert">{starNotice}</p>
  {/if}
</div>

<style>
  .star-notice {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.75rem;
  }
  .attachments {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 6px;
  }
  .attachment-row {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: flex-start;
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
  }
  .attachment-row > :global(*) {
    min-width: 0;
  }
  .gif-star {
    flex: none;
    width: 28px;
    height: 28px;
    opacity: 0.7;
  }
  .gif-star.active {
    color: #f5b301;
    opacity: 1;
  }
  .save-file {
    flex: none;
    width: 28px;
    height: 28px;
    opacity: 0.55;
  }
  .attachment-row:hover .save-file,
  .save-file:focus-visible,
  .save-file.active {
    opacity: 1;
  }
  .save-file.active {
    color: var(--text-accent);
  }
  .image-attachment {
    position: relative;
    display: block;
    border-radius: var(--radius-lg);
    cursor: zoom-in;
  }
  .image-attachment img,
  .spoiler-file.image img {
    display: block;
    max-width: min(420px, 100%);
    max-height: 320px;
    height: auto;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    transition: box-shadow var(--transition);
  }
  .anim-badge {
    position: absolute;
    bottom: 8px;
    left: 8px;
    padding: 1px 6px;
    border-radius: var(--radius-sm, 4px);
    background-color: rgba(0, 0, 0, 0.72);
    color: #fff;
    font-size: 0.6875rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    pointer-events: none;
  }
  .image-attachment:hover img {
    box-shadow: var(--shadow-md);
  }
  .spoiler-file {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(440px, 100%);
    padding: 10px 14px 10px 10px;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-spoiler);
    color: var(--text-muted);
    text-align: left;
    cursor: pointer;
  }
  .spoiler-file.image {
    padding: 0;
    border: 0;
    background-color: var(--bg-spoiler);
  }
  .spoiler-file.image img {
    filter: blur(28px) saturate(0.7);
    transform: scale(1.08);
    transition: filter var(--transition);
  }
  .spoiler-file.locked {
    cursor: not-allowed;
  }
  .spoiler-file:hover:not(.locked) .spoiler-pill {
    background-color: var(--brand);
  }
  :global(:root[data-rcord-spoilers="hover"]) .spoiler-file.image:hover img {
    filter: none;
    transform: none;
  }
  .spoiler-pill {
    position: absolute;
    top: 50%;
    left: 50%;
    padding: 4px 12px;
    border-radius: 999px;
    background-color: rgba(0, 0, 0, 0.72);
    color: #fff;
    font-size: 0.75rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    transform: translate(-50%, -50%);
    pointer-events: none;
    transition: background-color var(--transition);
  }
  .spoiler-file:not(.image) .spoiler-pill {
    position: static;
    margin-left: auto;
    transform: none;
  }
  .hidden-name {
    color: var(--text-muted);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .media {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: min(440px, 100%);
    margin: 0;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
  }
  .media figcaption {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .media video {
    display: block;
    max-width: 100%;
    max-height: 320px;
    border-radius: var(--radius-md);
    background-color: var(--media-bg);
  }
  .file-card {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(440px, 100%);
    padding: 10px 14px 10px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    color: inherit;
    text-decoration: none;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  .saver-card {
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  a.file-card:hover,
  .saver-card:hover {
    border-color: var(--brand);
    background-color: var(--bg-hover);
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
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .file-name {
    overflow: hidden;
    color: var(--text-link);
    font-size: 0.875rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .file-meta {
    flex: none;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
</style>
