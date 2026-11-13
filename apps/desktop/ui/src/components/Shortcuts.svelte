<script lang="ts">
  import { trapDepth } from "../lib/a11y";
  import { app, markOpenConversationRead } from "../lib/store";
  import CommandPalette from "./CommandPalette.svelte";
  import ShortcutHelp from "./ShortcutHelp.svelte";

  const OVERLAYS = '[aria-modal="true"], #server-panel';

  let paletteOpen = $state(false);
  let helpOpen = $state(false);
  let overlayAtCapture = false;

  const signedIn = $derived($app.user !== null);

  $effect(() => {
    if (!signedIn) {
      paletteOpen = false;
      helpOpen = false;
    }
  });

  function overlayOpen(): boolean {
    return trapDepth() > 0 || document.querySelector(OVERLAYS) !== null;
  }

  function editable(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) {
      return false;
    }
    if (target.isContentEditable || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) {
      return true;
    }
    if (target instanceof HTMLInputElement) {
      return !["checkbox", "radio", "button", "submit", "reset", "range", "color", "file"].includes(
        target.type,
      );
    }
    return false;
  }

  function onCapture(): void {
    overlayAtCapture = overlayOpen();
  }

  function openPalette(): void {
    helpOpen = false;
    paletteOpen = true;
  }

  function openHelp(): void {
    paletteOpen = false;
    helpOpen = true;
  }

  function onKey(event: KeyboardEvent): void {
    if (!signedIn || event.isComposing) {
      return;
    }
    const command = (event.ctrlKey || event.metaKey) && !event.altKey;
    const key = event.key.toLowerCase();
    if (command && !event.shiftKey && key === "k") {
      event.preventDefault();
      if (paletteOpen) {
        paletteOpen = false;
      } else if (!overlayAtCapture || helpOpen) {
        openPalette();
      }
      return;
    }
    if (command && !event.shiftKey && key === "f") {
      const field = document.querySelector<HTMLInputElement>('form.search input[type="search"]');
      if (field !== null && !field.disabled && field.checkVisibility() && !overlayAtCapture && !paletteOpen && !helpOpen) {
        event.preventDefault();
        field.focus();
        field.select();
      }
      return;
    }
    if (command && (event.key === "/" || event.code === "Slash" || event.code === "NumpadDivide")) {
      event.preventDefault();
      if (helpOpen) {
        helpOpen = false;
      } else if (!overlayAtCapture || paletteOpen) {
        openHelp();
      }
      return;
    }
    if (
      event.key === "?" &&
      !command &&
      !event.altKey &&
      !event.defaultPrevented &&
      !overlayAtCapture &&
      !editable(event.target)
    ) {
      event.preventDefault();
      openHelp();
      return;
    }
    if (
      event.key === "Escape" &&
      !command &&
      !event.shiftKey &&
      !event.altKey &&
      !event.defaultPrevented &&
      !overlayAtCapture &&
      !paletteOpen &&
      !helpOpen
    ) {
      markOpenConversationRead();
    }
  }
</script>

<svelte:window onkeydowncapture={onCapture} onkeydown={onKey} />

{#if paletteOpen && signedIn}
  <CommandPalette onclose={() => (paletteOpen = false)} />
{/if}

{#if helpOpen && signedIn}
  <ShortcutHelp onclose={() => (helpOpen = false)} />
{/if}
