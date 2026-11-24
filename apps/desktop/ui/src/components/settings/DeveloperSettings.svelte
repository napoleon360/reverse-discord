<script lang="ts">
  import { gatewayUrl, getBaseUrl } from "../../lib/api";
  import { display, setDisplay } from "../../lib/displayPrefs";
  import { app } from "../../lib/store";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Endpoint = { label: string; value: string; testid: string };

  let copied = $state<string | null>(null);

  const origin = $derived(getBaseUrl() === "" ? window.location.origin : getBaseUrl());
  const endpoints = $derived.by((): Endpoint[] => [
    { label: "API REST", value: `${origin}/api/v1`, testid: "developer-api" },
    { label: "Gateway temps réel", value: gatewayUrl(), testid: "developer-gateway" },
    { label: "Mon identifiant", value: $app.user?.id ?? "", testid: "developer-user-id" },
  ]);

  async function copy(endpoint: Endpoint): Promise<void> {
    try {
      await navigator.clipboard.writeText(endpoint.value);
      copied = endpoint.label;
    } catch {
      copied = null;
    }
  }
</script>

<div class="pane" data-testid="settings-panel-developer">
  <fieldset class="ui-section first">
    <legend>Portail Développeur</legend>
    <p class="ui-hint">
      Accès rapide aux points d'entrée de votre serveur rcord. Le protocole est propre à rcord : il est décrit
      dans le dépôt du projet (docs/protocol : rest-api.md, gateway.md, voice.md). Créez ci-dessous vos
      applications, leurs robots et leurs commandes.
    </p>
    <ul class="list">
      {#each endpoints as endpoint (endpoint.label)}
        <li class="ui-row">
          <span class="grow">
            <span class="ui-label">{endpoint.label}</span>
            <code data-testid={endpoint.testid} data-rcord-sensitive="personal">{endpoint.value}</code>
          </span>
          <button type="button" class="button-ghost ui-compact" onclick={() => void copy(endpoint)}>
            {copied === endpoint.label ? "Copié" : "Copier"}
          </button>
        </li>
      {/each}
    </ul>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Applications et robots</legend>
    {#await import("./DeveloperPortal.svelte")}
      <p class="ui-hint">Chargement du Portail Développeur…</p>
    {:then loaded}
      <loaded.default />
    {:catch}
      <p class="ui-alert danger" role="alert">Le Portail Développeur n'a pas pu être chargé.</p>
    {/await}
  </fieldset>
  <fieldset class="ui-section">
    <legend>Outils</legend>
    <RcordSwitch
      label="Mode développeur"
      hint="Ajoute « Copier l'identifiant » aux menus du clic droit."
      checked={$display.developer}
      testid="developer-mode-portal"
      onchange={(on) => setDisplay({ developer: on })}
    />
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  code {
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
</style>
