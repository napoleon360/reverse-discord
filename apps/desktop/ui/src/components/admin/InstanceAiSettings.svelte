<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError } from "../../lib/api";
  import { instanceAiSettings, updateInstanceAi } from "../../lib/systemApi";
  import type { InstanceAiSettings } from "../../lib/systemApi";
  import RcordSwitch from "../RcordSwitch.svelte";

  let settings = $state<InstanceAiSettings | null>(null);
  let enabled = $state(false);
  let endpoint = $state("");
  let model = $state("");
  let busy = $state(false);
  let saved = $state<string | null>(null);
  let failure = $state<string | null>(null);

  function adopt(next: InstanceAiSettings): void {
    settings = next;
    enabled = next.enabled;
    endpoint = next.endpoint ?? "";
    model = next.model ?? "";
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    busy = true;
    saved = null;
    failure = null;
    try {
      adopt(
        await updateInstanceAi({
          enabled,
          endpoint: endpoint.trim() === "" ? null : endpoint.trim(),
          model: model.trim() === "" ? null : model.trim(),
        }),
      );
      saved = enabled ? "IA locale activée : /ask apparaît pour tous les membres." : "IA locale désactivée.";
    } catch (error) {
      failure = error instanceof ApiError ? error.message : "Enregistrement impossible.";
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
    (boucle locale, 10.x, 172.16-31.x, 192.168.x, .local, .lan). Seul le bot officiel Nex s'en sert : /ask transmet la
    question (1 000 caractères au plus, 15 s d'attente), /recap transmet les derniers messages du salon où un membre le demande.
  </p>
  <RcordSwitch bind:checked={enabled} label="Activer /ask et /recap de Nex" />
  <label class="ui-form-label">
    Adresse du moteur
    <input class="ui-field" type="url" bind:value={endpoint} placeholder="http://192.168.1.20:11434" data-testid="instance-ai-endpoint" />
  </label>
  <label class="ui-form-label">
    Modèle
    <input class="ui-field" type="text" bind:value={model} placeholder="llama3.2:3b" data-testid="instance-ai-model" />
  </label>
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
  .saved {
    color: var(--rcord-text-success, #22c55e);
  }
</style>
