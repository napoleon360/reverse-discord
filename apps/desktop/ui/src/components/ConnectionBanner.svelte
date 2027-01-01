<script lang="ts">
  import { outdated } from "../lib/outdated";
  import { app } from "../lib/store";
  import Icon from "./StartIcon.svelte";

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

<div class="connection" class:low={$app.voice.suspended === true} role="status">
  {#if disconnected}
    <div class="banner" data-testid="reconnect-banner">
      <span class="mark" class:busy={$app.gatewayStatus === "connecting"} aria-hidden="true">
        <Icon name="refresh" size={16} />
      </span>
      <p class="lines">
        <strong>
          {$app.gatewayIssue ?? "Connexion au serveur perdue"} : {$app.gatewayStatus === "connecting"
            ? "reconnexion en cours…"
            : "nouvelle tentative dans un instant…"}
        </strong>
        <span>{waitingLabel}</span>
      </p>
    </div>
  {:else if $outdated}
    <div class="banner" data-testid="outdated-banner">
      <span class="mark" aria-hidden="true"><Icon name="refresh" size={16} /></span>
      <p class="lines">
        <strong>rcord a été mis à jour pendant que cette page était ouverte.</strong>
        <span>
          Une partie de la page n'existe plus sur le serveur. Finissez ce que vous écrivez{$app.voice.connected ? " et votre appel" : ""}, puis rechargez.
        </span>
      </p>
      <button type="button" class="button-primary ui-compact reload" data-testid="outdated-reload" onclick={() => window.location.reload()}>
        Recharger la page
      </button>
    </div>
  {/if}
</div>

<style>
  .connection {
    position: fixed;
    top: 8px;
    left: 50%;
    z-index: var(--z-banner);
    max-width: calc(100vw - 32px);
    transform: translateX(-50%);
    pointer-events: none;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px 8px 10px;
    border: 1px solid var(--warning);
    border-radius: var(--radius-lg);
    background-color: var(--bg-warning-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    box-shadow: var(--shadow-lg);
  }
  .reload {
    flex: none;
    pointer-events: auto;
  }
  .mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border-radius: 50%;
    background-color: var(--bg-warning-tint);
    color: var(--text-warning);
  }
  .mark.busy {
    animation: turn 1.4s linear infinite;
  }
  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    margin: 0;
  }
  @media (max-width: 767px) {
    .connection {
      right: 16px;
      left: 16px;
      max-width: none;
      transform: none;
    }
    .connection.low {
      top: auto;
      bottom: 80px;
    }
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
</style>
