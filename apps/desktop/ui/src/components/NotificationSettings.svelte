<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import NotificationControls from "./NotificationControls.svelte";

  type Props = { scope: "guild" | "channel"; scopeId: Id; name: string; onclose: () => void };

  let { scope, scopeId, name, onclose }: Props = $props();

  const title = $derived(scope === "guild" ? `Notifications du serveur ${name}` : `Notifications du salon #${name}`);

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="overlay">
  <button type="button" class="backdrop" aria-label="Fermer les réglages de notification" onclick={onclose}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="notification-settings-title"
    data-testid={`notif-settings-${scope}`}
    use:focusTrap
  >
    <header>
      <h2 id="notification-settings-title">{title}</h2>
      <button type="button" class="ghost" onclick={onclose}>Fermer</button>
    </header>
    <div class="body">
      <NotificationControls {scope} {scopeId} />
      <p class="hint">
        Le statut « Ne pas déranger » coupe aussi tous les sons et notifications ; les pastilles de
        non-lus restent affichées.
      </p>
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(480px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 10px;
    background: var(--bg-primary);
    box-shadow: 0 16px 48px var(--shadow-high);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }
  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 1.0625rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ghost {
    flex: none;
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow-y: auto;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
</style>
