<script lang="ts">
  import { gatewayUrl, getBaseUrl } from "../../lib/api";
  import { display } from "../../lib/displayPrefs";
  import { setDisplay } from "../../lib/displayPrefsEdit";
  import { app } from "../../lib/store";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Endpoint = { label: string; value: string; testid: string };

  type PortalTab = "apps" | "docs";

  const PORTAL_TABS: ReadonlyArray<{ id: PortalTab; label: string }> = [
    { id: "apps", label: "Applications et robots" },
    { id: "docs", label: "Documentation & Démarrage rapide" },
  ];

  let copied = $state<string | null>(null);
  let tab = $state<PortalTab>("apps");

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
      dans le dépôt du projet (docs/protocol : rest-api.md, gateway.md, voice.md) et résumé dans l'onglet
      « Documentation & Démarrage rapide ». Créez ci-dessous vos applications, leurs robots et leurs commandes.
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
  <div class="tabs" role="tablist" aria-label="Portail Développeur">
    {#each PORTAL_TABS as entry (entry.id)}
      <button
        type="button"
        role="tab"
        class="tab"
        class:active={tab === entry.id}
        aria-selected={tab === entry.id}
        data-testid={`developer-tab-${entry.id}`}
        onclick={() => (tab = entry.id)}
      >
        {entry.label}
      </button>
    {/each}
  </div>
  {#if tab === "apps"}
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
  {:else}
    <fieldset class="ui-section">
      <legend>Documentation & Démarrage rapide</legend>
      {#await import("./DeveloperDocs.svelte")}
        <p class="ui-hint">Chargement de la documentation…</p>
      {:then loaded}
        <loaded.default {origin} gateway={gatewayUrl()} />
      {:catch}
        <p class="ui-alert danger" role="alert">La documentation n'a pas pu être chargée.</p>
      {/await}
    </fieldset>
  {/if}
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
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    border-bottom: 1px solid var(--border-muted);
  }
  .tab {
    padding: 8px 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .tab.active {
    border-bottom-color: var(--rcord-accent, var(--accent));
    color: var(--rcord-text-strong);
    font-weight: 600;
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
