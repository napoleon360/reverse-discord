<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../../lib/a11y";
  import { ApiError, getBaseUrl, idSegment, request } from "../../lib/api";
  import { guardMaskedLink } from "../../lib/chatOverlay";
  import {
    CATEGORY_FILTERS,
    CLAIM_CODE_LENGTH,
    USER_CONNECTIONS_UPDATE,
    claimCode,
    codeFlowNeeded,
    connectionError,
    countLabel,
    detailRows,
    filterCount,
    hasMetadata,
    metadataLine,
    normalizedHandle,
    offeredProviders,
    providerInfo,
    quietLine,
    readConnections,
    readConnectionsUpdate,
    readProviders,
    readUserConnection,
    replaceConnection,
    riotIdParts,
  } from "../../lib/connections";
  import type {
    CategoryFilter,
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
  let filter = $state<CategoryFilter>("all");
  let details = $state<string | null>(null);
  let handleOpen = $state(false);
  let handle = $state("");
  let handleError = $state<string | null>(null);
  let handleField = $state<HTMLInputElement | null>(null);
  let codeFor = $state<ConnectionProvider | null>(null);
  let code = $state("");
  let codeError = $state<string | null>(null);
  let completing = $state(false);

  const uid = $props.id();
  const server = $derived($app.baseUrl === "" ? window.location.origin : $app.baseUrl);
  const spotifyActivity = $derived(availability.some((entry) => entry.provider === "spotify" && entry.activity));
  const shownFilter = $derived<CategoryFilter>(filterCount(availability, filter) > 0 ? filter : "all");
  const offered = $derived(offeredProviders(availability, shownFilter));
  const anyOffered = $derived(filterCount(availability, "all") > 0);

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
        failure = null;
        waitingFor = null;
        fallbackLink = null;
        codeFor = null;
        code = "";
        codeError = null;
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

  function choose(provider: ConnectionProvider): void {
    if (!isAvailable(provider) || busy !== null) {
      return;
    }
    if (provider === "domain") {
      domainOpen = true;
      return;
    }
    if (provider === "bluesky") {
      handle = "";
      handleError = null;
      handleOpen = true;
      return;
    }
    void connect(provider, null);
  }

  async function connect(provider: ConnectionProvider, account: string | null): Promise<boolean> {
    busy = provider;
    failure = null;
    notice = null;
    fallbackLink = null;
    const withCode = codeFlowNeeded(DESKTOP, getBaseUrl(), window.location.origin);
    const tab = DESKTOP ? null : window.open("about:blank", "_blank");
    const label = providerInfo(provider).label;
    try {
      const answer = await request<{ url?: unknown; code_required?: unknown }>(
        "POST",
        `/users/@me/connections/${provider}/authorize`,
        account === null ? { desktop: withCode } : { desktop: withCode, handle: account },
      );
      const url = typeof answer.url === "string" && /^https:\/\//.test(answer.url) ? answer.url : null;
      if (url === null) {
        tab?.close();
        failure = connectionError(null, 0);
        return false;
      }
      if (tab !== null) {
        tab.opener = null;
        tab.location.replace(url);
      } else if (window.open(url, "_blank", "noopener,noreferrer") === null && !DESKTOP) {
        fallbackLink = url;
      }
      waitingFor = provider;
      if (answer.code_required === true) {
        codeFor = provider;
        code = "";
        codeError = null;
        notice = `Autorisez rcord sur ${label} dans votre navigateur, puis collez ci-dessous le code affiché sur la page de retour.`;
      } else {
        codeFor = null;
        notice = `Terminez la connexion ${label} dans l'onglet qui vient de s'ouvrir : la carte apparaîtra ici.`;
      }
      return true;
    } catch (error) {
      tab?.close();
      const message = described(error);
      if (provider === "bluesky" && handleOpen) {
        handleError = message;
      } else {
        failure = message;
      }
      return false;
    } finally {
      busy = null;
    }
  }

  async function submitHandle(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const account = normalizedHandle(handle);
    if (account === null) {
      handleError = connectionError(40131, 400);
      handleField?.focus();
      return;
    }
    handleError = null;
    if (await connect("bluesky", account)) {
      handleOpen = false;
      handle = "";
    }
  }

  function closeHandle(): void {
    if (busy === null) {
      handleOpen = false;
      handleError = null;
    }
  }

  async function complete(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (completing || codeFor === null) {
      return;
    }
    const typed = claimCode(code);
    if (typed === null) {
      codeError = `Le code comporte ${CLAIM_CODE_LENGTH} lettres et chiffres, tirets facultatifs : recopiez-le tel qu'il est affiché.`;
      return;
    }
    completing = true;
    codeError = null;
    const label = providerInfo(codeFor).label;
    try {
      const linked = readUserConnection(
        await request<unknown>("POST", "/users/@me/connections/complete", { code: typed }),
      );
      if (linked !== null) {
        connections = replaceConnection(connections, linked);
      }
      notice = `Compte ${label} connecté et vérifié.`;
      failure = null;
      codeFor = null;
      waitingFor = null;
      code = "";
    } catch (error) {
      codeError = described(error);
    } finally {
      completing = false;
    }
  }

  function cancelCode(): void {
    codeFor = null;
    waitingFor = null;
    code = "";
    codeError = null;
    notice = null;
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
        notice = `Compte ${providerInfo(updated.provider).label} « ${updated.name} » actualisé.`;
        failure = null;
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
      <h3 class="subtitle" id={`${uid}-add`}>Ajouter une connexion</h3>
      {#if !loaded}
        <p class="ui-hint" data-testid="connection-providers-loading">Chargement des services…</p>
      {:else if anyOffered}
        <div class="filters" role="group" aria-label="Filtrer les services" data-testid="connection-filters">
          {#each CATEGORY_FILTERS as entry (entry.id)}
            {@const total = filterCount(availability, entry.id)}
            {#if entry.id === "all" || total > 0}
              <button
                type="button"
                class="filter"
                aria-pressed={shownFilter === entry.id}
                data-testid={`connection-filter-${entry.id}`}
                onclick={() => (filter = entry.id)}
              >
                {entry.label}
                <span class="filter-count">{total}</span>
              </button>
            {/if}
          {/each}
        </div>
        <ul class="grid" aria-labelledby={`${uid}-add`} data-testid="connection-providers">
          {#each offered as provider (provider.id)}
            <li>
              <button
                type="button"
                class="tile"
                aria-disabled={busy !== null}
                aria-label={`Connecter ${provider.label}`}
                title={`Connecter ${provider.label}`}
                data-testid={`connect-${provider.id}`}
                data-available="true"
                onclick={() => choose(provider.id)}
              >
                <ConnectionMark provider={provider.id} size={22} />
                <span class="tile-label">{provider.label}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else if failure === null}
        <p class="ui-hint admin-note" data-testid="connections-none">
          Aucun service n'est activé sur ce serveur rcord. L'administrateur de l'instance peut en activer depuis son
          fichier de configuration (guide d'administration, section « Connexions »).
        </p>
      {/if}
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
    {#if codeFor !== null}
      <form class="claim" data-testid="connection-claim" onsubmit={(event) => void complete(event)}>
        <label class="claim-label" for={`${uid}-code`}>Code de connexion {providerInfo(codeFor).label}</label>
        <div class="claim-row">
          <input
            id={`${uid}-code`}
            class="ui-field claim-field"
            autocomplete="one-time-code"
            autocapitalize="characters"
            spellcheck="false"
            maxlength={40}
            placeholder="XXXX-XXXX-XXXX-XXXX-XXXX-XXXX"
            aria-describedby={`${uid}-code-hint`}
            aria-invalid={codeError !== null}
            data-testid="connection-claim-code"
            bind:value={code}
          />
          <button type="submit" class="button-primary" disabled={completing || code.trim() === ""} data-testid="connection-claim-submit">
            {completing ? "Vérification…" : "Valider"}
          </button>
          <button type="button" class="button-quiet" disabled={completing} onclick={cancelCode}>Annuler</button>
        </div>
        <p class="ui-hint" id={`${uid}-code-hint`}>
          Le code est valable 10 minutes et une seule fois. Il ne relie le compte qu'à votre propre compte rcord.
        </p>
        {#if codeError}
          <p class="ui-alert danger" role="alert" data-testid="connection-claim-error">{codeError}</p>
        {/if}
      </form>
    {/if}
    <p class="count" data-testid="connections-count">{loaded ? countLabel(connections.length) : "Chargement…"}</p>
    {#if connections.length > 0}
      <ul class="cards" data-testid="connection-cards">
        {#each connections as connection (connection.id)}
          {@const info = providerInfo(connection.provider)}
          {@const line = metadataLine(connection.provider, connection.metadata)}
          {@const riot = connection.provider === "riot" ? riotIdParts(connection.name) : null}
          {@const expanded = details === connection.id}
          {@const drawer = `${uid}-details-${connection.id}`}
          <li class="card" data-testid="connection-card" data-provider={connection.provider}>
            <div class="head">
              <ConnectionMark provider={connection.provider} size={20} />
              <div class="who">
                <span class="name">
                  {#if connection.profile_url}
                    {@const url = connection.profile_url}
                    <a
                      href={url}
                      target="_blank"
                      rel="noopener noreferrer"
                      data-testid="connection-name"
                      onclick={(event) => guardMaskedLink(event, url, connection.name)}
                    >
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
              <span class="actions">
                <button
                  type="button"
                  class="button-ghost ui-compact"
                  aria-expanded={expanded}
                  aria-controls={drawer}
                  data-testid="connection-details"
                  onclick={() => (details = expanded ? null : connection.id)}
                >
                  <span class="chevron" class:turned={expanded}><Icon name="chevron-down" size={14} /></span>
                  {expanded ? "Masquer les détails" : "Afficher les détails"}
                </button>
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
              </span>
            </div>
            {#if expanded}
              <div class="drawer" id={drawer} data-testid="connection-drawer">
                <dl class="facts">
                  {#each detailRows(connection) as row (row.label)}
                    <div class="fact">
                      <dt>{row.label}</dt>
                      <dd>{row.value}</dd>
                    </div>
                  {/each}
                </dl>
                {#if hasMetadata(connection.metadata)}
                  <RcordSwitch
                    checked={connection.show_metadata}
                    label="Afficher les détails sur mon profil"
                    testid="connection-show-metadata"
                    onchange={(value) => void toggle(connection, { show_metadata: value })}
                  />
                {/if}
              </div>
            {/if}
            <div class="switches">
              <RcordSwitch
                checked={connection.show_on_profile}
                label="Afficher sur mon profil"
                testid="connection-show-profile"
                onchange={(value) => void toggle(connection, { show_on_profile: value })}
              />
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

{#if handleOpen}
  <div class="ui-overlay top">
    <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Annuler la connexion Bluesky" onclick={closeHandle}></button>
    <div
      class="ui-dialog panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby={`${uid}-handle-title`}
      aria-describedby={`${uid}-handle-text`}
      data-testid="bluesky-handle-dialog"
      use:focusTrap={{ initial: () => handleField }}
      use:escapeLayer={closeHandle}
    >
      <form class="handle-form" onsubmit={(event) => void submitHandle(event)}>
        <div class="content">
          <ConnectionMark provider="bluesky" size={20} />
          <div class="ui-stack">
            <h2 class="ui-dialog-title" id={`${uid}-handle-title`}>Connecter Bluesky</h2>
            <p class="text" id={`${uid}-handle-text`}>
              Indiquez votre pseudo Bluesky (par exemple vous.bsky.social ou votre propre domaine). rcord retrouve
              votre serveur puis vous envoie sur sa page d'autorisation.
            </p>
            <label class="handle-label" for={`${uid}-handle`}>Pseudo Bluesky</label>
            <input
              id={`${uid}-handle`}
              class="ui-field"
              autocomplete="username"
              autocapitalize="none"
              spellcheck="false"
              maxlength={260}
              placeholder="vous.bsky.social"
              aria-invalid={handleError !== null}
              data-testid="bluesky-handle"
              bind:this={handleField}
              bind:value={handle}
            />
            {#if handleError}
              <p class="ui-alert danger" role="alert" data-testid="bluesky-handle-error">{handleError}</p>
            {/if}
          </div>
        </div>
        <div class="ui-dialog-foot">
          <button type="button" class="button-quiet" disabled={busy !== null} onclick={closeHandle}>Annuler</button>
          <button type="submit" class="button-primary" disabled={busy !== null || handle.trim() === ""} data-testid="bluesky-handle-submit">
            {busy === "bluesky" ? "Recherche…" : "Continuer"}
          </button>
        </div>
      </form>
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
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0 0 10px;
  }
  .filter {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 4px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm, 6px);
    background-color: var(--rcord-bg-secondary);
    color: var(--rcord-text-strong);
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color 0.12s cubic-bezier(0.2, 0, 0, 1),
      border-color 0.12s cubic-bezier(0.2, 0, 0, 1);
  }
  .filter:hover,
  .filter:focus-visible {
    background-color: var(--rcord-bg-hover);
  }
  .filter[aria-pressed="true"] {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-selected);
  }
  .filter-count {
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
    font-weight: 500;
  }
  .admin-note {
    margin: 0;
  }
  .handle-form {
    display: contents;
  }
  .claim {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 14px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-secondary);
  }
  .claim-label,
  .handle-label {
    color: var(--rcord-text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .claim-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }
  .claim-field {
    flex: 1 1 220px;
    min-width: 0;
    font-family: var(--rcord-font-mono, monospace);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .claim .ui-hint,
  .claim .ui-alert {
    margin: 0;
  }
  .actions {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chevron {
    display: inline-flex;
    transition: transform 0.12s cubic-bezier(0.2, 0, 0, 1);
  }
  .chevron.turned {
    transform: rotate(180deg);
  }
  .drawer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 14px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .facts {
    display: grid;
    grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
    gap: 4px 12px;
    margin: 0;
  }
  .fact {
    display: contents;
  }
  .fact dt {
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .fact dd {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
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
  .tile:hover,
  .tile:focus-visible {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-hover);
  }
  .tile:active {
    transform: translateY(1px);
  }
  .tile-label {
    min-width: 0;
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: center;
    overflow-wrap: anywhere;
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
  @media (prefers-reduced-motion: reduce) {
    .chevron,
    .filter,
    .tile {
      transition: none;
    }
  }
  @media (max-width: 767px) {
    .remove {
      width: 44px;
      height: 44px;
    }
    .tile {
      min-height: 96px;
    }
    .filter {
      min-height: 44px;
    }
  }
</style>
