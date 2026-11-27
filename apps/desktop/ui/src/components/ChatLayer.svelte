<script lang="ts">
  import { chatOverlay } from "../lib/chatOverlay";
  import { lightbox } from "../lib/lightbox";

  const overlay = $derived($chatOverlay);

  function close(): void {
    chatOverlay.set(null);
  }
</script>

{#if $lightbox !== null}
  {#await import("./LightboxGallery.svelte") then loaded}
    <loaded.default />
  {/await}
{/if}

{#if overlay?.kind === "reactions"}
  {#await import("./ReactionDetailsModal.svelte") then loaded}
    <loaded.default
      place={overlay.place}
      messageId={overlay.messageId}
      emoji={overlay.emoji}
      moderate={overlay.moderate}
      onclose={close}
    />
  {/await}
{:else if overlay?.kind === "forward"}
  {#await import("./ForwardMessageModal.svelte") then loaded}
    <loaded.default place={overlay.place} messageId={overlay.messageId} onclose={close} />
  {/await}
{:else if overlay?.kind === "link"}
  {#await import("./LinkConfirmModal.svelte") then loaded}
    <loaded.default url={overlay.url} label={overlay.label} onclose={close} />
  {/await}
{/if}
