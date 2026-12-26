<script lang="ts">
  import { updateSettings } from "../lib/store";
  import Icon from "./Icon.svelte";
</script>

<section class="offer" aria-labelledby="requests-offer-title" data-testid="message-requests-offer">
  <Icon name="shield" size={20} />
  <div>
    <h3 id="requests-offer-title">Filtrer les messages des inconnus</h3>
    <p>
      Avec les demandes de messages, une personne qui n'est pas votre amie attend votre accord avant d'arriver dans vos
      messages privés. Votre réglage actuel reste en place tant que vous n'en changez pas.
    </p>
    <div class="actions">
      <button
        type="button"
        class="button-primary"
        data-testid="message-requests-offer-accept"
        onclick={() => updateSettings({ ui: { dm_privacy: "requests" } })}
      >
        Activer les demandes
      </button>
      <button
        type="button"
        class="button-quiet"
        data-testid="message-requests-offer-decline"
        onclick={() => updateSettings({ ui: { message_requests_offer: false } })}
      >
        Garder mon réglage
      </button>
    </div>
  </div>
</section>

<style>
  .offer {
    display: flex;
    gap: 12px;
    padding: 14px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
    color: var(--text-normal);
  }
  h3 {
    margin: 0 0 4px;
    color: var(--text-strong);
    font-size: 0.9375rem;
  }
  p {
    margin: 0 0 10px;
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  @media (max-width: 767px) {
    .actions button {
      min-height: 44px;
    }
  }
</style>
