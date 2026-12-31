<script lang="ts">
  type Props = { retry: () => Promise<boolean>; testid: string };

  let { retry, testid }: Props = $props();

  let busy = $state(false);
  let failed = $state(false);

  async function again(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    failed = !(await retry().catch(() => false));
    busy = false;
  }
</script>

<div class="ui-alert warning gate" role="alert" data-testid={testid}>
  <p>
    <strong>Tout ce que capte votre micro ouvert est envoyé</strong>, même les bruits de la pièce : le filtre qui coupe les
    silences n'a pas pu se charger.
    {#if failed}Il manque toujours : vérifiez la connexion au serveur, ou rechargez rcord après votre appel.{/if}
  </p>
  <button type="button" class="button-quiet ui-compact" data-testid={`${testid}-retry`} disabled={busy} onclick={() => void again()}>
    {busy ? "Chargement…" : "Réessayer"}
  </button>
</div>

<style>
  .gate {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  p {
    flex: 1 1 180px;
    min-width: 0;
    margin: 0;
  }
</style>
