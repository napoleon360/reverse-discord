<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError } from "../../lib/api";
  import { healthReportSettings, sendHealthReport, updateHealthReport } from "../../lib/systemApi";
  import type { HealthReportSettings } from "../../lib/systemApi";
  import RcordSwitch from "../RcordSwitch.svelte";

  let settings = $state<HealthReportSettings | null>(null);
  let enabled = $state(false);
  let interval = $state("7");
  let busy = $state(false);
  let saved = $state<string | null>(null);
  let failure = $state<string | null>(null);

  function adopt(next: HealthReportSettings): void {
    settings = next;
    enabled = next.enabled;
    interval = String(next.interval_days);
  }

  function failed(error: unknown, fallback: string): void {
    failure = error instanceof ApiError ? error.message : fallback;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    busy = true;
    saved = null;
    failure = null;
    try {
      adopt(await updateHealthReport({ enabled, interval_days: Number(interval) }));
      saved = enabled ? `Rapport automatique tous les ${interval} jours.` : "Rapport automatique désactivé.";
    } catch (error) {
      failed(error, "Enregistrement impossible.");
    } finally {
      busy = false;
    }
  }

  async function sendNow(): Promise<void> {
    busy = true;
    saved = null;
    failure = null;
    try {
      const sent = await sendHealthReport();
      saved = `Rapport envoyé à ${sent.recipients} administrateur${sent.recipients > 1 ? "s" : ""} dans le fil officiel rcord.`;
      adopt(await healthReportSettings());
    } catch (error) {
      failed(error, "Envoi impossible.");
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void healthReportSettings()
      .then(adopt)
      .catch(() => {
        failure = "Réglage du rapport de santé indisponible.";
      });
  });
</script>

<form class="health" onsubmit={save} data-testid="admin-health-report">
  <p class="ui-hint">
    Le compte officiel rcord envoie aux administrateurs un récapitulatif compact : espace disque libre, taille de la base et des
    médias, nouveaux comptes de la semaine, sessions actives et erreurs 5xx depuis le dernier rapport.
  </p>
  <RcordSwitch bind:checked={enabled} label="Envoyer le rapport automatiquement" />
  <label class="ui-form-label">
    Fréquence (jours)
    <input class="ui-field" type="number" min="1" max="30" bind:value={interval} data-testid="health-interval" />
  </label>
  {#if settings?.last_sent_at}
    <p class="ui-hint">Dernier rapport : {new Date(settings.last_sent_at * 1000).toLocaleString("fr-FR")}</p>
  {/if}
  <div class="ui-actions">
    <button class="button-primary" type="submit" disabled={busy || settings === null} data-testid="health-save">
      {busy ? "Patientez…" : "Enregistrer"}
    </button>
    <button class="button-secondary" type="button" disabled={busy} data-testid="health-send" onclick={() => void sendNow()}>
      Envoyer maintenant
    </button>
    {#if saved}
      <span class="saved" role="status">{saved}</span>
    {/if}
  </div>
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
  {/if}
</form>

<style>
  .health {
    display: grid;
    gap: 10px;
  }
  .saved {
    color: var(--rcord-text-success, #22c55e);
    font-size: 0.8125rem;
  }
</style>
