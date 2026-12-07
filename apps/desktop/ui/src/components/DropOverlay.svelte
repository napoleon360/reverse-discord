<script lang="ts">
  import { dropLabel } from "../lib/chatV2";
  import { portal } from "../lib/portal";
  import Icon from "./Icon.svelte";

  type Props = { place: string | null; immediate: boolean };

  let { place, immediate }: Props = $props();
</script>

<div class="drop-overlay" use:portal data-testid="drop-overlay" aria-hidden="true">
  <div class="card">
    <span class="mark"><Icon name="upload" size={34} /></span>
    <p class="title" data-testid="drop-overlay-label">{dropLabel(place)}</p>
    <p class="hint">
      {immediate ? "Maj enfoncée : envoi immédiat, sans file d'attente" : "Maintenez Maj pour envoyer tout de suite"}
    </p>
  </div>
</div>

<style>
  .drop-overlay {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 50);
    display: grid;
    place-items: center;
    padding: 24px;
    background-color: rgba(8, 10, 16, 0.72);
    pointer-events: none;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: min(420px, 100%);
    padding: 36px 32px 28px;
    border: 2px dashed rgba(255, 255, 255, 0.7);
    border-radius: 18px;
    background-color: var(--brand);
    color: var(--text-on-accent);
    box-shadow: var(--shadow-lg);
    text-align: center;
  }
  .mark {
    display: inline-flex;
  }
  .title {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 800;
  }
  .hint {
    margin: 0;
    opacity: 0.85;
    font-size: 0.8125rem;
  }
</style>
