<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import {
    ZOOM_MAX,
    ZOOM_MIN,
    ZOOM_STEP,
    clampZoom,
    closeLightbox,
    lightbox,
    showLightboxItem,
  } from "../lib/lightbox";
  import { galleryPosition, wheelZoom } from "../lib/chatV2";
  import Icon from "./Icon.svelte";

  type Drag = { pointer: number; x: number; y: number; left: number; top: number };

  const DRAG_THRESHOLD = 4;

  let zoom = $state(ZOOM_MIN);
  let left = $state(0);
  let top = $state(0);
  let failed = $state<Record<string, boolean>>({});
  let closeButton = $state<HTMLButtonElement | undefined>(undefined);
  let drag: Drag | null = null;
  let copyMenu = $state<{ x: number; y: number } | null>(null);
  let copyNotice = $state<string | null>(null);
  let dragged = false;
  let shownKey = "";

  const view = $derived($lightbox);
  const item = $derived(view === null ? null : (view.items[view.index] ?? null));
  const many = $derived(view !== null && view.items.length > 1);
  const source = $derived(
    item === null ? null : failed[item.key] && item.fallback !== null ? item.fallback : item.src,
  );
  const percent = $derived(`${Math.round(zoom * 100)} %`);

  function reset(): void {
    zoom = ZOOM_MIN;
    left = 0;
    top = 0;
  }

  function setZoom(next: number): void {
    zoom = clampZoom(next);
    if (zoom === ZOOM_MIN) {
      left = 0;
      top = 0;
    }
  }

  $effect(() => {
    const key = item?.key ?? "";
    if (key !== shownKey) {
      shownKey = key;
      reset();
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (view === null) {
      return;
    }
    if (event.key === "Escape" && copyMenu !== null) {
      event.stopPropagation();
      event.preventDefault();
      copyMenu = null;
    } else if (event.key === "Escape") {
      event.stopPropagation();
      event.preventDefault();
      closeLightbox();
    } else if (event.key === "ArrowLeft" && many) {
      event.preventDefault();
      showLightboxItem(-1);
    } else if (event.key === "ArrowRight" && many) {
      event.preventDefault();
      showLightboxItem(1);
    } else if (event.key === "+" || event.key === "=") {
      event.preventDefault();
      setZoom(zoom + ZOOM_STEP);
    } else if (event.key === "-") {
      event.preventDefault();
      setZoom(zoom - ZOOM_STEP);
    } else if (event.key === "0") {
      event.preventDefault();
      reset();
    }
  }

  function onWheel(event: WheelEvent): void {
    setZoom(wheelZoom(zoom, event.deltaY, ZOOM_MIN, ZOOM_MAX));
  }

  function showAt(index: number): void {
    lightbox.update((current) => (current === null ? null : { ...current, index }));
  }

  function openCopyMenu(event: MouseEvent): void {
    event.preventDefault();
    copyMenu = { x: event.clientX, y: event.clientY };
  }

  async function asPng(blob: Blob): Promise<Blob> {
    if (blob.type === "image/png") {
      return blob;
    }
    const bitmap = await createImageBitmap(blob);
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
    bitmap.close();
    return new Promise((resolve, reject) =>
      canvas.toBlob((png) => (png === null ? reject(new Error("png")) : resolve(png)), "image/png"),
    );
  }

  async function copyImage(): Promise<void> {
    copyMenu = null;
    if (source === null) {
      return;
    }
    try {
      const response = await fetch(source, { credentials: "omit" });
      const png = await asPng(await response.blob());
      await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
      copyNotice = "Image copiée dans le presse-papiers";
    } catch {
      copyNotice = "Ce navigateur refuse la copie d'images";
    }
    setTimeout(() => (copyNotice = null), 2500);
  }

  function onPointerDown(event: PointerEvent): void {
    if (event.button !== 0) {
      return;
    }
    dragged = false;
    drag = { pointer: event.pointerId, x: event.clientX, y: event.clientY, left, top };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent): void {
    if (drag === null || drag.pointer !== event.pointerId) {
      return;
    }
    const [dx, dy] = [event.clientX - drag.x, event.clientY - drag.y];
    if (Math.abs(dx) + Math.abs(dy) > DRAG_THRESHOLD) {
      dragged = true;
    }
    if (dragged && zoom > ZOOM_MIN) {
      left = drag.left + dx;
      top = drag.top + dy;
    }
  }

  function onPointerUp(event: PointerEvent): void {
    if (drag !== null && drag.pointer === event.pointerId) {
      drag = null;
    }
  }

  function toggleZoom(): void {
    if (dragged) {
      dragged = false;
      return;
    }
    setZoom(zoom > ZOOM_MIN ? ZOOM_MIN : ZOOM_MIN + 1);
  }

  function markFailed(key: string): void {
    if (!failed[key]) {
      failed = { ...failed, [key]: true };
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if view !== null && item !== null && source !== null}
  <div class="ui-overlay lightbox" data-testid="lightbox">
    <button
      type="button"
      class="shade"
      tabindex="-1"
      aria-label="Fermer l'image"
      data-testid="lightbox-shade"
      onclick={closeLightbox}
    ></button>
    <div
      class="stage"
      role="dialog"
      aria-modal="true"
      aria-label={`Image ${item.name}`}
      use:focusTrap={{ initial: () => closeButton ?? null }}
    >
      <header class="bar">
        <span class="name" data-testid="lightbox-name">{item.name}</span>
        {#if many}
          <span class="count" data-testid="lightbox-count">{galleryPosition(view.index, view.items.length)}</span>
        {/if}
        <span class="tools">
          <button
            type="button"
            class="tool"
            title="Zoom arrière"
            aria-label="Zoom arrière"
            data-testid="lightbox-zoom-out"
            disabled={zoom <= ZOOM_MIN}
            onclick={() => setZoom(zoom - ZOOM_STEP)}
          >
            <Icon name="search" size={16} /><span aria-hidden="true">−</span>
          </button>
          <button
            type="button"
            class="tool level"
            title="Taille d'origine de l'affichage"
            aria-label={`Zoom ${percent}, réinitialiser`}
            data-testid="lightbox-zoom-level"
            onclick={reset}
          >
            {percent}
          </button>
          <button
            type="button"
            class="tool"
            title="Zoom avant"
            aria-label="Zoom avant"
            data-testid="lightbox-zoom-in"
            disabled={zoom >= ZOOM_MAX}
            onclick={() => setZoom(zoom + ZOOM_STEP)}
          >
            <Icon name="search" size={16} /><span aria-hidden="true">+</span>
          </button>
          <button type="button" class="tool" title="Copier l'image" data-testid="lightbox-copy" onclick={() => void copyImage()}>
            <Icon name="copy" size={16} /><span>Copier</span>
          </button>
          <a
            class="tool"
            href={item.original}
            target="_blank"
            rel="noopener noreferrer"
            title="Ouvrir l'original"
            data-testid="lightbox-original"
          >
            <Icon name="external" size={16} /><span>Ouvrir l'original</span>
          </a>
          {#if item.download}
            <a
              class="tool"
              href={item.original}
              download={item.name}
              rel="noopener noreferrer"
              title="Télécharger"
              data-testid="lightbox-download"
            >
              <Icon name="download" size={16} /><span>Télécharger</span>
            </a>
          {/if}
          <button
            type="button"
            class="tool"
            title="Fermer (Échap)"
            aria-label="Fermer l'image"
            data-testid="lightbox-close"
            bind:this={closeButton}
            onclick={closeLightbox}
          >
            <Icon name="close" size={18} />
          </button>
        </span>
      </header>
      <div class="canvas">
        <button
          type="button"
          class="zoomer"
          class:zoomed={zoom > ZOOM_MIN}
          aria-label={zoom > ZOOM_MIN ? "Revenir à la taille ajustée" : "Agrandir l'image"}
          data-testid="lightbox-zoom-toggle"
          onwheel={onWheel}
          onpointerdown={onPointerDown}
          onpointermove={onPointerMove}
          onpointerup={onPointerUp}
          onpointercancel={() => (drag = null)}
          oncontextmenu={openCopyMenu}
          onclick={toggleZoom}
        >
          {#key item.key}
            <img
              src={source}
              alt={item.name}
              draggable="false"
              data-testid="lightbox-image"
              data-zoom={zoom}
              style:transform={`translate(${left}px, ${top}px) scale(${zoom})`}
              onerror={() => markFailed(item.key)}
            />
          {/key}
        </button>
      </div>
      {#if many}
        <button
          type="button"
          class="nav previous"
          title="Image précédente (flèche gauche)"
          aria-label="Image précédente"
          data-testid="lightbox-previous"
          onclick={() => showLightboxItem(-1)}
        >
          <Icon name="chevron-left" size={26} />
        </button>
        <button
          type="button"
          class="nav next"
          title="Image suivante (flèche droite)"
          aria-label="Image suivante"
          data-testid="lightbox-next"
          onclick={() => showLightboxItem(1)}
        >
          <Icon name="chevron-right" size={26} />
        </button>
        <div class="strip" role="group" aria-label="Images du message">
          {#each view.items as entry, index (entry.key)}
            <button
              type="button"
              class="thumb"
              class:current={index === view.index}
              aria-label={`Image ${index + 1} : ${entry.name}`}
              aria-current={index === view.index}
              data-testid="lightbox-thumb"
              onclick={() => showAt(index)}
            >
              <img src={entry.fallback ?? entry.src} alt="" draggable="false" loading="lazy" />
            </button>
          {/each}
        </div>
      {/if}
      {#if copyMenu !== null}
        <div class="copy-menu" role="menu" style:left={`${copyMenu.x}px`} style:top={`${copyMenu.y}px`}>
          <button type="button" role="menuitem" data-testid="lightbox-copy-menu" onclick={() => void copyImage()}>
            <Icon name="copy" size={14} />Copier l'image
          </button>
        </div>
      {/if}
      {#if copyNotice !== null}
        <p class="copy-notice" role="status" data-testid="lightbox-copy-notice">{copyNotice}</p>
      {/if}
    </div>
  </div>
{/if}

<style>
  .lightbox {
    z-index: calc(var(--z-modal) + 30);
    padding: 0;
  }
  .shade {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background-color: rgba(4, 6, 10, 0.9);
    cursor: zoom-out;
  }
  .stage {
    position: relative;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .bar {
    position: relative;
    z-index: 2;
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 10px 14px;
    color: #f3f4f6;
    pointer-events: auto;
  }
  .name {
    overflow: hidden;
    min-width: 0;
    max-width: 40ch;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: #c7cbd4;
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding: 0 10px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: var(--radius-md);
    background-color: rgba(20, 23, 30, 0.82);
    color: #f3f4f6;
    font-size: 0.8125rem;
    font-weight: 600;
    text-decoration: none;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .tool:hover:not(:disabled),
  .tool:focus-visible {
    background-color: rgba(60, 66, 80, 0.9);
  }
  .tool:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .level {
    min-width: 4.5em;
    justify-content: center;
    font-variant-numeric: tabular-nums;
  }
  .canvas {
    display: grid;
    flex: 1;
    place-items: center;
    overflow: hidden;
    min-height: 0;
    padding: 8px 64px 24px;
    pointer-events: none;
  }
  .zoomer {
    display: block;
    padding: 0;
    border: 0;
    background: none;
    cursor: zoom-in;
    pointer-events: auto;
    touch-action: none;
  }
  .zoomer.zoomed {
    cursor: grab;
  }
  .zoomer img {
    display: block;
    max-width: calc(100vw - 144px);
    max-height: calc(100vh - 110px);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-lg);
    transition: transform 120ms ease-out;
    user-select: none;
  }
  .nav {
    position: absolute;
    top: 50%;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 50%;
    background-color: rgba(20, 23, 30, 0.82);
    color: #f3f4f6;
    cursor: pointer;
    pointer-events: auto;
    transform: translateY(-50%);
    transition: background-color var(--transition);
  }
  .nav:hover,
  .nav:focus-visible {
    background-color: rgba(60, 66, 80, 0.9);
  }
  .previous {
    left: 12px;
  }
  .next {
    right: 12px;
  }
  .strip {
    position: absolute;
    bottom: 10px;
    left: 50%;
    display: flex;
    gap: 6px;
    max-width: calc(100vw - 32px);
    padding: 4px;
    overflow-x: auto;
    border-radius: var(--radius-md);
    background-color: rgba(20, 23, 30, 0.72);
    transform: translateX(-50%);
    pointer-events: auto;
  }
  .thumb {
    flex: none;
    width: 52px;
    height: 52px;
    padding: 0;
    overflow: hidden;
    border: 2px solid transparent;
    border-radius: 6px;
    background: none;
    opacity: 0.65;
    cursor: pointer;
  }
  .thumb.current {
    border-color: var(--brand);
    opacity: 1;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .copy-menu {
    position: fixed;
    z-index: 3;
    padding: 4px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
    pointer-events: auto;
  }
  .copy-menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--text-normal);
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .copy-menu button:hover {
    background-color: var(--bg-selected);
  }
  .copy-notice {
    position: absolute;
    top: 64px;
    left: 50%;
    margin: 0;
    padding: 6px 12px;
    border-radius: var(--radius-pill);
    background-color: rgba(20, 23, 30, 0.9);
    color: #f3f4f6;
    font-size: 0.8125rem;
    transform: translateX(-50%);
  }
  @media (max-width: 767px) {
    .canvas {
      padding: 8px 8px 72px;
    }
    .zoomer img {
      max-width: calc(100vw - 16px);
      max-height: calc(100vh - 190px);
    }
    .nav {
      top: auto;
      bottom: 16px;
      transform: none;
    }
    .tool span:not([aria-hidden]) {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .zoomer img {
      transition: none;
    }
  }
</style>
