<script lang="ts">
  import { describeLoad } from "../lib/cameraBudget";
  import { cameraStatus, retrySegmentation } from "../lib/cameraStatus";

  type Props = { testid?: string };

  let { testid = "camera-status" }: Props = $props();

  const camera = $derived($cameraStatus);
  const label = $derived(
    camera.mode === "segment"
      ? "Détection de la personne active (modèle local)"
      : camera.mode === "loading"
        ? "Chargement du modèle de détection…"
        : camera.mode === "motion"
          ? "Masque par mouvement (repli léger)"
          : "Aucun effet en cours",
  );
</script>

{#if camera.mode !== "off"}
  <div class="camera-status" data-testid={testid} data-mode={camera.mode}>
    <p class="line" role="status">
      <span>{label}</span>
      {#if camera.mode === "segment"}
        <span class="load" data-testid={`${testid}-load`}>{describeLoad(camera.load)}</span>
      {/if}
    </p>
    {#if camera.notice}
      <p class="ui-alert warning" data-testid={`${testid}-notice`}>{camera.notice}</p>
    {/if}
    {#if camera.canRetry}
      <button type="button" class="button-secondary ui-compact" data-testid={`${testid}-retry`} onclick={retrySegmentation}>
        Réessayer la détection de la personne
      </button>
    {/if}
  </div>
{/if}

<style>
  .camera-status {
    display: grid;
    gap: 6px;
    justify-items: start;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .load {
    color: var(--rcord-text-faint);
    font-variant-numeric: tabular-nums;
  }
  .ui-alert {
    margin: 0;
  }
</style>
