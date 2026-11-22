<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import Icon from "./Icon.svelte";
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

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer les réglages de notification" onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="notification-settings-title"
    data-testid={`notif-settings-${scope}`}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="bell" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="notification-settings-title">{title}</h2>
        <p class="ui-dialog-subtitle">
          {scope === "guild" ? "S'applique à tous les salons de ce serveur" : "Remplace le réglage du serveur pour ce salon"}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      <NotificationControls {scope} {scopeId} />
      <p class="ui-hint">
        Le statut « Ne pas déranger » coupe aussi tous les sons et notifications, sauf ceux de vos amis
        proches si l'exception est active (Paramètres utilisateur → Notifications) ; les pastilles de
        non-lus restent affichées.
      </p>
    </div>
  </div>
</div>

<style>
  .panel {
    width: min(500px, 100%);
  }
</style>
