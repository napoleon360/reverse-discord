<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../../lib/a11y";
  import { ApiError, idSegment, request } from "../../lib/api";
  import {
    PROVIDERS,
    USER_CONNECTIONS_UPDATE,
    connectionError,
    countLabel,
    hasMetadata,
    metadataLine,
    providerInfo,
    quietLine,
    readConnections,
    readConnectionsUpdate,
    readProviders,
    readUserConnection,
    replaceConnection,
    riotIdParts,
    unavailableHint,
  } from "../../lib/connections";
  import type {
    ConnectionProvider,
    ConnectionSwitches,
    ProviderAvailability,
    UserConnection,
  } from "../../lib/connections";
  import { escapeLayer } from "../../lib/escapeStack";
  import { onDispatch } from "../../lib/panels";
  import { DESKTOP } from "../../lib/platform";
  import { app } from "../../lib/store";
  import { forgetRememberedDevice, rememberedDevices } from "../../lib/accountActions";
  import ConnectionMark from "../ConnectionMark.svelte";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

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
  let connections = $state<UserConnection[]>([]);
  let availability = $state<ProviderAvailability[]>([]);
  let loaded = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let fallbackLink = $state<string | null>(null);
  let waitingFor = $state<ConnectionProvider | null>(null);
  let busy = $state<string | null>(null);
  let errors = $state<Record<string, string>>({});
  let confirming = $state<UserConnection | null>(null);
  let removing = $state(false);
  let domainOpen = $state(false);
  let keepButton = $state<HTMLButtonElement | null>(null);

  const server = $derived($app.baseUrl === "" ? window.location.origin : $app.baseUrl);
  const spotifyActivity = $derived(availability.some((entry) => entry.provider === "spotify" && entry.activity));

  function isAvailable(provider: ConnectionProvider): boolean {
    return availability.some((entry) => entry.provider === provider && entry.available);
  }

  onMount(() => {
    devices = rememberedDevices();
    void readPermissions();
    void load();
    return onDispatch((event, payload) => {
      if (event !== USER_CONNECTIONS_UPDATE) {
        return;
      }
      const next = readConnectionsUpdate(payload);
      if (next === null) {
        return;
      }
      connections = next;
      if (waitingFor !== null && next.some((entry) => entry.provider === waitingFor)) {
        notice = `Compte ${providerInfo(waitingFor).label} connecté et vérifié.`;
        waitingFor = null;
        fallbackLink = null;
      }
    });
  });

  async function load(): Promise<void> {
    try {
      const [list, providers] = await Promise.all([
        request<unknown>("GET", "/users/@me/connections"),
        request<unknown>("GET", "/connections/providers"),
      ]);
      connections = readConnections(list);
      availability = readProviders(providers);
    } catch {
      failure = "Les connexions n'ont pas pu être chargées.";
    } finally {
      loaded = true;
    }
  }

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

  function described(error: unknown): string {
    return error instanceof ApiError ? connectionError(error.code, error.status) : connectionError(null, 0);
  }

  async function connect(provider: ConnectionProvider): Promise<void> {
    if (!isAvailable(provider) || busy !== null) {
      return;
    }
    if (provider === "domain") {
      domainOpen = true;
      return;
    }
    busy = provider;
    failure = null;
    notice = null;
    fallbackLink = null;
    const tab = DESKTOP ? null : window.open("about:blank", "_blank");
    try {
      const answer = await request<{ url?: unknown }>(
        "POST",
        `/users/@me/connections/${provider}/authorize`,
        {},
      );
      const url = typeof answer.url === "string" && /^https?:\/\//.test(answer.url) ? answer.url : null;
      if (url === null) {
        tab?.close();
        failure = connectionError(null, 0);
        return;
      }
      if (tab !== null) {
        tab.opener = null;
        tab.location.replace(url);
      } else if (window.open(url, "_blank", "noopener,noreferrer") === null && !DESKTOP) {
        fallbackLink = url;
      }
      waitingFor = provider;
      notice = DESKTOP
        ? `Terminez la connexion ${providerInfo(provider).label} dans votre navigateur, puis revenez dans rcord : la carte apparaîtra ici.`
        : `Terminez la connexion ${providerInfo(provider).label} dans l'onglet qui vient de s'ouvrir : la carte apparaîtra ici.`;
    } catch (error) {
      tab?.close();
      failure = described(error);
    } finally {
      busy = null;
    }
  }

  function setError(id: string, message: string | null): void {
    const next = { ...errors };
    if (message === null) {
      delete next[id];
    } else {
      next[id] = message;
    }
    errors = next;
  }

  async function refresh(connection: UserConnection): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = connection.id;
    setError(connection.id, null);
    try {
      const raw = await request<unknown>("POST", `/users/@me/connections/${idSegment(connection.id)}/refresh`, {});
      const updated = readUserConnection(raw);
      if (updated !== null) {
        connections = replaceConnection(connections, updated);
      }
    } catch (error) {
      setError(connection.id, described(error));
    } finally {
      busy = null;
    }
  }

  async function toggle(connection: UserConnection, patch: ConnectionSwitches): Promise<void> {
    const previous = connection;
    connections = replaceConnection(connections, { ...connection, ...patch });
    setError(connection.id, null);
    try {
      const raw = await request<unknown>("PATCH", `/users/@me/connections/${idSegment(connection.id)}`, patch);
      const updated = readUserConnection(raw);
      if (updated !== null) {
        connections = replaceConnection(connections, updated);
      }
    } catch (error) {
      connections = replaceConnection(connections, previous);
      setError(connection.id, described(error));
    }
  }

  function askRemoval(connection: UserConnection): void {
    confirming = connection;
  }

  function closeRemoval(): void {
    if (!removing) {
      confirming = null;
    }
  }

  async function confirmRemoval(): Promise<void> {
    const target = confirming;
    if (target === null || removing) {
      return;
    }
    removing = true;
    try {
      await request<void>("DELETE", `/users/@me/connections/${idSegment(target.id)}`);
      connections = connections.filter((entry) => entry.id !== target.id);
      notice = `Compte ${providerInfo(target.provider).label} « ${target.name} » déconnecté.`;
      confirming = null;
    } catch (error) {
      setError(target.id, described(error));
      confirming = null;
    } finally {
      removing = false;
    }
  }

  function verified(connection: UserConnection): void {
    connections = replaceConnection(connections, connection);
    notice = `Domaine ${connection.name} vérifié.`;
    domainOpen = false;
  }
</script>

<div class="pane" data-testid="settings-panel-connections">
  <section class="ui-section first connections" id="settings-anchor-linked-accounts" data-testid="linked-accounts">
    <header class="intro">
      <h2 class="title">Connexions</h2>
      <p class="ui-hint">
        Reliez vos comptes d'autres services pour les afficher sur votre profil. Chaque compte est vérifié par le
        service lui-même (OAuth 2.0, OpenID ou enregistrement de domaine) : personne ne peut se faire passer pour
        vous, et vos jetons restent chiffrés sur le serveur.
      </p>
    </header>
    <div class="add">
      <h3 class="subtitle">Ajouter une nouvelle connexion</h3>
      <ul class="grid" data-testid="connection-providers">
        {#each PROVIDERS as provider (provider.id)}
          {@const open = isAvailable(provider.id)}
          <li>
            <button
              type="button"
              class="tile"
              class:off={!open}
              aria-disabled={!open || !loaded}
              aria-label={open ? `Connecter ${provider.label}` : `${provider.label} : non configuré`}
              title={open ? `Connecter ${provider.label}` : unavailableHint(provider.id)}
              data-testid={`connect-${provider.id}`}
              data-available={open}
              onclick={() => void connect(provider.id)}
            >
              <ConnectionMark provider={provider.id} size={22} />
              <span class="tile-label">{provider.label}</span>
              {#if loaded && !open}
                <span class="tile-off">Non configuré</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    </div>
    {#if failure}
      <p class="ui-alert danger" role="alert" data-testid="connections-error">{failure}</p>
    {/if}
    {#if notice}
      <p class="ui-alert" role="status" data-testid="connections-notice">
        {notice}
        {#if fallbackLink}
          <a href={fallbackLink} target="_blank" rel="noopener noreferrer" data-testid="connections-fallback-link">
            Ouvrir la page de connexion
          </a>
        {/if}
      </p>
    {/if}
    <p class="count" data-testid="connections-count">{loaded ? countLabel(connections.length) : "Chargement…"}</p>
    {#if connections.length > 0}
      <ul class="cards" data-testid="connection-cards">
        {#each connections as connection (connection.id)}
          {@const info = providerInfo(connection.provider)}
          {@const line = metadataLine(connection.provider, connection.metadata)}
          {@const riot = connection.provider === "riot" ? riotIdParts(connection.name) : null}
          <li class="card" data-testid="connection-card" data-provider={connection.provider}>
            <div class="head">
              <ConnectionMark provider={connection.provider} size={20} />
              <div class="who">
                <span class="name">
                  {#if connection.profile_url}
                    <a href={connection.profile_url} target="_blank" rel="noopener noreferrer" data-testid="connection-name">
                      {connection.name}
                    </a>
                  {:else if riot}
                    <span data-testid="connection-name">{riot.game}<span class="tag">#{riot.tag}</span></span>
                  {:else}
                    <span data-testid="connection-name">{connection.name}</span>
                  {/if}
                  <span class="verified" title="Compte vérifié" data-testid="connection-verified">
                    <Icon name="verified" size={16} />
                    <span class="sr-only">vérifié</span>
                  </span>
                </span>
                <span class="platform">{info.label}</span>
              </div>
              <button
                type="button"
                class="remove"
                aria-label={`Déconnecter ${info.label} ${connection.name}`}
                title="Déconnecter"
                data-testid="connection-remove"
                onclick={() => askRemoval(connection)}
              >
                <Icon name="close" size={18} />
              </button>
            </div>
            <div class="strip">
              <span class="meta" data-testid="connection-meta">{line ?? quietLine(connection.provider)}</span>
              {#if connection.refreshable}
                <button
                  type="button"
                  class="button-secondary ui-compact"
                  disabled={busy !== null}
                  data-testid="connection-refresh"
                  onclick={() => void refresh(connection)}
                >
                  <Icon name="refresh" size={14} />
                  {busy === connection.id ? "Actualisation…" : "Actualiser"}
                </button>
              {/if}
            </div>
            <div class="switches">
              <RcordSwitch
                checked={connection.show_on_profile}
                label="Afficher sur mon profil"
                testid="connection-show-profile"
                onchange={(value) => void toggle(connection, { show_on_profile: value })}
              />
              {#if hasMetadata(connection.metadata)}
                <RcordSwitch
                  checked={connection.show_metadata}
                  label="Afficher les détails sur mon profil"
                  testid="connection-show-metadata"
                  onchange={(value) => void toggle(connection, { show_metadata: value })}
                />
              {/if}
              {#if connection.provider === "spotify"}
                <RcordSwitch
                  checked={connection.show_activity}
                  label="Afficher Spotify comme statut"
                  hint={spotifyActivity
                    ? "Visible de vos amis et des membres de vos serveurs tant que vous n'êtes pas invisible."
                    : "Indisponible : Spotify n'est pas configuré sur ce serveur."}
                  disabled={!spotifyActivity && !connection.show_activity}
                  testid="connection-show-activity"
                  onchange={(value) => void toggle(connection, { show_activity: value })}
                />
              {/if}
            </div>
            {#if errors[connection.id]}
              <p class="ui-alert danger" role="alert" data-testid="connection-error">{errors[connection.id]}</p>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
  <fieldset class="ui-section">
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
      Aucune application tierce n'a accès à votre compte : rcord ne délivre aucun jeton OAuth à une application
      extérieure. Vos propres robots se gèrent dans Paramètres → Développeurs.
    </p>
  </fieldset>
</div>

{#if confirming}
  {@const target = confirming}
  <div class="ui-overlay top">
    <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Annuler la déconnexion" onclick={closeRemoval}></button>
    <div
      class="ui-dialog panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="connection-remove-title"
      aria-describedby="connection-remove-text"
      data-testid="connection-remove-dialog"
      use:focusTrap={{ initial: () => keepButton }}
      use:escapeLayer={closeRemoval}
    >
      <div class="content">
        <ConnectionMark provider={target.provider} size={20} />
        <div class="ui-stack">
          <h2 class="ui-dialog-title" id="connection-remove-title">Déconnecter {providerInfo(target.provider).label} ?</h2>
          <p class="text" id="connection-remove-text">
            Le compte « {target.name} » disparaîtra de votre profil et ses jetons seront effacés du serveur. Vous
            pourrez le reconnecter à tout moment.
          </p>
        </div>
      </div>
      <div class="ui-dialog-foot">
        <button type="button" class="button-quiet" disabled={removing} bind:this={keepButton} onclick={closeRemoval}>
          Annuler
        </button>
        <button
          type="button"
          class="button-danger"
          disabled={removing}
          data-testid="connection-remove-confirm"
          onclick={() => void confirmRemoval()}
        >
          {removing ? "Déconnexion…" : "Déconnecter"}
        </button>
      </div>
    </div>
  </div>
{/if}

{#if domainOpen}
  {#await import("./DomainVerifyDialog.svelte") then loaded}
    <loaded.default onclose={() => (domainOpen = false)} onverified={verified} />
  {:catch}
    <p class="ui-alert danger" role="alert">La vérification de domaine n'a pas pu s'ouvrir.</p>
  {/await}
{/if}

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .connections {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .intro {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: 1.25rem;
  }
  .subtitle,
  .count {
    margin: 0 0 8px;
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .count {
    margin: 4px 0 0;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: 92px;
    padding: 12px 6px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-secondary);
    color: var(--rcord-text-strong);
    font: inherit;
    cursor: pointer;
    transition:
      background-color 0.15s ease,
      border-color 0.15s ease,
      transform 0.15s ease;
  }
  .tile:hover:not(.off),
  .tile:focus-visible {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-hover);
  }
  .tile:active:not(.off) {
    transform: translateY(1px);
  }
  .tile.off {
    cursor: not-allowed;
    opacity: 0.55;
    filter: grayscale(0.7);
  }
  .tile-label {
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .tile-off {
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 0;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-tertiary);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 12px 12px 14px;
  }
  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--rcord-text-strong);
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .name a {
    color: inherit;
    text-decoration: none;
  }
  .name a:hover,
  .name a:focus-visible {
    text-decoration: underline;
  }
  .tag {
    margin-left: 1px;
    color: var(--rcord-text-muted);
    font-weight: 600;
  }
  .verified {
    display: inline-flex;
    flex: none;
    color: var(--rcord-brand);
  }
  .platform {
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .remove {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .remove:hover,
  .remove:focus-visible {
    background-color: var(--rcord-bg-danger-soft);
    color: var(--rcord-danger);
  }
  .strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 14px;
    background-color: var(--rcord-bg-secondary);
  }
  .meta {
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .switches {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 14px 12px;
  }
  .card > .ui-alert {
    margin: 0 14px 12px;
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
  .top {
    z-index: calc(var(--z-modal) + 30);
  }
  .panel {
    width: min(440px, 100%);
  }
  .content {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 20px 20px 16px;
  }
  .ui-dialog-title {
    white-space: normal;
  }
  .text {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  @media (max-width: 767px) {
    .remove {
      width: 44px;
      height: 44px;
    }
    .tile {
      min-height: 96px;
    }
  }
</style>
