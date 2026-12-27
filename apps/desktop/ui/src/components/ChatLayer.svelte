<script lang="ts">
  import { chatOverlay, closeChatLayer } from "../lib/chatOverlay";
  import { lightbox } from "../lib/lightbox";

  const overlay = $derived($chatOverlay);

  function close(): void {
    chatOverlay.set(null);
  }
</script>

{#snippet missing()}
  <div class="missing" role="alert" data-testid="chat-layer-missing">
    <span>Cette fenêtre n'a pas pu se charger. Vérifiez votre connexion, puis réessayez ; si rien ne change, rechargez la page.</span>
    <button type="button" class="button-quiet ui-compact" onclick={closeChatLayer}>Fermer</button>
  </div>
{/snippet}

{#if $lightbox !== null}
  {#await import("./LightboxGallery.svelte") then loaded}
    <loaded.default />
  {:catch}
    {@render missing()}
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
    {@render missing()}
  {/await}
{:else if overlay?.kind === "forward"}
  {#await import("./ForwardMessageModal.svelte") then loaded}
    <loaded.default place={overlay.place} messageId={overlay.messageId} onclose={close} />
  {:catch}
    {@render missing()}
  {/await}
{:else if overlay?.kind === "link"}
  {#await import("./LinkConfirmModal.svelte") then loaded}
    <loaded.default url={overlay.url} label={overlay.label} onclose={close} />
  {:catch}
    {@render missing()}
  {/await}
{/if}

<style>
  .missing {
    position: fixed;
    inset: auto 16px 24px;
    z-index: var(--z-modal);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: fit-content;
    max-width: min(480px, calc(100vw - 32px));
    margin: 0 auto;
    padding: 12px 16px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
    color: var(--text-normal);
  }
</style>
