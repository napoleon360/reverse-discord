<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import type { Embed } from "../lib/api";
  import {
    PLAYER_ALLOW,
    PLAYER_REFERRER,
    PLAYER_SANDBOX,
    accentOf,
    imageBox,
    playerUrl,
  } from "../lib/embedView";
  import type { MediaVeil } from "../lib/mediaVeil";
  import Icon from "./Icon.svelte";
  import SensitiveTile from "./SensitiveTile.svelte";

  type Props = {
    url: string;
    host: string;
    path: string;
    embed: Embed | null;
    veil?: MediaVeil;
    onuncover?: () => void;
    onsuppress?: () => void;
    onzoom?: () => void;
  };

  let { url, host, path, embed, veil = "none", onuncover, onsuppress, onzoom }: Props = $props();

  let playing = $state(false);
  let failedThumb = $state<string | null>(null);

  const player = $derived(playerUrl(embed));
  const accent = $derived(accentOf(embed));
  const thumbUrl = $derived(absoluteUrl(embed?.thumbnail?.url));
  const thumb = $derived(thumbUrl !== null && thumbUrl !== failedThumb ? thumbUrl : null);
  const box = $derived(
    embed?.thumbnail == null ? null : imageBox(embed.thumbnail.width, embed.thumbnail.height),
  );
  const heading = $derived(embed?.title ?? (embed?.kind === "image" ? null : host));

  $effect(() => {
    if (player === null) {
      playing = false;
    }
  });
</script>

<article
  class="embed"
  class:plain={embed === null}
  style:border-left-color={accent}
  data-testid="embed-card"
  data-provider={embed?.provider ?? "none"}
  data-kind={embed?.kind ?? "link"}
  data-url={url}
>
  {#if onsuppress}
    <button
      type="button"
      class="hide"
      title="Masquer les aperçus de ce message"
      aria-label="Masquer les aperçus de ce message"
      data-testid="embed-hide"
      onclick={onsuppress}
    >
      <Icon name="close" size={14} />
    </button>
  {/if}
  {#if embed === null}
    <a class="fallback" href={url} target="_blank" rel="noopener noreferrer nofollow">
      <span class="host">{host}</span>
      <span class="path">{path === "" ? url : path}</span>
    </a>
  {:else}
    <div class="text">
      {#if embed.site_name}
        <span class="site" data-testid="embed-site">{embed.site_name}</span>
      {/if}
      {#if embed.author_name}
        <strong class="author" data-testid="embed-author">{embed.author_name}</strong>
      {/if}
      {#if heading}
        <a
          class="title"
          href={url}
          target="_blank"
          rel="noopener noreferrer nofollow"
          data-testid="embed-title"
        >
          {heading}
        </a>
      {/if}
      {#if embed.description}
        <p class="description" data-testid="embed-description">{embed.description}</p>
      {/if}
    </div>
    {#if veil !== "none" && (player !== null || thumb !== null)}
      <SensitiveTile width={box?.width} height={box?.height} waiting={veil === "wait"} onreveal={() => onuncover?.()} />
    {:else if player !== null}
      <div class="video" data-testid="embed-video" data-playing={playing}>
        {#if playing}
          <iframe
            src={player}
            title={embed.title ?? "Lecteur vidéo"}
            allow={PLAYER_ALLOW}
            sandbox={PLAYER_SANDBOX}
            referrerpolicy={PLAYER_REFERRER}
            allowfullscreen
            data-testid="embed-player"
          ></iframe>
        {:else}
          {#if thumb !== null}
            <button
              type="button"
              class="poster"
              aria-label="Agrandir la miniature"
              data-testid="embed-thumb"
              onclick={onzoom}
            >
              <img
                src={thumb}
                alt=""
                loading="lazy"
                onerror={() => (failedThumb = thumbUrl)}
              />
            </button>
          {/if}
          <div class="controls">
            <button
              type="button"
              class="control"
              title="Lecture"
              aria-label="Lire la vidéo ici"
              data-testid="embed-play"
              onclick={() => (playing = true)}
            >
              <Icon name="play" size={22} filled />
            </button>
            <a
              class="control"
              href={url}
              target="_blank"
              rel="noopener noreferrer nofollow"
              title="Ouvrir dans un nouvel onglet"
              aria-label="Ouvrir la vidéo dans un nouvel onglet"
              data-testid="embed-open"
            >
              <Icon name="external" size={20} />
            </a>
          </div>
        {/if}
      </div>
    {:else if thumb !== null}
      <button
        type="button"
        class="picture"
        aria-label="Agrandir l'image de l'aperçu"
        data-testid="embed-thumb"
        onclick={onzoom}
      >
        <img
          src={thumb}
          alt=""
          width={box?.width}
          height={box?.height}
          loading="lazy"
          onerror={() => (failedThumb = thumbUrl)}
        />
      </button>
    {/if}
  {/if}
</article>

<style>
  .embed {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    box-sizing: border-box;
    max-width: min(432px, 100%);
    padding: 10px 14px 12px 12px;
    border: 1px solid var(--border-subtle);
    border-left: 4px solid var(--brand);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
  }
  .embed.plain {
    padding: 0;
  }
  .hide {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 1px solid var(--border-muted);
    border-radius: 50%;
    background-color: var(--bg-tertiary);
    color: var(--text-muted);
    cursor: pointer;
    opacity: 0;
    transition:
      opacity var(--transition),
      color var(--transition);
  }
  .embed:hover .hide,
  .hide:focus-visible {
    opacity: 1;
  }
  .hide:hover {
    color: var(--text-danger);
  }
  .fallback {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 9px 34px 9px 14px;
    border-radius: var(--radius-md);
    color: inherit;
    text-decoration: none;
    transition: background-color var(--transition);
  }
  .fallback:hover {
    background-color: var(--bg-hover);
  }
  .host {
    color: var(--text-link);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .path {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    padding-right: 20px;
  }
  .site {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .author {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    display: -webkit-box;
    overflow: hidden;
    color: var(--text-link);
    font-size: 1rem;
    font-weight: 600;
    line-height: 1.3;
    text-decoration: none;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .title:hover {
    text-decoration: underline;
  }
  .description {
    display: -webkit-box;
    overflow: hidden;
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.4;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
  }
  .video {
    position: relative;
    overflow: hidden;
    width: 100%;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    aspect-ratio: 16 / 9;
  }
  .video iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
  }
  .poster,
  .picture {
    display: block;
    padding: 0;
    border: 0;
    background: none;
    cursor: zoom-in;
  }
  .poster {
    width: 100%;
    height: 100%;
  }
  .poster img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .picture {
    align-self: flex-start;
    max-width: 100%;
    border-radius: var(--radius-md);
  }
  .picture img {
    display: block;
    max-width: 100%;
    height: auto;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .controls {
    position: absolute;
    top: 50%;
    left: 50%;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px 10px;
    border-radius: 999px;
    background-color: rgba(8, 10, 14, 0.72);
    transform: translate(-50%, -50%);
  }
  .control {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: #ffffff;
    cursor: pointer;
    opacity: 0.85;
    transition:
      opacity var(--transition),
      background-color var(--transition);
  }
  .control:hover,
  .control:focus-visible {
    background-color: rgba(255, 255, 255, 0.16);
    opacity: 1;
  }
  @media (hover: none) {
    .hide {
      opacity: 1;
    }
  }
  @media (max-width: 767px) {
    .text {
      padding-right: 44px;
    }
    .fallback {
      padding-right: 58px;
    }
  }
</style>
