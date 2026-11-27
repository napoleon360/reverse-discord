<script lang="ts">
  import { onMount } from "svelte";
  import { DESKTOP } from "../../lib/platform";
  import { app, forgetRememberedDevice, rememberedDevices } from "../../lib/store";
  import LinkedAccountsSettings from "./LinkedAccountsSettings.svelte";

  type Permission = { name: string; label: string; state: string };

  const PERMISSIONS: ReadonlyArray<{ name: string; label: string }> = [
    { name: "notifications", label: "Notifications" },
    { name: "microphone", label: "Micro" },
    { name: "camera", label: "Caméra" },
    { name: "clipboard-write", label: "Presse-papiers (écriture)" },
  ];
  const STATE_LABELS: Readonly<Record<string, string>> = {
    granted: "autorisé",
    denied: "refusé",
    prompt: "demandé à l'usage",
    unknown: "non géré par ce navigateur",
  };

  let devices = $state<string[]>([]);
  let permissions = $state<Permission[]>([]);

  const server = $derived($app.baseUrl === "" ? window.location.origin : $app.baseUrl);

  onMount(() => {
    devices = rememberedDevices();
    void readPermissions();
  });

  async function readPermissions(): Promise<void> {
    const read = await Promise.all(
      PERMISSIONS.map(async (entry): Promise<Permission> => {
        try {
          const status = await navigator.permissions.query({ name: entry.name as PermissionName });
          return { ...entry, state: status.state };
        } catch {
          return { ...entry, state: "unknown" };
        }
      }),
    );
    permissions = read;
  }

  function forget(slot: string): void {
    forgetRememberedDevice(slot);
    devices = rememberedDevices();
  }

  function slotLabel(slot: string): string {
    const separator = slot.lastIndexOf("|");
    const host = slot.slice(0, separator);
    const name = slot.slice(separator + 1);
    return `${name} sur ${host === "" ? "ce serveur" : host}`;
  }
</script>

<div class="pane" data-testid="settings-panel-connections">
  <fieldset class="ui-section first">
    <legend>Serveur rcord connecté</legend>
    <div class="ui-row">
      <span class="grow">
        <strong data-rcord-sensitive="personal" data-testid="connection-server">{server}</strong>
        <span class="ui-hint">
          Compte {$app.user?.username ?? ""}, {$app.gatewayStatus === "online" ? "connecté en temps réel" : "connexion en cours"}.
        </span>
      </span>
    </div>
  </fieldset>
  <LinkedAccountsSettings />
  <fieldset class="ui-section">
    <legend>Appareils mémorisés</legend>
    <p class="ui-hint">
      Après une double authentification réussie, ce poste garde un jeton d'appareil qui allège les vérifications
      suivantes. L'oublier vous redemandera votre code à la prochaine connexion.
    </p>
    {#if devices.length === 0}
      <p class="ui-empty" data-testid="connections-devices-empty">Aucun appareil mémorisé sur ce poste.</p>
    {:else}
      <ul class="list" data-testid="connections-devices">
        {#each devices as slot (slot)}
          <li class="ui-row">
            <span class="grow" data-rcord-sensitive="personal">{slotLabel(slot)}</span>
            <button type="button" class="button-ghost ui-compact" onclick={() => forget(slot)}>Oublier</button>
          </li>
        {/each}
      </ul>
    {/if}
  </fieldset>
  <fieldset class="ui-section">
    <legend>Autorisations {DESKTOP ? "de l'application" : "du navigateur"}</legend>
    <ul class="list" data-testid="connections-permissions">
      {#each permissions as permission (permission.name)}
        <li class="ui-row">
          <span class="grow">{permission.label}</span>
          <span class="ui-badge" class:success={permission.state === "granted"} class:danger={permission.state === "denied"}>
            {STATE_LABELS[permission.state] ?? permission.state}
          </span>
        </li>
      {/each}
    </ul>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Applications autorisées</legend>
    <p class="ui-empty" data-testid="connections-apps-empty">
      Aucune application tierce n'a accès à votre compte : rcord ne délivre aucun jeton à une application
      extérieure. Les applications et robots arriveront avec le Portail Développeur.
    </p>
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
    gap: 2px;
    min-width: 0;
    color: var(--rcord-text-strong);
    overflow-wrap: anywhere;
  }
</style>
