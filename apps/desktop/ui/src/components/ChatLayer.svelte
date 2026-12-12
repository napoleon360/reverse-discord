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
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

{#if overlay?.kind === "reactions"}
  {#await import("./ReactionDetailsModal.svelte") then loaded}
    <loaded.default
      place={overlay.place}
      messageId={overlay.messageId}
      emoji={overlay.emoji}
      burst={overlay.burst === true}
      moderate={overlay.moderate}
      onclose={close}
    />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{:else if overlay?.kind === "forward"}
  {#await import("./ForwardMessageModal.svelte") then loaded}
    <loaded.default place={overlay.place} messageId={overlay.messageId} onclose={close} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{:else if overlay?.kind === "link"}
  {#await import("./LinkConfirmModal.svelte") then loaded}
    <loaded.default url={overlay.url} label={overlay.label} onclose={close} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}
