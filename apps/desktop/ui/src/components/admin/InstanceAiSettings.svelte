<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError } from "../../lib/api";
  import { SUMMARY_TUNING_BOUNDS, tuningValid } from "../../lib/socialText";
  import { instanceAiSettings, updateInstanceAi } from "../../lib/systemApi";
  import type { InstanceAiSettings } from "../../lib/systemApi";
  import RcordSwitch from "../RcordSwitch.svelte";

  let settings = $state<InstanceAiSettings | null>(null);
  let enabled = $state(false);
  let endpoint = $state("");
  let model = $state("");
  let windowMinutes = $state(60);
  let burstMessages = $state(25);
  let retentionDays = $state(30);
  let busy = $state(false);
  let saved = $state<string | null>(null);
  let failure = $state<string | null>(null);

  const tuning = $derived({
    summary_window_minutes: windowMinutes,
    summary_burst_messages: burstMessages,
    summary_retention_days: retentionDays,
  });
  const tuningOk = $derived(tuningValid(tuning));

  function adopt(next: InstanceAiSettings): void {
    settings = next;
    enabled = next.enabled;
    endpoint = next.endpoint ?? "";
    model = next.model ?? "";
    windowMinutes = next.summary_window_minutes;
    burstMessages = next.summary_burst_messages;
    retentionDays = next.summary_retention_days;
  }

  function explained(error: unknown): string {
    if (error instanceof ApiError && error.status === 400) {
      return /summar/i.test(error.message)
        ? "Réglages des résumés refusés : fenêtre de 10 à 1 440 minutes, rafale de 10 à 500 messages, conservation de 1 à 365 jours."
        : "Réglage refusé : l'adresse doit viser une machine de votre réseau privé et le modèle doit être renseigné.";
    }
    if (error instanceof ApiError && error.status === 403) {
      return "Confirmation administrateur requise : reconnectez-vous au Panneau Admin puis réessayez.";
    }
    return "Enregistrement impossible : vérifiez la connexion au serveur.";
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!tuningOk) {
      failure = "Réglages des résumés hors bornes : fenêtre de 10 à 1 440 minutes, rafale de 10 à 500 messages, conservation de 1 à 365 jours.";
      return;
    }
    busy = true;
    saved = null;
    failure = null;
    try {
      adopt(
        await updateInstanceAi({
          enabled,
          endpoint: endpoint.trim() === "" ? null : endpoint.trim(),
          model: model.trim() === "" ? null : model.trim(),
          ...tuning,
        }),
      );
      saved = enabled
        ? "IA de l'instance activée : /ask, /recap et les résumés des serveurs qui les activent."
        : "IA de l'instance désactivée.";
    } catch (error) {
      failure = explained(error);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void instanceAiSettings()
      .then(adopt)
      .catch(() => {
        failure = "Réglage de l'IA locale indisponible.";
      });
  });
</script>

<form class="instance-ai" onsubmit={save} data-testid="admin-instance-ai">
  <p class="ui-hint">
    Facultatif et désactivé par défaut. Pointez vers un moteur compatible OpenAI ou Ollama hébergé sur votre réseau privé
    (boucle locale, 10.x, 172.16-31.x, 192.168.x, .local, .lan) : il peut tourner sur une autre machine que le serveur
    rcord, par exemple un PC avec une carte graphique à côté d'un Raspberry Pi. Le bot officiel Nex s'en sert pour /ask
    (1 000 caractères au plus, 15 s d'attente) et /recap ; les serveurs qui activent les résumés de conversations lui
    envoient leurs rafales de messages, sans pièces jointes ni contenu spoiler.
  </p>
  <RcordSwitch bind:checked={enabled} label="Activer l'IA de l'instance (/ask, /recap et résumés)" />
  <label class="ui-form-label">
    Adresse du moteur
    <input class="ui-field" type="url" bind:value={endpoint} placeholder="http://192.168.1.20:11434" data-testid="instance-ai-endpoint" />
  </label>
  <label class="ui-form-label">
    Modèle
    <input class="ui-field" type="text" bind:value={model} placeholder="llama3.2:3b" data-testid="instance-ai-model" />
  </label>
  <fieldset class="tuning" data-testid="instance-ai-summaries">
    <legend>Résumés de conversations</legend>
    <p class="ui-hint">
      Une rafale est résumée quand plus de {burstMessages} messages arrivent en {windowMinutes} minutes dans un salon
      d'un serveur qui a activé les résumés. Les résumés plus anciens que la durée de conservation sont supprimés.
    </p>
    <div class="tuning-grid">
      <label class="ui-form-label">
        Fenêtre de détection (minutes)
        <input
          class="ui-field"
          type="number"
          inputmode="numeric"
          min={SUMMARY_TUNING_BOUNDS.summary_window_minutes[0]}
          max={SUMMARY_TUNING_BOUNDS.summary_window_minutes[1]}
          step="1"
          bind:value={windowMinutes}
          data-testid="instance-ai-window"
        />
      </label>
      <label class="ui-form-label">
        Messages pour une rafale
        <input
          class="ui-field"
          type="number"
          inputmode="numeric"
          min={SUMMARY_TUNING_BOUNDS.summary_burst_messages[0]}
          max={SUMMARY_TUNING_BOUNDS.summary_burst_messages[1]}
          step="1"
          bind:value={burstMessages}
          data-testid="instance-ai-burst"
        />
      </label>
      <label class="ui-form-label">
        Conservation des résumés (jours)
        <input
          class="ui-field"
          type="number"
          inputmode="numeric"
          min={SUMMARY_TUNING_BOUNDS.summary_retention_days[0]}
          max={SUMMARY_TUNING_BOUNDS.summary_retention_days[1]}
          step="1"
          bind:value={retentionDays}
          data-testid="instance-ai-retention"
        />
      </label>
    </div>
  </fieldset>
  <div class="ui-actions">
    <button class="button-primary" type="submit" disabled={busy || settings === null} data-testid="instance-ai-save">
      {busy ? "Enregistrement…" : "Enregistrer"}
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
  .instance-ai {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .tuning {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .tuning legend {
    padding: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
  }
  .tuning-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 10px;
  }
  .tuning-grid input {
    font-variant-numeric: tabular-nums;
  }
  .saved {
    color: var(--text-success);
  }
</style>
