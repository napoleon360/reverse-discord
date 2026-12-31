<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { shownKeys } from "../lib/modKeys";
  import { BoardModel, History } from "../lib/whiteboardModel";
  import type { DrawPhase, DrawnOp } from "../lib/whiteboardModel";
  import { portal } from "../lib/portal";
  import Icon from "./Icon.svelte";
  import WhiteboardStage from "./WhiteboardStage.svelte";

  type Props = {
    image: File | null;
    author: string;
    onsend: (file: File) => Promise<boolean> | boolean;
    onclose: () => void;
  };

  let { image, author, onsend, onclose }: Props = $props();

  const board = new BoardModel();
  const history = new History();
  let version = $state(0);
  let picture = $state<HTMLImageElement | null>(null);
  let stage = $state<WhiteboardStage | undefined>(undefined);
  let sending = $state(false);
  let failure = $state<string | null>(null);
  let objectUrl: string | null = null;

  const canUndo = $derived(version >= 0 && history.canUndo);
  const canRedo = $derived(version >= 0 && history.canRedo);

  function ondraw(op: DrawnOp, phase: DrawPhase): void {
    if (phase !== "end") {
      return;
    }
    if (board.apply(author, op)) {
      const index = board.find(op.id);
      if (index >= 0) {
        history.record(board.items[index]);
      }
      version += 1;
    }
  }

  function undo(): void {
    if (history.undo(board) !== null) {
      version += 1;
    }
  }

  function redo(): void {
    if (history.redo(board) !== null) {
      version += 1;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
      event.preventDefault();
      if (event.shiftKey) {
        redo();
      } else {
        undo();
      }
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "y") {
      event.preventDefault();
      redo();
    }
  }

  async function send(): Promise<void> {
    if (stage === undefined || sending) {
      return;
    }
    sending = true;
    failure = null;
    try {
      const blob = await stage.exportPng();
      const base = image === null ? "dessin" : image.name.replace(/\.[^.]+$/, "") || "image";
      const file = new File([blob], `${base}-annote.png`, { type: "image/png" });
      if (await onsend(file)) {
        onclose();
      } else {
        failure = "Envoi impossible.";
      }
    } catch (error) {
      failure = error instanceof Error ? error.message : "Export impossible.";
    } finally {
      sending = false;
    }
  }

  onMount(() => {
    if (image === null) {
      return;
    }
    objectUrl = URL.createObjectURL(image);
    const loaded = new Image();
    loaded.onload = () => {
      picture = loaded;
    };
    loaded.onerror = () => {
      failure = "Image illisible.";
    };
    loaded.src = objectUrl;
  });

  onDestroy(() => {
    if (objectUrl !== null) {
      URL.revokeObjectURL(objectUrl);
    }
  });
</script>

<div use:portal class="backdrop" role="presentation" onpointerdown={(event) => event.target === event.currentTarget && onclose()}>
  <div
    class="modal ui-glass"
    role="dialog"
    aria-modal="true"
    aria-label={image === null ? "Dessiner" : "Annoter l'image"}
    tabindex="-1"
    data-testid="annotate-modal"
    use:focusTrap
    onkeydown={onKey}
  >
    <header>
      <Icon name="pencil" size={18} />
      <h2>{image === null ? "Dessiner" : "Annoter l'image"}</h2>
      <button type="button" class="icon-button" title={`Annuler (${shownKeys("Ctrl+Z")})`} aria-label="Annuler" disabled={!canUndo} data-testid="annotate-undo" onclick={undo}>
        <Icon name="arrow-left" size={16} />
      </button>
      <button type="button" class="icon-button" title={`Rétablir (${shownKeys("Ctrl+Y")})`} aria-label="Rétablir" disabled={!canRedo} data-testid="annotate-redo" onclick={redo}>
        <Icon name="arrow-right" size={16} />
      </button>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer sans envoyer" onclick={onclose}>
        <Icon name="close" size={16} />
      </button>
    </header>
    <WhiteboardStage bind:this={stage} items={version >= 0 ? board.items : []} {version} {author} background={picture} backdrop={image === null ? "#ffffff" : "#111214"} {ondraw} />
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
    <footer>
      <span class="muted">{board.items.length} élément{board.items.length > 1 ? "s" : ""}</span>
      <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
      <button type="button" class="button-primary" disabled={sending} data-testid="annotate-send" onclick={() => void send()}>
        <Icon name="send" size={14} />
        <span>{sending ? "Envoi…" : "Envoyer dans le chat"}</span>
      </button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 50);
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.6);
  }
  .modal {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(1040px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow: auto;
    padding: 14px;
    border-radius: var(--radius-lg, 14px);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  header h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
  }
  footer {
    justify-content: flex-end;
  }
  .muted {
    flex: 1;
    color: var(--text-muted);
    font-size: 0.8rem;
  }
  .error {
    margin: 0;
    color: var(--rcord-danger, #ef4444);
  }
</style>
