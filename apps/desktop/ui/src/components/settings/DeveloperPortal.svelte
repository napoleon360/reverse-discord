<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, getBaseUrl } from "../../lib/api";
  import type { Application, ApplicationCommand, IntegrationType, InteractionPlace } from "../../lib/appTypes";
  import { INTENT_FLAGS, botInviteLink, optionLabel, toggledBit } from "../../lib/botKit";
  import {
    applicationCommands,
    createApplication,
    deleteApplication,
    listApplications,
    removeApplicationAvatar,
    resetBotToken,
    setIntents,
    updateApplication,
    uploadApplicationAvatar,
  } from "../../lib/botsApi";
  import { formatDate } from "../../lib/format";
  import { codeFailure } from "../../lib/sharedActions";
  import { SEND_MESSAGES, VIEW_CHANNEL } from "../../lib/permissions";
  import { PERMISSION_FLAGS } from "../../lib/permissionFlags";
  import RcordSwitch from "../RcordSwitch.svelte";
  import AppActivitySettings from "./AppActivitySettings.svelte";
  import AppDiscoverySettings from "./AppDiscoverySettings.svelte";
  import AppOauthSettings from "./AppOauthSettings.svelte";

  type Tab = "general" | "bot" | "install" | "oauth" | "discovery" | "activity" | "commands";

  const TABS: ReadonlyArray<{ id: Tab; label: string }> = [
    { id: "general", label: "Informations générales" },
    { id: "bot", label: "Robot" },
    { id: "install", label: "Installation" },
    { id: "oauth", label: "OAuth2" },
    { id: "discovery", label: "Découverte" },
    { id: "activity", label: "Activité" },
    { id: "commands", label: "Commandes" },
  ];
  const APPLICATIONS_MAX = 10;
  const PLACES: Readonly<Record<InteractionPlace, string>> = {
    guild: "Salons",
    private_channel: "Messages privés et groupes",
    bot_dm: "Conversation du robot officiel",
  };

  let applications = $state<Application[]>([]);
  let selectedId = $state<string | null>(null);
  let tab = $state<Tab>("general");
  let loading = $state(true);
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let newName = $state("");
  let editName = $state("");
  let editDescription = $state("");
  let saved = $state(false);
  let token = $state<{ applicationId: string; value: string } | null>(null);
  let tokenCopied = $state(false);
  let intents = $state(0);
  let permissions = $state(VIEW_CHANNEL | SEND_MESSAGES);
  let linkCopied = $state(false);
  let forGuilds = $state(true);
  let forPeople = $state(false);
  let commands = $state<ApplicationCommand[]>([]);
  let confirmDelete = $state(false);
  let confirmReset = $state(false);
  let avatarInput = $state<HTMLInputElement | undefined>(undefined);

  const selected = $derived(applications.find((application) => application.id === selectedId) ?? null);
  const origin = $derived(getBaseUrl() === "" ? window.location.origin : getBaseUrl());
  const link = $derived(selected === null ? "" : botInviteLink(origin, selected.id, permissions));
  const intentsChanged = $derived(selected !== null && intents !== selected.intents);
  const hasPersonal = $derived(offers(selected, "user_install"));
  const installationsChanged = $derived(forPeople !== hasPersonal || forGuilds !== offers(selected, "guild_install"));

  function offers(application: Application | null, kind: IntegrationType): boolean {
    return (application?.integration_types ?? ["guild_install"]).includes(kind);
  }

  function readInstallations(application: Application): void {
    forGuilds = offers(application, "guild_install");
    forPeople = offers(application, "user_install");
  }

  function reason(error: unknown): string {
    if (error instanceof ApiError) {
      return error.code === 40040 ? "Vous possédez déjà 10 applications, le maximum." : (codeFailure(error) ?? error.message);
    }
    return "La requête n'a pas abouti.";
  }

  function select(application: Application): void {
    selectedId = application.id;
    editName = application.name;
    editDescription = application.description;
    intents = application.intents;
    readInstallations(application);
    saved = false;
    confirmDelete = false;
    confirmReset = false;
    linkCopied = false;
    if (tab === "commands") {
      void loadCommands();
    }
  }

  function replace(application: Application): void {
    applications = applications.map((entry) => (entry.id === application.id ? application : entry));
  }

  async function load(): Promise<void> {
    loading = true;
    try {
      applications = await listApplications();
      const first = applications[0];
      if (selectedId === null && first !== undefined) {
        select(first);
      }
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      loading = false;
    }
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (newName.trim().length < 2) {
      return;
    }
    busy = true;
    try {
      const created = await createApplication(newName.trim(), "");
      applications = [...applications, created.application];
      newName = "";
      select(created.application);
      tab = "bot";
      token = { applicationId: created.application.id, value: created.token };
      tokenCopied = false;
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function saveGeneral(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (selected === null) {
      return;
    }
    busy = true;
    try {
      replace(await updateApplication(selected.id, { name: editName.trim(), description: editDescription.trim() }));
      saved = true;
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function pickAvatar(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (selected === null || file === undefined) {
      return;
    }
    busy = true;
    try {
      replace(await uploadApplicationAvatar(selected.id, file));
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function dropAvatar(): Promise<void> {
    if (selected === null) {
      return;
    }
    busy = true;
    try {
      replace(await removeApplicationAvatar(selected.id));
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function resetToken(): Promise<void> {
    if (selected === null) {
      return;
    }
    confirmReset = false;
    busy = true;
    try {
      const reset = await resetBotToken(selected.id);
      token = { applicationId: selected.id, value: reset.token };
      tokenCopied = false;
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function copy(text: string): Promise<boolean> {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  }

  async function saveIntents(): Promise<void> {
    if (selected === null) {
      return;
    }
    busy = true;
    try {
      const updated = await setIntents(selected.id, intents);
      replace(updated);
      intents = updated.intents;
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function saveInstallations(): Promise<void> {
    if (selected === null || (!forGuilds && !forPeople)) {
      return;
    }
    busy = true;
    try {
      const kinds: IntegrationType[] = [];
      if (forGuilds) {
        kinds.push("guild_install");
      }
      if (forPeople) {
        kinds.push("user_install");
      }
      const updated = await updateApplication(selected.id, { integration_types: kinds });
      replace(updated);
      readInstallations(updated);
      failure = null;
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  async function loadCommands(): Promise<void> {
    if (selected === null) {
      return;
    }
    try {
      commands = await applicationCommands(selected.id);
    } catch (error) {
      failure = reason(error);
    }
  }

  async function remove(): Promise<void> {
    if (selected === null) {
      return;
    }
    busy = true;
    try {
      await deleteApplication(selected.id);
      const gone = selected.id;
      applications = applications.filter((application) => application.id !== gone);
      selectedId = null;
      token = null;
      const first = applications[0];
      if (first !== undefined) {
        select(first);
      }
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  function openTab(next: Tab): void {
    tab = next;
    if (next === "commands") {
      void loadCommands();
    }
  }

  onMount(() => {
    void load();
  });
</script>

<div class="portal" data-testid="developer-portal">
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="portal-error">{failure}</p>
  {/if}
  <div class="layout">
    <aside class="apps">
      <h3>Applications</h3>
      {#if loading}
        <p class="ui-hint">Chargement…</p>
      {:else if applications.length === 0}
        <p class="ui-empty" data-testid="portal-empty">Aucune application pour le moment.</p>
      {/if}
      <ul>
        {#each applications as application (application.id)}
          <li>
            <button
              type="button"
              class="app"
              class:active={application.id === selectedId}
              aria-current={application.id === selectedId}
              data-testid={`portal-app-${application.id}`}
              onclick={() => select(application)}
            >
              <span class="avatar" aria-hidden="true">
                {#if application.icon_url}
                  <img src={application.icon_url} alt="" />
                {:else}
                  {application.name.slice(0, 1).toUpperCase()}
                {/if}
              </span>
              <span class="app-name">{application.name}</span>
            </button>
          </li>
        {/each}
      </ul>
      <form class="new" onsubmit={(event) => void create(event)}>
        <input
          type="text"
          maxlength="32"
          placeholder="Nom de la nouvelle application"
          aria-label="Nom de la nouvelle application"
          data-testid="portal-new-name"
          bind:value={newName}
        />
        <button
          type="submit"
          class="button-primary"
          disabled={busy || newName.trim().length < 2 || applications.length >= APPLICATIONS_MAX}
          data-testid="portal-create"
        >
          Créer
        </button>
      </form>
      <p class="ui-hint">{applications.length} sur {APPLICATIONS_MAX} applications.</p>
    </aside>

    {#if selected !== null}
      <section class="detail" aria-label={`Application ${selected.name}`}>
        <div class="tabs" role="tablist">
          {#each TABS as entry (entry.id)}
            <button
              type="button"
              role="tab"
              class="tab"
              class:active={tab === entry.id}
              aria-selected={tab === entry.id}
              data-testid={`portal-tab-${entry.id}`}
              onclick={() => openTab(entry.id)}
            >
              {entry.label}
            </button>
          {/each}
        </div>

        {#if tab === "general"}
          <form class="pane" onsubmit={(event) => void saveGeneral(event)}>
            <div class="identity">
              <span class="avatar large" aria-hidden="true">
                {#if selected.icon_url}
                  <img src={selected.icon_url} alt="" />
                {:else}
                  {selected.name.slice(0, 1).toUpperCase()}
                {/if}
              </span>
              <div class="avatar-actions">
                <input bind:this={avatarInput} type="file" accept="image/*" class="hidden" onchange={(event) => void pickAvatar(event)} />
                <button type="button" class="button-ghost ui-compact" disabled={busy} onclick={() => avatarInput?.click()}>
                  Changer l'avatar
                </button>
                {#if selected.icon_url}
                  <button type="button" class="button-ghost ui-compact" disabled={busy} onclick={() => void dropAvatar()}>
                    Retirer l'avatar
                  </button>
                {/if}
              </div>
            </div>
            <label class="field">
              <span class="ui-label">Nom</span>
              <input type="text" maxlength="32" bind:value={editName} data-testid="portal-name" />
            </label>
            <label class="field">
              <span class="ui-label">Description</span>
              <textarea maxlength="400" rows="3" bind:value={editDescription} data-testid="portal-description"></textarea>
            </label>
            <p class="ui-hint">
              Identifiant de l'application : <code>{selected.id}</code> · créée le {formatDate(selected.created_at)} ·
              {selected.guild_count ?? 0} serveur{(selected.guild_count ?? 0) > 1 ? "s" : ""}
            </p>
            <div class="actions">
              <button type="submit" class="button-primary" disabled={busy || editName.trim().length < 2} data-testid="portal-save">
                Enregistrer
              </button>
              {#if saved}<span class="ui-hint" role="status">Modifications enregistrées.</span>{/if}
            </div>
            <div class="danger-zone">
              {#if confirmDelete}
                <p class="ui-hint">Le robot quittera tous ses serveurs et son jeton cessera de fonctionner.</p>
                <button type="button" class="button-danger" disabled={busy} onclick={() => void remove()} data-testid="portal-delete-confirm">
                  Supprimer définitivement
                </button>
                <button type="button" class="button-quiet" onclick={() => (confirmDelete = false)}>Annuler</button>
              {:else}
                <button type="button" class="button-ghost ui-compact" onclick={() => (confirmDelete = true)} data-testid="portal-delete">
                  Supprimer l'application
                </button>
              {/if}
            </div>
          </form>
        {:else if tab === "bot"}
          <div class="pane">
            <p class="ui-hint">
              Compte robot <strong>{selected.bot.display_name ?? selected.bot.username}</strong>
              <span class="ui-badge accent">APP</span> · <code>@{selected.bot.username}</code>
            </p>
            {#if token !== null && token.applicationId === selected.id}
              <div class="reveal" data-rcord-protected="bot-token" data-testid="portal-token">
                <p class="ui-hint">
                  Voici le jeton du robot. Copiez-le maintenant : il ne sera plus jamais affiché (seule son empreinte
                  est gardée par le serveur).
                </p>
                <code data-testid="portal-token-value" data-rcord-sensitive="personal">{token.value}</code>
                <button
                  type="button"
                  class="button-ghost ui-compact"
                  data-testid="portal-token-copy"
                  onclick={async () => (tokenCopied = await copy(token?.value ?? ""))}
                >
                  {tokenCopied ? "Copié" : "Copier le jeton"}
                </button>
                <p class="ui-hint">En-tête : <code>Authorization: Bot &lt;jeton&gt;</code></p>
              </div>
            {/if}
            {#if confirmReset}
              <div class="reset-confirm" role="alertdialog" aria-labelledby="portal-reset-title" aria-describedby="portal-reset-warning" data-testid="portal-reset-confirm-box">
                <p class="ui-alert warning" id="portal-reset-title"><strong>Réinitialiser le jeton de {selected.name} ?</strong></p>
                <p class="ui-hint" id="portal-reset-warning">
                  L'ancien jeton cesse aussitôt de fonctionner : si le robot est connecté, il sera immédiatement coupé et devra
                  redémarrer avec le nouveau jeton.
                </p>
                <span class="row">
                  <button type="button" class="button-danger" disabled={busy} onclick={() => void resetToken()} data-testid="portal-reset-confirm">
                    Réinitialiser et couper le robot
                  </button>
                  <button type="button" class="button-quiet" onclick={() => (confirmReset = false)} data-testid="portal-reset-cancel">Annuler</button>
                </span>
              </div>
            {:else}
              <button type="button" class="button-ghost ui-compact" disabled={busy} onclick={() => (confirmReset = true)} data-testid="portal-reset-token">
                Réinitialiser le jeton
              </button>
            {/if}
            <fieldset class="ui-section">
              <legend>Intents du gateway</legend>
              <p class="ui-hint">Seuls les événements des intents cochés sont envoyés au robot.</p>
              {#each INTENT_FLAGS as flag (flag.key)}
                <RcordSwitch
                  label={flag.label}
                  hint={flag.hint}
                  checked={(intents & flag.bit) !== 0}
                  testid={`portal-intent-${flag.key}`}
                  onchange={(on: boolean) => (intents = toggledBit(intents, flag.bit, on))}
                />
              {/each}
              <div class="actions">
                <button type="button" class="button-primary" disabled={busy || !intentsChanged} onclick={() => void saveIntents()} data-testid="portal-intents-save">
                  Enregistrer les intents
                </button>
                <span class="ui-hint">Masque : <code data-testid="portal-intents-mask">{intents}</code></span>
              </div>
            </fieldset>
          </div>
        {:else if tab === "install"}
          <div class="pane">
            <fieldset class="ui-section" disabled={busy}>
              <legend>Installations possibles</legend>
              <RcordSwitch
                bind:checked={forGuilds}
                label="Dans un serveur"
                hint="Le robot rejoint le serveur avec un rôle à son nom."
                testid="portal-install-guild"
              />
              <RcordSwitch
                bind:checked={forPeople}
                label="Pour une personne"
                hint="Ses commandes suivent la personne partout. Votre robot ne reçoit que la commande lancée et ne rejoint rien."
                testid="portal-install-user"
              />
              {#if hasPersonal && !forPeople}
                <p class="ui-alert warning" role="status" data-testid="portal-install-warning">
                  Toutes les personnes qui l'ont installée pour elles la perdront aussitôt.
                </p>
              {:else if !forGuilds && !forPeople}
                <p class="ui-hint" role="status">Gardez au moins une des deux installations.</p>
              {/if}
              <div class="actions">
                <button
                  type="button"
                  class="button-primary"
                  disabled={busy || !installationsChanged || (!forGuilds && !forPeople)}
                  onclick={() => void saveInstallations()}
                  data-testid="portal-install-save"
                >
                  Enregistrer les installations
                </button>
              </div>
            </fieldset>
            <p class="ui-hint">
              Choisissez les permissions du rôle que recevra le robot. Celui qui l'installe ne peut accorder que ce qu'il
              possède lui-même.
            </p>
            <div class="permissions" data-testid="portal-permissions">
              {#each PERMISSION_FLAGS as flag (flag.key)}
                <label class="permission" title={flag.hint}>
                  <input
                    type="checkbox"
                    checked={(permissions & flag.bit) !== 0}
                    data-testid={`portal-permission-${flag.key}`}
                    onchange={(event) => (permissions = toggledBit(permissions, flag.bit, event.currentTarget.checked))}
                  />
                  {flag.label}
                </label>
              {/each}
            </div>
            <label class="field">
              <span class="ui-label">Lien d'installation</span>
              <input type="text" readonly value={link} data-testid="portal-invite-link" />
            </label>
            <div class="actions">
              <button type="button" class="button-primary" onclick={async () => (linkCopied = await copy(link))} data-testid="portal-invite-copy">
                {linkCopied ? "Lien copié" : "Copier le lien"}
              </button>
              <a class="button-ghost ui-compact" href={link} target="_blank" rel="noopener">Ouvrir</a>
              <span class="ui-hint">Masque : <code>{permissions}</code></span>
            </div>
          </div>
        {:else if tab === "oauth"}
          {#key selected.id}
            <AppOauthSettings applicationId={selected.id} name={selected.name} />
          {/key}
        {:else if tab === "discovery"}
          {#key selected.id}
            <AppDiscoverySettings applicationId={selected.id} />
          {/key}
        {:else if tab === "activity"}
          {#key selected.id}
            <AppActivitySettings application={selected} onsaved={replace} />
          {/key}
        {:else}
          <div class="pane">
            <p class="ui-hint">
              Le robot enregistre ses commandes par <code>PUT /api/v1/applications/{selected.id}/commands</code>
              (50 au plus). Pour une commande utilisable en message privé et en groupe, ajoutez
              <code>private_channel</code> à ses <code>contexts</code>.
            </p>
            {#if commands.length === 0}
              <p class="ui-empty" data-testid="portal-commands-empty">Aucune commande enregistrée.</p>
            {:else}
              <ul class="commands" data-testid="portal-commands">
                {#each commands as command (command.id)}
                  <li class="ui-row">
                    <span class="grow">
                      <strong>/{command.name}</strong>
                      <span class="ui-hint">{command.description}{command.guild_id ? " · propre à un serveur" : ""}</span>
                    </span>
                    {#each command.contexts ?? [] as place (place)}
                      <span class="ui-badge accent">{PLACES[place]}</span>
                    {/each}
                    {#each command.options ?? [] as option (option.name)}
                      <span class="ui-badge">{option.name} · {optionLabel(option.type)}{option.required ? "" : " ?"}</span>
                    {/each}
                  </li>
                {/each}
              </ul>
            {/if}
            <button type="button" class="button-ghost ui-compact" onclick={() => void loadCommands()}>Actualiser</button>
          </div>
        {/if}
      </section>
    {/if}
  </div>
</div>

<style>
  .portal {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(180px, 220px) minmax(0, 1fr);
    gap: 16px;
  }
  .apps {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .apps h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
  }
  .apps ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .app {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
  }
  .app.active,
  .app:hover {
    background-color: var(--bg-selected);
    color: var(--text-selected);
  }
  .app-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .avatar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-weight: 700;
  }
  .avatar.large {
    width: 64px;
    height: 64px;
    font-size: 1.5rem;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .new {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    border-bottom: 1px solid var(--border-muted);
  }
  .tab {
    padding: 6px 10px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }
  .tab.active {
    border-bottom-color: var(--rcord-accent, var(--accent));
    color: var(--text-strong);
  }
  .pane {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .identity {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .avatar-actions,
  .actions,
  .danger-zone {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .reset-confirm {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--rcord-danger, #ef4444);
    border-radius: var(--rcord-radius-sm, 6px);
  }
  .reset-confirm p {
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .hidden {
    display: none;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .reveal {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-accent, var(--accent));
    border-radius: 10px;
  }
  code {
    font-family: var(--rcord-font-mono, monospace);
    overflow-wrap: anywhere;
  }
  .permissions {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 6px;
  }
  .permission {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .commands {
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
  }
  @media (max-width: 767px) {
    .layout {
      grid-template-columns: 1fr;
    }
  }
</style>
