<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError } from "../../lib/api";
  import { companionAiSettings, updateCompanionAi } from "../../lib/systemApi";
  import type { CompanionAiSettings } from "../../lib/systemApi";
  import RcordSwitch from "../RcordSwitch.svelte";

  let settings = $state<CompanionAiSettings | null>(null);
  let enabled = $state(false);
  let endpoint = $state("");
  let model = $state("");
  let busy = $state(false);
  let saved = $state<string | null>(null);
  let failure = $state<string | null>(null);

  function adopt(next: CompanionAiSettings): void {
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
        await updateCompanionAi({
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
    void companionAiSettings()
      .then(adopt)
      .catch(() => {
        failure = "Réglage de l'IA locale indisponible.";
      });
  });
</script>

<form class="companion" onsubmit={save} data-testid="admin-companion-ai">
  <p class="ui-hint">
    Facultatif et désactivé par défaut. Pointez vers un moteur compatible OpenAI ou Ollama hébergé sur votre réseau privé
    (boucle locale, 10.x, 172.16-31.x, 192.168.x, .local, .lan). Les questions partent avec un délai de 15 s, 1 000 caractères
    au plus et 5 questions par minute et par membre ; aucun message des salons n'est transmis.
  </p>
  <RcordSwitch bind:checked={enabled} label="Activer /ask auprès d'Echo" />
  <label class="ui-form-label">
    Adresse du moteur
    <input class="ui-field" type="url" bind:value={endpoint} placeholder="http://192.168.1.20:11434" data-testid="companion-endpoint" />
  </label>
  <label class="ui-form-label">
    Modèle
    <input class="ui-field" type="text" bind:value={model} placeholder="llama3.2:3b" data-testid="companion-model" />
  </label>
  <div class="ui-actions">
    <button class="button-primary" type="submit" disabled={busy || settings === null} data-testid="companion-save">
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
  .companion {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .saved {
    color: var(--rcord-text-success, #22c55e);
  }
</style>
