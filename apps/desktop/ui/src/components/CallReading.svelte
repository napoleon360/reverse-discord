<script lang="ts">
  import { spoken } from "../lib/callProof";

  type Props = { code: readonly string[]; onclose: () => void };

  let { code, onclose }: Props = $props();

  let place = $state(0);
  let differs = $state(false);

  const done = $derived(place >= code.length);
</script>

<div class="reading" data-testid="call-reading">
  <div role="status">
    {#if differs}
      <p class="alarm" data-testid="call-reading-differs">
        Le bloc {place + 1} est différent. Si personne ne vient d'arriver ni de partir, vos appareils n'utilisent pas les mêmes
        clés : ne dites rien de confidentiel et quittez l'appel.
      </p>
    {:else if done}
      <p class="end" data-testid="call-reading-done">
        Les {code.length} blocs sont les mêmes au moment de cette lecture. rcord n'en garde aucune trace : recommencez après
        chaque arrivée et chaque départ.
      </p>
      <p class="end" data-testid="call-reading-count">
        Un même code ne montre pas une personne en trop : comptez maintenant les personnes de la liste « Qui détient les clés »
        et comparez leurs empreintes.
      </p>
    {:else}
      <p class="step" data-testid="call-reading-step">
        <span>Bloc {place + 1} sur {code.length}</span>
        <strong aria-hidden="true">{code[place]}</strong>
        <span class="sr-only">{spoken([code[place]])}</span>
      </p>
    {/if}
  </div>
  <div class="choices">
    {#if !differs && !done}
      <button type="button" class="button-secondary ui-compact" data-testid="call-reading-same" onclick={() => (place += 1)}>Identique</button>
      <button type="button" class="button-secondary ui-compact" data-testid="call-reading-other" onclick={() => (differs = true)}>Différent</button>
    {/if}
    <button type="button" class="button-quiet ui-compact" data-testid="call-reading-close" onclick={onclose}>
      {differs || done ? "Fermer" : "Arrêter"}
    </button>
  </div>
</div>

<style>
  .reading {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  p {
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .step {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .step strong {
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xl);
    letter-spacing: 0.08em;
  }
  .alarm {
    color: var(--rcord-text-danger);
    font-weight: 600;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
