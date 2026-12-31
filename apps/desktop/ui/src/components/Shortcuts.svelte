<script lang="ts">
  import { trapDepth } from "../lib/a11y";
  import { get } from "svelte/store";
  import { keybinds } from "../lib/keybinds";
  import { matchesCombo } from "../lib/comboMatch";
  import { closeWhenMissing } from "../lib/lateScreen";
  import { inboxPanel, toggleInbox } from "../lib/panels";
  import { app, toggleDeafen, toggleMute } from "../lib/store";
  import { dropOpenReply, markOpenConversationRead } from "../lib/sharedActions";

  const OVERLAYS = '[aria-modal="true"],[data-escape-layer],[role="menu"]';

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
    if (target.isContentEditable || target instanceof HTMLTextAreaElement || target.getAttribute("role") === "combobox") {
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

  function leaveNativeFullscreen(): void {
    if (document.fullscreenElement !== null) {
      void document.exitFullscreen().catch(() => undefined);
    }
  }

  function openPalette(): void {
    leaveNativeFullscreen();
    helpOpen = false;
    paletteOpen = true;
    void closeWhenMissing(import("./CommandPalette.svelte"), "La palette", () => (paletteOpen = false));
  }

  function openHelp(): void {
    leaveNativeFullscreen();
    paletteOpen = false;
    helpOpen = true;
    void closeWhenMissing(import("./ShortcutHelp.svelte"), "L'aide des raccourcis", () => (helpOpen = false));
  }

  function onKey(event: KeyboardEvent): void {
    if (!signedIn || event.isComposing) {
      return;
    }
    const binds = $keybinds.local;
    const command = (event.ctrlKey || event.metaKey) && !event.altKey;
    if (matchesCombo(event, binds.palette)) {
      event.preventDefault();
      if (paletteOpen) {
        paletteOpen = false;
      } else if (!overlayAtCapture || helpOpen) {
        openPalette();
      }
      return;
    }
    if (matchesCombo(event, binds.inbox)) {
      event.preventDefault();
      if (get(inboxPanel) !== null) {
        inboxPanel.set(null);
      } else if (!overlayAtCapture && !paletteOpen && !helpOpen) {
        leaveNativeFullscreen();
        toggleInbox();
      }
      return;
    }
    if (matchesCombo(event, binds.search)) {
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
    if (matchesCombo(event, binds.help)) {
      event.preventDefault();
      if (helpOpen) {
        helpOpen = false;
      } else if (!overlayAtCapture || paletteOpen) {
        openHelp();
      }
      return;
    }
    if ($app.voice.connected && matchesCombo(event, binds["toggle-mute"])) {
      event.preventDefault();
      toggleMute();
      return;
    }
    if ($app.voice.connected && matchesCombo(event, binds["toggle-deafen"])) {
      event.preventDefault();
      toggleDeafen();
      return;
    }
    if ($app.voice.connected && matchesCombo(event, binds["toggle-priority"])) {
      event.preventDefault();
      void import("../lib/prioritySpeaker").then((loaded) => loaded.togglePrioritySpeaking());
      return;
    }
    if ($app.voice.connected && matchesCombo(event, binds["save-replay"])) {
      event.preventDefault();
      void import("../lib/replayControl").then((loaded) => loaded.saveReplayNow());
      return;
    }
    if ($app.voice.connected && matchesCombo(event, binds["save-clip"])) {
      event.preventDefault();
      void import("../lib/clips/control").then((loaded) => loaded.captureClip());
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
      !event.isComposing &&
      !paletteOpen &&
      !helpOpen
    ) {
      if (dropOpenReply()) {
        event.preventDefault();
      } else {
        markOpenConversationRead();
      }
    }
  }
</script>

<svelte:window onkeydowncapture={onCapture} onkeydown={onKey} />

{#if paletteOpen && signedIn}
  {#await import("./CommandPalette.svelte") then loaded}
    {@const CommandPalette = loaded.default}
    <CommandPalette onclose={() => (paletteOpen = false)} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if helpOpen && signedIn}
  {#await import("./ShortcutHelp.svelte") then loaded}
    {@const ShortcutHelp = loaded.default}
    <ShortcutHelp onclose={() => (helpOpen = false)} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}
