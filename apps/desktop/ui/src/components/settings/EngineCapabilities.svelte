<script lang="ts">
  import { onMount } from "svelte";
  import { CAP_LABELS, ENGINE_CAPS, capsText, engineCaps, engineName, trackWorkerCaps } from "../../lib/engineCaps";
  import { workerMakesTracks } from "../../lib/trackSink";

  let caps = $state(engineCaps());
  let outcome = $state<"copied" | "refused" | null>(null);

  const engine = engineName(navigator.userAgent);
  const missing = $derived(ENGINE_CAPS.filter((cap) => !caps[cap]).length);

  onMount(() => {
    void trackWorkerCaps(() => workerMakesTracks()).then((known) => (caps = known));
  });

  async function copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(capsText(caps, engine));
      outcome = "copied";
    } catch {
      outcome = "refused";
    }
  }
</script>

<fieldset class="ui-section" data-testid="engine-capabilities">
  <legend>Capacités du moteur web</legend>
  <p class="ui-hint">
    {engine} : {ENGINE_CAPS.length - missing} fonctions présentes sur {ENGINE_CAPS.length}. Quand l'une manque, rcord prend une autre voie ou
    désactive le réglage.
  </p>
  <details>
    <summary>Voir le tableau</summary>
    <table data-testid="engine-table">
      <thead>
        <tr><th scope="col">Fonction</th><th scope="col">Sert à</th><th scope="col">État</th></tr>
      </thead>
      <tbody>
        {#each ENGINE_CAPS as cap (cap)}
          <tr data-cap={cap} data-present={caps[cap]}>
            <th scope="row">{CAP_LABELS[cap].api}</th>
            <td>{CAP_LABELS[cap].use}</td>
            <td class="state">{caps[cap] ? "Présente" : "Absente"}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </details>
  <div class="ui-actions">
    <button type="button" class="button-secondary" data-testid="engine-copy" onclick={() => void copy()}>
      {outcome === "copied" ? "Tableau copié" : "Copier le tableau"}
    </button>
  </div>
  {#if outcome === "refused"}
    <p class="ui-alert danger" role="alert">Le presse-papiers a refusé la copie.</p>
  {/if}
</fieldset>

<style>
  summary {
    width: fit-content;
    padding: 4px 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
  table {
    width: 100%;
    margin-top: 8px;
    border-collapse: collapse;
    font-size: var(--rcord-font-size-sm);
  }
  th,
  td {
    padding: 6px 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-normal, 400);
    text-align: left;
    overflow-wrap: anywhere;
  }
  thead th {
    color: var(--rcord-text-faint);
    font-weight: var(--rcord-font-weight-semibold);
  }
  tbody th {
    font-family: var(--rcord-font-mono);
  }
  .state {
    white-space: nowrap;
  }
</style>
