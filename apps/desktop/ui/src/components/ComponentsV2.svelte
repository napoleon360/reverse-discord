<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import type { Attachment, Id, Message } from "../lib/api";
  import type { LayoutBlock, LayoutComponent, MediaItem } from "../lib/appTypes";
  import { motion } from "../lib/avatarMotion";
  import { embedColor } from "../lib/botKit";
  import { heldBack, loadLabel } from "../lib/dataSaver";
  import { display, spoilerHidden } from "../lib/displayPrefs";
  import { citedFile } from "../lib/embeddedFiles";
  import { galleryShape, layoutTexts, mediaBox } from "../lib/layout";
  import { openLightbox } from "../lib/lightbox";
  import type { LightboxItem } from "../lib/lightbox";
  import { linkClosed } from "../lib/linkAge";
  import { mediaVeil, stranger } from "../lib/mediaVeil";
  import type { MediaVeil } from "../lib/mediaVeil";
  import { textContext } from "../lib/robotText";
  import { app } from "../lib/store";
  import AppRow from "./AppRow.svelte";
  import EmbedMarkdown from "./EmbedMarkdown.svelte";
  import Icon from "./Icon.svelte";
  import MessageAttachments from "./MessageAttachments.svelte";
  import SensitiveTile from "./SensitiveTile.svelte";

  type Props = {
    message: Pick<Message, "id" | "channel_id" | "author_id" | "app" | "attachments" | "content">;
    layout: readonly LayoutComponent[];
    adult: boolean;
    label: string;
    savedFiles: readonly Id[];
    onsave?: (attachmentId: Id | null) => void;
    onrefresh?: () => Promise<boolean>;
    onnotice: (notice: string | null) => void;
  };

  type Media = {
    key: string;
    file: Attachment | undefined;
    url: string | null;
    thumb: string | null;
    name: string;
    video: boolean;
    spoiler: boolean;
  };

  let { message, layout, adult, label, savedFiles, onsave, onrefresh, onnotice }: Props = $props();

  const REFRESH_GAP_MS = 30_000;

  let opened = $state<Record<string, boolean>>({});
  let uncovered = $state<Record<string, boolean>>({});
  let fetched = $state<Record<string, boolean>>({});
  let failed = $state<Record<string, string>>({});
  let lastRefresh = 0;

  const files = $derived(message.attachments ?? []);
  const context = $derived(textContext($app, layoutTexts(layout)));
  const spoilerMode = $derived($display.chat.spoilers);
  const locked = $derived(spoilerMode === "never");
  const saver = $derived($app.settings.ui.data_saver_mode === true);
  const circle = $derived({
    own: message.author_id === $app.user?.id,
    stranger: stranger($app, message.author_id),
  });

  function mediaOf(item: MediaItem): Media {
    const file = citedFile(files, item.media.url);
    const described = (item.description ?? file?.description ?? "").trim();
    return {
      key: file?.id ?? item.media.url,
      file,
      url: absoluteUrl(file === undefined ? item.media.url : file.url),
      thumb: absoluteUrl(file?.thumb_url),
      name: described === "" ? (file?.filename ?? "") : described,
      video: file?.content_type?.startsWith("video/") === true,
      spoiler: item.spoiler === true || file?.spoiler === true,
    };
  }

  function veilOf(media: Media): MediaVeil {
    return uncovered[media.key] === true
      ? "none"
      : mediaVeil($app.safety, { flagged: adult || media.file?.sensitive === true, ...circle });
  }

  function hidden(media: Media): boolean {
    return spoilerHidden(media.spoiler, opened[media.key] === true, spoilerMode);
  }

  function waiting(media: Media): boolean {
    const type = media.file?.animated === true ? "image/gif" : (media.file?.content_type ?? null);
    return (
      fetched[media.key] !== true &&
      heldBack(saver, media.video ? "video" : "image", type, media.file?.size_bytes ?? Number.POSITIVE_INFINITY)
    );
  }

  function picture(media: Media): string | null {
    return media.file?.animated === true && !$motion.reduced ? media.url : (media.thumb ?? media.url);
  }

  function reveal(key: string): void {
    if (!locked) {
      opened = { ...opened, [key]: true };
    }
  }

  async function renewed(): Promise<boolean> {
    const now = Date.now();
    if (onrefresh === undefined || now - lastRefresh <= REFRESH_GAP_MS) {
      return false;
    }
    lastRefresh = now;
    return onrefresh();
  }

  async function broken(media: Media): Promise<void> {
    const before = media.url ?? "";
    const again = media.file !== undefined && (await renewed());
    const current = files.find((file) => file.id === media.file?.id);
    if (!again || current === undefined || absoluteUrl(current.url) === before) {
      failed = { ...failed, [media.key]: before };
    }
  }

  function viewable(items: readonly MediaItem[]): LightboxItem[] {
    return items.flatMap((item): LightboxItem[] => {
      const media = mediaOf(item);
      return media.url === null || media.video || failed[media.key] === media.url || hidden(media) || veilOf(media) !== "none"
        ? []
        : [
            {
              key: media.key,
              src: media.url,
              fallback: media.thumb,
              original: media.url,
              name: media.name,
              download: media.file !== undefined,
            },
          ];
    });
  }

  async function zoom(event: MouseEvent, media: Media, items: readonly MediaItem[]): Promise<void> {
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    event.preventDefault();
    if (media.file !== undefined && media.url !== null && linkClosed(media.file, media.url)) {
      await renewed();
    }
    openLightbox(viewable(items), media.key);
  }

  function fileOf(url: string, spoiler: boolean): Attachment[] {
    const file = citedFile(files, url);
    return file === undefined ? [] : [{ ...file, spoiler: spoiler || file.spoiler === true }];
  }
</script>

{#snippet frame(item: MediaItem, items: readonly MediaItem[], alone: boolean)}
  {@const media = mediaOf(item)}
  {@const veil = veilOf(media)}
  {@const box = alone ? mediaBox(media.file?.width, media.file?.height) : null}
  {@const source = picture(media)}
  <div
    class="frame"
    data-testid="layout-media"
    style:width={box === null ? undefined : `${box.width}px`}
    style:aspect-ratio={box?.ratio}
  >
    {#if source === null || media.url === null || failed[media.key] === media.url}
      <span class="cover lost" data-testid="layout-media-lost"><Icon name="image" size={20} /><span>Média indisponible</span></span>
    {:else if veil !== "none"}
      <SensitiveTile waiting={veil === "wait"} onreveal={() => (uncovered = { ...uncovered, [media.key]: true })} />
    {:else if hidden(media)}
      <button
        type="button"
        class="cover"
        class:locked
        aria-label={locked ? "Spoiler : média masqué par vos réglages" : "Spoiler : afficher le média masqué"}
        data-testid="layout-media-spoiler"
        onclick={() => reveal(media.key)}
      >
        <Icon name="eye-off" size={20} /><span>Spoiler</span>
      </button>
    {:else if waiting(media)}
      <button
        type="button"
        class="cover"
        data-testid="layout-media-saver"
        onclick={() => (fetched = { ...fetched, [media.key]: true })}
      >
        <Icon name={media.video ? "play" : "image"} size={20} />
        <span>{media.file === undefined ? "Cliquer pour charger" : loadLabel(media.file.size_bytes)}</span>
      </button>
    {:else if media.video}
      <video
        controls
        preload="metadata"
        src={media.url}
        aria-label={`Lecture vidéo de ${media.name}`}
        onerror={() => void broken(media)}
      >
        <track kind="captions" />
      </video>
    {:else}
      <a
        class="zoom"
        href={media.url}
        target="_blank"
        rel="noopener noreferrer"
        title={media.name === "" ? undefined : media.name}
        aria-label={media.name === "" ? "Agrandir l'image" : `Agrandir l'image ${media.name}`}
        data-testid="layout-image"
        onclick={(event) => void zoom(event, media, items)}
      >
        <img src={source} alt={media.name} loading="lazy" referrerpolicy="no-referrer" onerror={() => void broken(media)} />
      </a>
    {/if}
  </div>
{/snippet}

{#snippet block(node: LayoutBlock)}
  {#if node.type === "text_display"}
    <div class="text" data-testid="layout-text"><EmbedMarkdown text={node.content} {context} /></div>
  {:else if node.type === "section"}
    <div class="section" data-testid="layout-section">
      <div class="section-texts">
        {#each node.components as entry, index (index)}
          <div class="text" data-testid="layout-text"><EmbedMarkdown text={entry.content} {context} /></div>
        {/each}
      </div>
      {#if node.accessory.type === "thumbnail"}
        <div class="thumbnail">{@render frame(node.accessory, [node.accessory], false)}</div>
      {:else}
        <div class="accessory"><AppRow {message} components={[node.accessory]} {label} {onnotice} /></div>
      {/if}
    </div>
  {:else if node.type === "media_gallery"}
    <div
      class={`gallery ${galleryShape(node.items.length)}`}
      data-rest={node.items.length % 3}
      role="group"
      aria-label={node.items.length === 1 ? "Média" : `Galerie de ${node.items.length} médias`}
      data-testid="layout-gallery"
    >
      {#each node.items as item, index (index)}
        {@render frame(item, node.items, node.items.length === 1)}
      {/each}
    </div>
  {:else if node.type === "file"}
    {@const shown = fileOf(node.file.url, node.spoiler === true)}
    <div data-testid="layout-file">
      {#if shown.length === 0}
        <p class="missing">Fichier indisponible</p>
      {:else}
        <MessageAttachments attachments={shown} {savedFiles} authorId={message.author_id} {adult} {onsave} {onrefresh} />
      {/if}
    </div>
  {:else if node.type === "separator"}
    {#if node.divider}
      <hr class={node.spacing} data-testid="layout-separator" />
    {:else}
      <div class={`gap ${node.spacing}`} aria-hidden="true" data-testid="layout-separator"></div>
    {/if}
  {:else if node.type === "action_row"}
    <AppRow {message} components={node.components} {label} {onnotice} />
  {:else}
    <p class="missing">Cet élément demande une version plus récente de rcord.</p>
  {/if}
{/snippet}

<div class="layout" data-testid="components-v2">
  {#each layout as node, index (index)}
    {#if node.type === "container"}
      {@const key = `container-${index}-${message.content}`}
      <div
        class="container"
        style:border-left-color={embedColor({ color: node.accent_color }) ?? undefined}
        data-testid="layout-container"
      >
        {#if spoilerHidden(node.spoiler === true, opened[key] === true, spoilerMode)}
          <button
            type="button"
            class="cover"
            class:locked
            aria-label={locked ? "Spoiler : contenu masqué par vos réglages" : "Spoiler : afficher le contenu masqué"}
            data-testid="layout-spoiler"
            onclick={() => reveal(key)}
          >
            <Icon name="eye-off" size={20} /><span>Spoiler</span>
          </button>
        {:else}
          {#each node.components as child, childIndex (childIndex)}
            {@render block(child)}
          {/each}
        {/if}
      </div>
    {:else}
      {@render block(node)}
    {/if}
  {/each}
</div>

<style>
  .layout {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 520px;
    margin: 4px 0;
  }
  .container {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--border-muted);
    border-left: 4px solid var(--border-strong, var(--border-muted));
    border-radius: 8px;
    background-color: var(--surface-raised);
  }
  .text {
    min-width: 0;
    color: var(--text-normal);
    font-size: 0.9375rem;
    line-height: 1.375;
    overflow-wrap: anywhere;
  }
  .section {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }
  .section-texts {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .accessory {
    flex: none;
    max-width: 50%;
  }
  .accessory > :global(.row) {
    margin: 0;
  }
  .thumbnail {
    flex: none;
    width: 85px;
  }
  .gallery {
    display: grid;
    gap: 4px;
    overflow: hidden;
    border-radius: 8px;
  }
  .gallery.two,
  .gallery.four {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .gallery.three {
    grid-template-rows: repeat(2, minmax(0, 1fr));
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    aspect-ratio: 3 / 2;
  }
  .gallery.three .frame {
    aspect-ratio: auto;
  }
  .gallery.three .frame:first-child {
    grid-row: span 2;
  }
  .gallery.four .frame {
    aspect-ratio: 3 / 2;
  }
  .gallery.many {
    grid-template-columns: repeat(6, minmax(0, 1fr));
  }
  .gallery.many .frame {
    grid-column: span 2;
  }
  .gallery.many[data-rest="1"] .frame:first-child {
    grid-column: span 6;
    aspect-ratio: 2;
  }
  .gallery.many[data-rest="2"] .frame:nth-child(-n + 2) {
    grid-column: span 3;
    aspect-ratio: 3 / 2;
  }
  .frame {
    display: grid;
    aspect-ratio: 1;
    min-width: 0;
    max-width: 100%;
    min-height: 0;
    overflow: hidden;
    border-radius: 4px;
    background-color: var(--surface-inset);
  }
  .gallery.one .frame {
    min-width: min(180px, 100%);
    max-height: 350px;
    aspect-ratio: 16 / 9;
  }
  .frame > :global(.sensitive) {
    width: 100%;
    height: 100%;
    min-height: 0;
    padding: 4px;
    overflow: hidden;
  }
  .thumbnail .frame {
    border-radius: 6px;
  }
  .thumbnail .frame > :global(.sensitive) {
    font-size: 0.625rem;
  }
  .zoom {
    display: block;
    min-width: 0;
    min-height: 0;
    cursor: zoom-in;
  }
  .zoom:focus-visible {
    outline: 2px solid var(--focus-ring, var(--rcord-accent));
    outline-offset: -2px;
  }
  .frame img,
  .frame video {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: cover;
  }
  .gallery.one .frame img,
  .frame video {
    object-fit: contain;
  }
  .cover {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    min-height: 0;
    padding: 6px;
    border: 0;
    border-radius: 4px;
    background-color: var(--bg-tertiary);
    color: var(--text-normal);
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: center;
    cursor: pointer;
  }
  .container > .cover {
    min-height: 96px;
  }
  button.cover:hover:not(.locked) {
    background-color: var(--bg-hover);
  }
  .cover.lost {
    color: var(--text-muted);
    cursor: default;
  }
  .cover.locked {
    cursor: not-allowed;
  }
  hr {
    width: 100%;
    margin: 4px 0;
    border: 0;
    border-top: 1px solid var(--border-muted);
  }
  hr.large {
    margin: 12px 0;
  }
  .gap.small {
    height: 4px;
  }
  .gap.large {
    height: 20px;
  }
  .missing {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
</style>
