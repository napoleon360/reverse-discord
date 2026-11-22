<script lang="ts">
  import { trapDepth } from "../lib/a11y";
  import { get } from "svelte/store";
  import { inboxPanel, toggleInbox } from "../lib/panels";
  import { app, markOpenConversationRead } from "../lib/store";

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
    if (command && !event.shiftKey && key === "i") {
      event.preventDefault();
      if (get(inboxPanel) !== null) {
        inboxPanel.set(null);
      } else if (!overlayAtCapture && !paletteOpen && !helpOpen) {
        toggleInbox();
      }
      return;
    }
    if (command && !event.shiftKey && key === "f") {
      const field = Array.from(
        document.querySelectorAll<HTMLInputElement>('form.search input[type="search"]'),
      ).find((candidate) => !candidate.disabled && candidate.checkVisibility());
      if (field !== undefined && !overlayAtCapture && !paletteOpen && !helpOpen) {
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
  {#await import("./CommandPalette.svelte") then loaded}
    {@const CommandPalette = loaded.default}
    <CommandPalette onclose={() => (paletteOpen = false)} />
  {/await}
{/if}

{#if helpOpen && signedIn}
  {#await import("./ShortcutHelp.svelte") then loaded}
    {@const ShortcutHelp = loaded.default}
    <ShortcutHelp onclose={() => (helpOpen = false)} />
  {/await}
{/if}
