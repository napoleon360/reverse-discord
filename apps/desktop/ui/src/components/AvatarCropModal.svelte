<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { decorationUrl } from "../lib/cosmeticIds";
  import {
    OUTPUT,
    PAN_STEP,
    ZOOM_MAX,
    ZOOM_MIN,
    ZOOM_STEP,
    animationKind,
    clampView,
    cropFields,
    cropRect,
    displayScale,
    drawPlan,
    frameFor,
    initialView,
    panBy,
    rotateView,
    zoomBy,
  } from "../lib/crop";
  import type { AnimationKind, CropResult, CropTarget, CropView, Size } from "../lib/crop";
  import Icon from "./Icon.svelte";

  type Props = {
    file: File;
    target: CropTarget;
    decoration?: string | null;
    onconfirm: (result: CropResult) => void;
    oncancel: () => void;
  };

  let { file, target, decoration = null, onconfirm, oncancel }: Props = $props();

  const uid = $props.id();
  const original = untrack(() => file);
  const source = URL.createObjectURL(original);
  let image = $state<HTMLImageElement | undefined>(undefined);
  let frameNode = $state<HTMLButtonElement | undefined>(undefined);
  let natural = $state<Size | null>(null);
  let kind = $state<AnimationKind>(null);
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let view = $state<CropView>(initialView());
  let viewportWidth = $state(window.innerWidth);
  let showDecoration = $state(true);
  const pointers = new Map<number, { x: number; y: number }>();
  let pinch: { distance: number; zoom: number } | null = null;

  const frame = $derived(frameFor(target, Math.min(target === "avatar" ? 280 : 440, viewportWidth - 72)));
  const scale = $derived(natural === null ? 1 : displayScale(view, natural, frame));
  const decorationSource = $derived(
    target === "avatar" && decoration !== null && showDecoration ? decorationUrl(decoration, true) : null,
  );
  const title = $derived(target === "avatar" ? "Recadrer votre avatar" : "Recadrer votre bannière");
  const output = $derived(OUTPUT[target]);
  const ready = $derived(natural !== null && failure === null);

  void original
    .slice(0, 32)
    .arrayBuffer()
    .then((buffer) => {
      kind = animationKind(new Uint8Array(buffer));
    })
    .catch(() => {
      failure = "Cette image ne peut pas être lue : choisissez un PNG, un JPEG, un GIF ou un WebP.";
    });

  onDestroy(() => URL.revokeObjectURL(source));

  function loaded(): void {
    if (image === undefined || image.naturalWidth === 0 || image.naturalHeight === 0) {
      failure = "Cette image ne peut pas être lue : choisissez un PNG, un JPEG, un GIF ou un WebP.";
      return;
    }
    natural = { width: image.naturalWidth, height: image.naturalHeight };
    view = clampView(initialView(), natural, frame);
  }

  function broken(): void {
    failure = "Cette image ne peut pas être lue : choisissez un PNG, un JPEG, un GIF ou un WebP.";
  }

  function update(next: (current: CropView, size: Size) => CropView): void {
    if (natural !== null) {
      view = next(view, natural);
    }
  }

  function zoomTo(value: number): void {
    update((current, size) => clampView({ ...current, zoom: value }, size, frame));
  }

  function onPointerDown(event: PointerEvent): void {
    if (!ready) {
      return;
    }
    frameNode?.setPointerCapture(event.pointerId);
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (pointers.size === 2) {
      const [first, second] = [...pointers.values()];
      if (first !== undefined && second !== undefined) {
        pinch = { distance: Math.hypot(first.x - second.x, first.y - second.y), zoom: view.zoom };
      }
    }
  }

  function onPointerMove(event: PointerEvent): void {
    const previous = pointers.get(event.pointerId);
    if (previous === undefined) {
      return;
    }
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (pointers.size >= 2 && pinch !== null) {
      const [first, second] = [...pointers.values()];
      if (first !== undefined && second !== undefined && pinch.distance > 0) {
        const ratio = Math.hypot(first.x - second.x, first.y - second.y) / pinch.distance;
        zoomTo(pinch.zoom * ratio);
      }
      return;
    }
    update((current, size) => panBy(current, event.clientX - previous.x, event.clientY - previous.y, size, frame));
  }

  function onPointerUp(event: PointerEvent): void {
    pointers.delete(event.pointerId);
    if (pointers.size < 2) {
      pinch = null;
    }
  }

  function onFrameKey(event: KeyboardEvent): void {
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-PAN_STEP, 0],
      ArrowRight: [PAN_STEP, 0],
      ArrowUp: [0, -PAN_STEP],
      ArrowDown: [0, PAN_STEP],
    };
    const move = moves[event.key];
    if (move !== undefined) {
      event.preventDefault();
      update((current, size) => panBy(current, move[0], move[1], size, frame));
    } else if (event.key === "+" || event.key === "=") {
      event.preventDefault();
      update((current, size) => zoomBy(current, ZOOM_STEP, size, frame));
    } else if (event.key === "-" || event.key === "_") {
      event.preventDefault();
      update((current, size) => zoomBy(current, -ZOOM_STEP, size, frame));
    }
  }

  $effect(() => {
    const node = frameNode;
    if (node === undefined) {
      return;
    }
    const onWheel = (event: WheelEvent): void => {
      event.preventDefault();
      update((current, size) => zoomBy(current, -event.deltaY * 0.002, size, frame));
    };
    node.addEventListener("wheel", onWheel, { passive: false });
    return () => node.removeEventListener("wheel", onWheel);
  });

  $effect(() => {
    const size = natural;
    const bounds = frame;
    if (size !== null) {
      view = clampView(untrack(() => view), size, bounds);
    }
  });

  function stillName(): string {
    const stem = original.name.replace(/\.[^.]+$/, "").slice(0, 60) || target;
    return `${stem}.png`;
  }

  async function stillFile(size: Size): Promise<File> {
    if (image === undefined) {
      throw new Error("image");
    }
    const rect = cropRect(view, size, frame);
    const plan = drawPlan(rect, size, view.rotation, target);
    const canvas = document.createElement("canvas");
    canvas.width = plan.canvas.width;
    canvas.height = plan.canvas.height;
    const context = canvas.getContext("2d");
    if (context === null) {
      throw new Error("canvas");
    }
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = "high";
    context.translate(plan.shiftX, plan.shiftY);
    context.scale(plan.scale, plan.scale);
    context.translate(plan.turned.width / 2, plan.turned.height / 2);
    context.rotate(plan.radians);
    context.drawImage(image, -size.width / 2, -size.height / 2, size.width, size.height);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (blob === null) {
      throw new Error("blob");
    }
    return new File([blob], stillName(), { type: "image/png" });
  }

  async function confirm(): Promise<void> {
    const size = natural;
    if (size === null || busy) {
      return;
    }
    busy = true;
    try {
      if (kind !== null) {
        onconfirm({ file: original, fields: cropFields(cropRect(view, size, frame), view.rotation) });
      } else {
        onconfirm({ file: await stillFile(size), fields: {} });
      }
    } catch {
      failure = "Le recadrage a échoué dans ce navigateur : réessayez ou choisissez une autre image.";
    } finally {
      busy = false;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} bind:innerWidth={viewportWidth} />

<div class="ui-overlay crop-overlay">
  <button type="button" class="ui-backdrop" aria-label="Annuler le recadrage" tabindex="-1" onclick={oncancel}></button>
  <div
    class="crop ui-dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby={`${uid}-title`}
    aria-describedby={`${uid}-help`}
    data-testid="crop-modal"
    data-target={target}
    data-animated={kind !== null}
    use:focusTrap
  >
    <div class="head">
      <h2 id={`${uid}-title`}>{title}</h2>
      <button type="button" class="close" aria-label="Fermer" onclick={oncancel}><Icon name="close" size={18} /></button>
    </div>
    <p class="help" id={`${uid}-help`}>
      Glissez l'image pour la placer, zoomez avec le curseur, la molette ou deux doigts. Au clavier : flèches pour
      déplacer, + et − pour zoomer.
    </p>
    <div class="stage">
      <button
        type="button"
        class="frame"
        class:round={target === "avatar"}
        aria-label="Image à recadrer : glissez ou utilisez les flèches pour la déplacer, + et − pour zoomer"
        data-testid="crop-frame"
        style:width={`${frame.width}px`}
        style:height={`${frame.height}px`}
        bind:this={frameNode}
        onpointerdown={onPointerDown}
        onpointermove={onPointerMove}
        onpointerup={onPointerUp}
        onpointercancel={onPointerUp}
        onkeydown={onFrameKey}
      >
        <img
          class="picture"
          src={source}
          alt=""
          draggable="false"
          bind:this={image}
          onload={loaded}
          onerror={broken}
          style:width={natural === null ? undefined : `${natural.width * scale}px`}
          style:height={natural === null ? undefined : `${natural.height * scale}px`}
          style:transform={`translate(calc(-50% + ${view.x}px), calc(-50% + ${view.y}px)) rotate(${view.rotation}deg)`}
          class:hidden={!ready}
        />
        {#if !ready && failure === null}
          <span class="loading" role="status">Chargement de l'image…</span>
        {/if}
      </button>
      {#if decorationSource !== null}
        <img
          class="decoration"
          src={decorationSource}
          alt=""
          aria-hidden="true"
          style:width={`${frame.width * 1.2}px`}
          style:height={`${frame.height * 1.2}px`}
        />
      {/if}
    </div>
    {#if failure}
      <p class="ui-alert danger" role="alert" data-testid="crop-error">{failure}</p>
    {/if}
    <div class="controls">
      <label class="zoom">
        <span>Zoom <output>{view.zoom.toFixed(1).replace(".", ",")} ×</output></span>
        <input
          type="range"
          min={ZOOM_MIN}
          max={ZOOM_MAX}
          step="0.01"
          value={view.zoom}
          disabled={!ready}
          data-testid="crop-zoom"
          oninput={(event) => zoomTo(Number((event.currentTarget as HTMLInputElement).value))}
        />
      </label>
      <div class="ui-actions">
        <button
          type="button"
          class="button-secondary"
          disabled={!ready}
          data-testid="crop-rotate"
          onclick={() => update((current, size) => rotateView(current, size, frame))}
        >
          <Icon name="refresh" size={16} />Rotation 90°
        </button>
        <button
          type="button"
          class="button-quiet"
          disabled={!ready}
          data-testid="crop-reset"
          onclick={() => update((_, size) => clampView(initialView(), size, frame))}
        >
          Réinitialiser
        </button>
      </div>
      {#if target === "avatar" && decoration !== null}
        <label class="check">
          <input type="checkbox" bind:checked={showDecoration} data-testid="crop-decoration" />
          Afficher ma décoration dans l'aperçu
        </label>
      {/if}
      <p class="ui-hint">
        {kind !== null
          ? `Animation conservée : le serveur recadre chaque image (${target === "avatar" ? "256 × 256" : `${output.width} × ${output.height}`}).`
          : `Image envoyée en ${output.width} × ${output.height}.`}
      </p>
    </div>
    <div class="ui-actions end">
      <button type="button" class="button-quiet" onclick={oncancel}>Annuler</button>
      <button type="button" class="button-primary" disabled={!ready || busy} data-testid="crop-confirm" onclick={() => void confirm()}>
        {busy ? "Préparation…" : "Appliquer"}
      </button>
    </div>
  </div>
</div>

<style>
  .crop-overlay {
    z-index: var(--z-modal);
  }
  .crop {
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-sizing: border-box;
    width: min(520px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    padding: 16px;
    overflow-y: auto;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.125rem;
  }
  .close {
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .close:hover {
    color: var(--text-strong);
  }
  .help {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .stage {
    position: relative;
    display: grid;
    place-items: center;
    padding: 24px 0;
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .frame {
    position: relative;
    display: block;
    padding: 0;
    border: 0;
    overflow: hidden;
    color: inherit;
    font: inherit;
    border-radius: var(--radius-lg);
    background-color: var(--media-bg);
    box-shadow: 0 0 0 2px var(--border-strong);
    cursor: grab;
    touch-action: none;
    user-select: none;
  }
  .frame:active {
    cursor: grabbing;
  }
  .frame.round {
    border-radius: 50%;
  }
  .frame:focus-visible {
    box-shadow: 0 0 0 3px var(--focus-ring);
    outline: none;
  }
  .picture {
    position: absolute;
    top: 50%;
    left: 50%;
    max-width: none;
    pointer-events: none;
  }
  .picture.hidden {
    visibility: hidden;
  }
  .loading {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .decoration {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    pointer-events: none;
  }
  .controls {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .zoom {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .zoom output {
    color: var(--text-strong);
    font-variant-numeric: tabular-nums;
  }
  .zoom input {
    width: 100%;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .end {
    justify-content: flex-end;
  }
  @media (max-width: 767px) {
    .close {
      width: 44px;
      height: 44px;
    }
  }
</style>
