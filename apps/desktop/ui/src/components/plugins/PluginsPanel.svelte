<script lang="ts">
  import { onMount } from "svelte";
  import { formatBytes } from "../../lib/format";
  import { lookOwner } from "../../lib/look";
  import { checkBeforeImport, guardView } from "../../lib/mods/guardWatch";
  import { blockedFor, currentRegistry, forgetLocalInstall, marketRegistry, revokedHash } from "../../lib/mods/marketRegistry";
  import { REVOKED_COPY } from "../../lib/mods/marketText";
  import { REVOKED_TWIN } from "../../lib/mods/themeMods";
  import type { VerifiedMod } from "../../lib/mods/modFormat";
  import { bundleFiles } from "../../lib/plugins/install";
  import type { Picked } from "../../lib/plugins/install";
  import { LEVEL_TEXT, PAUSED_FOR_CONSENT, acceptPending, addedPermissions, freshGrant, homonymOf, permissionInfo, planUpdate } from "../../lib/plugins/permissions";
  import { PLUGIN_GONE, capacityIssue, deletePlugin, loadPlugins, patchPlugin, pluginsState, readArchive, savePlugin, setStatus } from "../../lib/plugins/pluginStore";
  import type { PluginMeta, PluginSource } from "../../lib/plugins/pluginStore";
  import { bootPlugins, forgetCrashes, retryPlugin, syncPlugins } from "../../lib/plugins/runtime";
  import { pluginHealth } from "../../lib/plugins/surfaces";
  import type { Health } from "../../lib/plugins/surfaces";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { safe: boolean };

  type Pending = { mod: VerifiedMod; archive: Uint8Array; source: PluginSource; mode: "install" | "update" | "consent"; added: string[]; homonym: string | null; unverified: boolean };

  type Notice = { lead: string; name: string; tail: string };

  type DialogState = { id: string; mode: "code" | "permissions" | "journal"; code: string | null };

  let { safe }: Props = $props();

  const owner = lookOwner();

  let checking = $state(false);
  let busyId = $state<string | null>(null);
  let confirmId = $state<string | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<Notice | null>(null);
  let pending = $state<Pending | null>(null);
  let consentBusy = $state(false);
  let consentError = $state<string | null>(null);
  let dialog = $state<DialogState | null>(null);

  const plugins = $derived($pluginsState.plugins);
  const activeCount = $derived(plugins.filter((plugin) => plugin.status === "active").length);
  const dialogPlugin = $derived(dialog === null ? null : (plugins.find((plugin) => plugin.id === dialog?.id) ?? null));

  const UNSAVED = "Enregistrement impossible : l'espace de stockage du navigateur est peut-être plein.";
  const STATUS_TEXT: Readonly<Record<PluginMeta["status"], string>> = { active: "Actif", paused: "En pause", quarantined: "Quarantaine" };
  const STATUS_TONE: Readonly<Record<PluginMeta["status"], string>> = { active: "success", paused: "warning", quarantined: "danger" };

  onMount(() => {
    bootPlugins();
    void loadPlugins(true);
  });

  function watchText(plugin: PluginMeta, health: Health | undefined): string {
    if (safe) {
      return "Arrêté : mode sans échec";
    }
    if (plugin.status !== "active") {
      return "Arrêté";
    }
    switch (health?.watch) {
      case "running":
        return "En marche · répond au chien de garde";
      case "starting":
        return "Démarrage dans son bac à sable…";
      case "waiting":
        return "En attente : le bac à sable n'a pas répondu (hors ligne ?)";
      case "unchecked":
        return "En attente : rcord vérifie d'abord que l'administration ne l'a pas révoqué";
      default:
        return "Arrêté";
    }
  }

  async function readPicked(list: FileList): Promise<Picked[]> {
    return Promise.all(Array.from(list, async (file) => ({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) })));
  }

  async function pick(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const list = input.files;
    if (list === null || list.length === 0 || checking) {
      return;
    }
    checking = true;
    error = null;
    notice = null;
    try {
      const picked = await readPicked(list);
      input.value = "";
      const bundle = await bundleFiles(picked);
      if (!bundle.ok) {
        error = bundle.message;
        return;
      }
      const { checkModBytes } = await import("../../lib/mods/soundPacks");
      const fresh = await checkBeforeImport();
      const check = await checkModBytes(bundle.archive, true);
      if (!check.ok) {
        error = `Plugin refusé : ${check.message}`;
        return;
      }
      await prepare(check.mod, bundle.archive, bundle.source, !fresh).catch(() => {
        error = UNSAVED;
      });
    } catch {
      error = "Le fichier n'a pas pu être lu.";
    } finally {
      checking = false;
      input.value = "";
    }
  }

  async function prepare(mod: VerifiedMod, archive: Uint8Array, source: PluginSource, unverified: boolean): Promise<void> {
    await loadPlugins(true);
    const existing = plugins.find((plugin) => plugin.id === mod.manifest.id) ?? null;
    const homonym = homonymOf(plugins, mod.manifest.id, mod.manifest.name);
    const capacity = capacityIssue(plugins, { id: mod.manifest.id, size: mod.bytes });
    if (capacity !== null) {
      error = capacity;
      return;
    }
    if (existing !== null && blockedFor(currentRegistry(), "plugin", existing.id) !== null) {
      error = REVOKED_TWIN;
      return;
    }
    if (existing === null) {
      consentError = null;
      pending = { mod, archive, source, mode: "install", added: [], homonym, unverified };
      return;
    }
    const added = addedPermissions(existing.permissions, mod.manifest.permissions);
    if (added.length === 0) {
      consentError = null;
      pending = { mod, archive, source, mode: "update", added: [], homonym, unverified };
      return;
    }
    if (owner !== lookOwner()) {
      return;
    }
    const plan = planUpdate(existing, mod.manifest.permissions);
    await savePlugin(metaOf(mod, source, existing, plan), archive, (held) => planUpdate(held, mod.manifest.permissions));
    await syncPlugins(true);
    consentError = null;
    pending = { mod, archive, source, mode: "consent", added, homonym, unverified };
  }

  function metaOf(mod: VerifiedMod, source: PluginSource, existing: PluginMeta | null, grants: ReturnType<typeof freshGrant>): PluginMeta {
    return {
      ...grants,
      id: mod.manifest.id,
      name: mod.manifest.name,
      version: mod.manifest.version,
      author: mod.manifest.author,
      description: mod.manifest.description,
      sha256: mod.sha256,
      size: mod.bytes,
      source,
      installedAt: existing?.installedAt ?? Date.now(),
      updatedAt: Date.now(),
    };
  }

  async function confirm(): Promise<void> {
    if (pending === null || consentBusy) {
      return;
    }
    consentBusy = true;
    consentError = null;
    const { mod, archive, source, mode } = pending;
    if (revokedHash(mod.sha256)) {
      consentError = REVOKED_COPY;
      consentBusy = false;
      return;
    }
    try {
      const existing = plugins.find((plugin) => plugin.id === mod.manifest.id) ?? null;
      if (mode === "install" || existing === null) {
        await savePlugin(metaOf(mod, source, null, freshGrant(mod.manifest.permissions)), archive);
        notice = { lead: "Plugin « ", name: mod.manifest.name, tail: " » installé et activé dans son bac à sable." };
      } else if (mode === "update") {
        await savePlugin(metaOf(mod, source, existing, planUpdate(existing, mod.manifest.permissions)), archive, (held) => planUpdate(held, mod.manifest.permissions));
        notice = { lead: "Plugin « ", name: mod.manifest.name, tail: ` » mis à jour en version ${mod.manifest.version}.` };
      } else {
        const next = await patchPlugin(existing.id, (held) => acceptPending(held, mod.manifest.permissions));
        if (next === null) {
          consentError = PLUGIN_GONE;
          return;
        }
        notice =
          next.status === "active"
            ? { lead: "Nouvelles permissions accordées : « ", name: mod.manifest.name, tail: " » est réactivé." }
            : { lead: "Nouvelles permissions accordées à « ", name: mod.manifest.name, tail: next.status === "paused" ? " », toujours en pause : une autre permission attend votre accord." : " », toujours en quarantaine." };
      }
      pending = null;
      await syncPlugins(true);
      if (revokedHash(mod.sha256)) {
        notice = null;
        error = REVOKED_COPY;
      }
    } catch {
      consentError = UNSAVED;
    } finally {
      consentBusy = false;
    }
  }

  function cancel(): void {
    if (pending?.mode === "consent") {
      notice = { lead: "« ", name: pending.mod.manifest.name, tail: " » reste en pause tant que vous n'acceptez pas ses nouvelles permissions." };
    }
    pending = null;
  }

  async function act(id: string, run: () => Promise<unknown>): Promise<void> {
    if (busyId !== null) {
      return;
    }
    busyId = id;
    error = null;
    try {
      await run();
      await syncPlugins(true);
    } catch {
      error = "Action impossible : la base locale est peut-être bloquée par un autre onglet.";
    } finally {
      busyId = null;
    }
  }

  function toggle(plugin: PluginMeta, on: boolean): void {
    void act(plugin.id, () => (on ? setStatus(plugin.id, "active", null) : setStatus(plugin.id, "paused", "Mis en pause par vous.")));
  }

  function release(plugin: PluginMeta): void {
    forgetCrashes(plugin.id);
    void act(plugin.id, () => patchPlugin(plugin.id, (held) => (held.pending.length > 0 ? { status: "paused", reason: PAUSED_FOR_CONSENT } : { status: "active", reason: null })));
  }

  async function open(plugin: PluginMeta, mode: DialogState["mode"]): Promise<void> {
    if (mode !== "code") {
      dialog = { id: plugin.id, mode, code: null };
      return;
    }
    let code: string | null = null;
    try {
      const archive = await readArchive(plugin.id);
      if (archive !== null) {
        const { checkModBytes } = await import("../../lib/mods/soundPacks");
        const check = await checkModBytes(archive, true);
        code = check.ok ? check.mod.code : null;
      }
    } catch {
      code = null;
    }
    dialog = { id: plugin.id, mode, code };
  }

  async function reviewPending(plugin: PluginMeta): Promise<void> {
    const archive = await readArchive(plugin.id).catch(() => null);
    if (archive === null) {
      error = "Archive locale illisible : réimportez le plugin.";
      return;
    }
    const { checkModBytes } = await import("../../lib/mods/soundPacks");
    const check = await checkModBytes(archive, true);
    if (!check.ok) {
      error = `Archive locale refusée : ${check.message}`;
      return;
    }
    consentError = null;
    pending = { mod: check.mod, archive, source: plugin.source, mode: "consent", added: plugin.pending, homonym: homonymOf(plugins, plugin.id, check.mod.manifest.name), unverified: false };
  }
</script>

<fieldset class="ui-section" id="settings-anchor-plugins" data-testid="plugins-panel">
  <legend>Plugins JavaScript (isolés)</legend>
  <p class="ui-hint">
    Un plugin est du code JavaScript tiers. rcord l'exécute dans un bac à sable à origine opaque, sans réseau, sans accès à
    vos messages, clés, mots de passe ou sessions, et seulement avec les permissions que vous lui accordez. Un chien de garde
    l'arrête et le met en quarantaine s'il bloque plus de 2 secondes, plante deux fois de suite, dépasse 30 appels par
    seconde, envoie un message de plus de 64 Ko ou tourne au moment où la page plante.
  </p>
  <div class="ui-actions">
    <label class="button-primary file" class:disabled={checking || safe}>
      {checking ? "Vérification…" : "Importer un plugin"}
      <input
        type="file"
        accept=".rcordmod,.js,.json,application/zip,text/javascript,application/json"
        multiple
        disabled={checking || safe}
        aria-label="Importer un plugin : archive .rcordmod, ou script .js avec son manifest.json"
        data-testid="plugin-import"
        onchange={(event) => void pick(event)}
      />
    </label>
    <span class="ui-hint num" data-testid="plugin-count">
      {plugins.length} plugin{plugins.length > 1 ? "s" : ""} sur 16, {activeCount} actif{activeCount > 1 ? "s" : ""}
    </span>
  </div>
  <p class="ui-hint">Archive .rcordmod, ou script .js accompagné de son manifest.json (sélectionnez les deux fichiers).</p>
  {#if safe}
    <p class="ui-alert warning" role="status" data-testid="plugins-safe">
      Mode sans échec : aucun plugin ne tourne. Vous pouvez inspecter, mettre en pause ou supprimer un plugin, puis réactiver
      la personnalisation en haut de cette page.
    </p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status" data-testid="plugins-notice">
      {notice.lead}<bdi class="plugin-text" data-testid="plugins-notice-name">{notice.name}</bdi>{notice.tail}
    </p>
  {/if}
  {#if error}
    <p class="ui-alert danger" role="alert" data-testid="plugins-error">{error}</p>
  {/if}
  {#if !$pluginsState.loaded}
    <p class="ui-hint" role="status" data-testid="plugins-loading">Chargement des plugins…</p>
  {:else if $pluginsState.error !== null}
    <p class="ui-alert danger" role="alert" data-testid="plugins-db-error">{$pluginsState.error}</p>
    <button type="button" class="button-secondary ui-compact" data-testid="plugins-reload" onclick={() => void loadPlugins(true)}>
      <Icon name="refresh" size={14} />
      Réessayer
    </button>
  {:else if plugins.length === 0}
    <p class="ui-empty" data-testid="plugins-empty">Aucun plugin installé.</p>
  {:else}
    <ul class="plugins" data-testid="plugin-list">
      {#each plugins as plugin (plugin.id)}
        {@const health = $pluginHealth[plugin.id]}
        <li class="plugin" data-testid="plugin-item" data-plugin-id={plugin.id} data-status={plugin.status} data-watch={health?.watch ?? "stopped"}>
          <div class="ui-row head">
            <RcordSwitch
              bare
              label={`Activer le plugin ${plugin.id}`}
              bind:checked={() => plugin.status === "active", (on) => toggle(plugin, on)}
              disabled={busyId !== null || plugin.status === "quarantined" || plugin.pending.length > 0}
              testid="plugin-toggle"
            />
            <span class="grow">
              <strong class="name">{plugin.name}</strong>
              <code class="plugin-id" data-testid="plugin-id">{plugin.id}</code>
              <span class="ui-hint num">v{plugin.version} · par <bdi class="plugin-text" data-testid="plugin-author">{plugin.author}</bdi> · {formatBytes(plugin.size)}</span>
            </span>
            <span class={`ui-badge ${STATUS_TONE[plugin.status]}`} data-testid="plugin-status">{STATUS_TEXT[plugin.status]}</span>
          </div>
          <div class="detail">
            {#if plugin.reason !== null}
              <p class={`reason ${plugin.status}`} data-testid="plugin-reason">{plugin.reason}</p>
            {/if}
            <p class="ui-hint watch" data-testid="plugin-watch">
              <Icon name="activity" size={12} />
              {watchText(plugin, health)}
              {#if health !== undefined && health.calls > 0}
                · {health.calls} appel{health.calls > 1 ? "s" : ""}, {health.refused} refusé{health.refused > 1 ? "s" : ""}
              {/if}
            </p>
            {#if plugin.granted.length > 0}
              <ul class="chips" aria-label={`Permissions accordées au plugin ${plugin.id}`}>
                {#each plugin.granted as permission (permission)}
                  <li class="chip" title={`${LEVEL_TEXT[permissionInfo(permission).level]} · ${permissionInfo(permission).detail}`}>{permissionInfo(permission).title}</li>
                {/each}
              </ul>
            {:else}
              <p class="ui-hint">Aucune permission accordée.</p>
            {/if}
          </div>
          <div class="ui-actions row-actions">
            {#if plugin.pending.length > 0}
              <button type="button" class="button-primary ui-compact" data-testid="plugin-review" disabled={busyId !== null} onclick={() => void reviewPending(plugin)}>
                Examiner les nouvelles permissions
              </button>
            {/if}
            {#if plugin.status === "quarantined" && blockedFor($marketRegistry, "plugin", plugin.id) !== null}
              <span class="ui-badge danger" data-testid="plugin-revoked">Révoqué par l'administration : quarantaine définitive</span>
            {:else if plugin.status === "quarantined"}
              <button type="button" class="button-secondary ui-compact" data-testid="plugin-release" disabled={busyId !== null || safe} onclick={() => release(plugin)}>
                <Icon name="refresh" size={14} />
                Lever la quarantaine
              </button>
            {:else if health?.watch === "waiting" && plugin.status === "active"}
              <button type="button" class="button-secondary ui-compact" data-testid="plugin-retry" disabled={busyId !== null} onclick={() => void act(plugin.id, () => retryPlugin(plugin.id))}>
                <Icon name="refresh" size={14} />
                Relancer
              </button>
            {/if}
            <button type="button" class="button-ghost ui-compact" data-testid="plugin-inspect" onclick={() => void open(plugin, "code")}>
              <Icon name="eye" size={14} />
              Inspecter le code
            </button>
            <button type="button" class="button-ghost ui-compact" data-testid="plugin-permissions" onclick={() => void open(plugin, "permissions")}>
              <Icon name="key" size={14} />
              Permissions
            </button>
            <button type="button" class="button-ghost ui-compact" data-testid="plugin-journal-open" onclick={() => void open(plugin, "journal")}>
              <Icon name="notebook" size={14} />
              Journal
            </button>
            {#if confirmId === plugin.id}
              <button
                type="button"
                class="button-danger ui-compact"
                data-testid="plugin-remove-confirm"
                disabled={busyId !== null}
                onclick={() =>
                  void act(plugin.id, async () => {
                    confirmId = null;
                    await deletePlugin(plugin.id);
                    forgetLocalInstall("plugin", plugin.id);
                  })}
              >
                Confirmer la suppression
              </button>
              <button type="button" class="button-ghost ui-compact" onclick={() => (confirmId = null)}>Annuler</button>
            {:else}
              <button type="button" class="button-ghost ui-compact danger" data-testid="plugin-remove" onclick={() => (confirmId = plugin.id)}>
                <Icon name="trash" size={14} />
                Supprimer
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</fieldset>

{#if pending !== null}
  {#await import("./PluginConsentModal.svelte") then loaded}
    <loaded.default
      mod={pending.mod}
      mode={pending.mode}
      added={pending.added}
      homonym={pending.homonym}
      unverified={pending.unverified && !$guardView.verified}
      busy={consentBusy}
      error={consentError}
      onconfirm={() => void confirm()}
      oncancel={cancel}
    />
  {:catch}
    <p class="ui-alert warning" role="alert">Fenêtre de consentement indisponible hors ligne : rien n'a été installé.</p>
  {/await}
{/if}

{#if dialog !== null && dialogPlugin !== null}
  {#await import("./PluginDialog.svelte") then loaded}
    <loaded.default plugin={dialogPlugin} mode={dialog.mode} code={dialog.code} onchanged={() => void syncPlugins(true)} onclose={() => (dialog = null)} />
  {:catch}
    <p class="ui-alert warning" role="alert">Fenêtre indisponible hors ligne.</p>
  {/await}
{/if}

<style>
  .file {
    position: relative;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .file.disabled {
    opacity: var(--rcord-state-disabled-opacity);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .plugins {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .plugin {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .head {
    min-width: 0;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .plugin-id {
    align-self: flex-start;
    max-width: 100%;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    overflow-wrap: anywhere;
  }
  .plugin-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding: 0 var(--rcord-space-3);
  }
  .reason {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .reason.quarantined {
    color: var(--rcord-text-danger);
  }
  .watch {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    padding: 1px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 999px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .row-actions {
    justify-content: flex-end;
  }
  .row-actions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .danger {
    color: var(--rcord-text-danger);
  }
  @media (max-width: 767px) {
    .row-actions {
      justify-content: flex-start;
    }
  }
</style>
