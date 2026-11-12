<script lang="ts">
  import { app } from "../lib/store";

  const disconnected = $derived(
    $app.user !== null && $app.gatewayEverOnline && $app.gatewayStatus !== "online",
  );
  const waiting = $derived($app.outbox.filter((item) => item.status !== "failed").length);
  const waitingLabel = $derived(
    waiting === 0
      ? "Les messages que vous envoyez seront gardés et partiront au retour de la connexion."
      : `${waiting} message${waiting > 1 ? "s" : ""} en attente d'envoi.`,
  );
</script>

<div class="connection" role="status">
  {#if disconnected}
    <p class="banner" data-testid="reconnect-banner">
      <strong>
        {$app.gatewayStatus === "connecting"
          ? "Connexion au serveur perdue : reconnexion en cours…"
          : "Connexion au serveur perdue : nouvelle tentative dans un instant…"}
      </strong>
      <span>{waitingLabel}</span>
    </p>
  {/if}
</div>

<style>
  .connection {
    position: fixed;
    top: 8px;
    left: 50%;
    z-index: 25;
    max-width: calc(100vw - 32px);
    transform: translateX(-50%);
    pointer-events: none;
  }
  .banner {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 8px 14px;
    border: 1px solid var(--warning);
    border-radius: 8px;
    background: var(--bg-warning-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    box-shadow: 0 8px 24px var(--shadow-medium);
  }
</style>
