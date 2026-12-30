<script lang="ts">
  import { lookOwner } from "../../lib/look";
  import { CLEARED } from "../../lib/lookCleared";
  import { clearLook } from "../../lib/lookMove";

  let confirming = $state(false);
  let busy = $state(false);
  let outcome = $state<"done" | "left" | null>(null);
  let trigger = $state<HTMLButtonElement | null>(null);

  function ask(): void {
    outcome = null;
    confirming = true;
  }

  function keep(): void {
    confirming = false;
    requestAnimationFrame(() => trigger?.focus());
  }

  function focused(node: HTMLElement): void {
    node.focus();
  }

  async function erase(): Promise<void> {
    const owner = lookOwner();
    if (busy || owner === null) {
      return;
    }
    busy = true;
    try {
      outcome = (await clearLook(owner)) ? "done" : "left";
    } catch {
      outcome = "left";
    } finally {
      busy = false;
      keep();
    }
  }
</script>

<div class="erase" data-testid="look-erase">
  <p class="ui-hint">Rend à rcord son aspect de départ, pour ce compte et sur cet appareil seulement. Sont effacés :</p>
  <ul data-testid="look-erase-list">
    {#each CLEARED as part (part.label)}
      <li>{part.label}</li>
    {/each}
  </ul>
  <p class="ui-hint">
    Votre thème, votre couleur d'accentuation, votre icône, vos avatars animés et votre indicateur de saisie restent : ils sont
    enregistrés avec votre compte.
  </p>
  <details>
    <summary>En savoir plus</summary>
    <p class="ui-hint">
      Vos réglages d'accessibilité et de langue, vos brouillons, vos clés de chiffrement, le mode sans échec et la liste des mods
      bloqués ne changent pas. Vos autres comptes et vos autres appareils non plus. Un appel ou une partie de poker en cours garde
      son fond ou son tapis jusqu'à sa fin. Les mods installés ne reviennent pas seuls : gardez une copie de vos thèmes si vous y
      tenez.
    </p>
  </details>
  {#if confirming}
    <p class="ui-alert danger" role="alert" data-testid="look-erase-confirm-text">
      Tout ce qui est dans cette liste sera effacé de cet appareil, sans retour possible.
    </p>
  {/if}
  <div class="ui-actions">
    {#if confirming}
      <button type="button" class="button-secondary" disabled={busy} use:focused onclick={keep} data-testid="look-erase-cancel">
        Annuler
      </button>
      <button type="button" class="button-danger" disabled={busy} onclick={() => void erase()} data-testid="look-erase-confirm">
        {busy ? "Effacement…" : "Confirmer : tout effacer"}
      </button>
    {:else}
      <button type="button" class="button-danger" bind:this={trigger} onclick={ask} data-testid="look-erase-open">
        Effacer ma personnalisation de cet appareil
      </button>
    {/if}
  </div>
  <div role="status">
    {#if outcome === "done"}
      <p class="ui-alert success" data-testid="look-erase-done">Votre personnalisation est effacée de cet appareil.</p>
    {:else if outcome === "left"}
      <p class="ui-alert warning" data-testid="look-erase-left">
        L'effacement n'est pas terminé. Fermez les autres onglets de rcord, puis rechargez la page : il reprendra. Ce que vous
        personnalisez d'ici là sera effacé aussi.
      </p>
    {/if}
  </div>
</div>

<style>
  .erase {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding-left: 20px;
    color: var(--text-strong);
    font-size: 0.8125rem;
    line-height: 1.45;
  }
  summary {
    width: fit-content;
    padding: 4px 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
</style>
