<script lang="ts">
  import { onMount } from "svelte";
  import { uiIntent } from "../../lib/contextMenu";
  import { orderedPacks } from "../../lib/mods/packStack";
  import { forgetLocalInstall } from "../../lib/mods/marketRegistry";
  import { modsTab } from "../../lib/mods/modsTab";
  import { loadPacks, packState, removePack } from "../../lib/mods/soundPacks";
  import { reloadPacks } from "../../lib/mods/packLink";
  import { deletePlugin, loadPlugins, pluginsState } from "../../lib/plugins/pluginStore";
  import { app } from "../../lib/store";
  import { deleteTheme, loadStudio, resumeCustomCss, studio } from "../../lib/themeStudio";
  import Icon from "../StartIcon.svelte";

  const COLLAPSED_KEY = "rcord.safeBanner.collapsed";

  type Mod = { key: string; kind: "theme" | "pack" | "plugin"; id: string; name: string };

  const KIND_TEXT: Readonly<Record<Mod["kind"], string>> = { theme: "Thème", pack: "Pack de sons", plugin: "Plugin" };

  let choice = $state(readCollapsed());
  let confirmKey = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const mods = $derived.by((): Mod[] => [
    ...$studio.themes.filter((theme) => theme.enabled).map((theme) => ({ key: `theme:${theme.id}`, kind: "theme" as const, id: theme.id, name: theme.name })),
    ...orderedPacks($packState.stack, $packState.packs)
      .filter((row) => row.entry.enabled)
      .map((row) => ({ key: `pack:${row.pack.id}`, kind: "pack" as const, id: row.pack.id, name: row.pack.name })),
    ...$pluginsState.plugins
      .filter((plugin) => plugin.status === "active")
      .map((plugin) => ({ key: `plugin:${plugin.id}`, kind: "plugin" as const, id: plugin.id, name: plugin.name })),
  ]);

  const collapsed = $derived(choice ?? mods.length === 0);

  onMount(() => {
    void loadStudio().catch(() => undefined);
    void loadPacks(true);
    void loadPlugins(true);
  });

  function readCollapsed(): boolean | null {
    try {
      const stored = sessionStorage.getItem(COLLAPSED_KEY);
      return stored === null ? null : stored === "1";
    } catch {
      return null;
    }
  }

  function setCollapsed(next: boolean): void {
    choice = next;
    try {
      sessionStorage.setItem(COLLAPSED_KEY, next ? "1" : "0");
    } catch {
      return;
    }
  }

  async function remove(mod: Mod): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    try {
      if (mod.kind === "theme") {
        await deleteTheme(mod.id);
      } else if (mod.kind === "plugin") {
        await deletePlugin(mod.id);
        forgetLocalInstall("plugin", mod.id);
      } else {
        await removePack(mod.id);
        forgetLocalInstall("soundpack", mod.id);
      }
      confirmKey = null;
    } catch {
      error = "Suppression impossible : la base locale est peut-être bloquée par un autre onglet.";
    } finally {
      busy = false;
    }
  }

  function manage(): void {
    modsTab.set($packState.packs.length > 0 && $studio.themes.every((theme) => !theme.enabled) ? "sounds" : "appearance");
    uiIntent.set({ kind: "account", section: "custom-css" });
  }

  async function leave(): Promise<void> {
    busy = true;
    try {
      sessionStorage.removeItem(COLLAPSED_KEY);
    } catch {
      choice = null;
    }
    try {
      await resumeCustomCss();
      await reloadPacks();
    } finally {
      busy = false;
    }
  }
</script>

<div class="safe-banner" class:collapsed data-rcord-protected="safe-mode-banner" data-testid="safe-mode-banner">
  {#if collapsed}
    <button type="button" class="button-secondary pill" data-testid="safe-mode-banner-expand" aria-expanded="false" onclick={() => setCollapsed(false)}>
      <Icon name="shield" size={14} />
      Mode sans échec
    </button>
  {:else}
    <section class="panel" aria-labelledby="safe-banner-title">
      <div class="head">
        <Icon name="shield" size={18} />
        <h2 id="safe-banner-title">Mode sans échec</h2>
        <button type="button" class="button-ghost icon" aria-label="Réduire le bandeau du mode sans échec" aria-expanded="true" data-testid="safe-mode-banner-collapse" onclick={() => setCollapsed(true)}>
          <Icon name="chevron-up" size={16} />
        </button>
      </div>
      <p class="text">
        Thèmes, CSS personnalisé, image de fond, packs de sons et plugins sont coupés. Si l'un d'eux a rendu rcord
        illisible, bruyant ou lent, supprimez-le ici, puis quittez le mode sans échec.
      </p>
      {#if mods.length === 0}
        <p class="text muted" data-testid="safe-mode-banner-empty">Aucun mod n'était actif.</p>
      {:else}
        <ul class="mods" aria-label="Mods actifs avant le mode sans échec">
          {#each mods as mod (mod.key)}
            <li data-testid="safe-mode-banner-mod" data-mod-kind={mod.kind}>
              <span class="kind">{KIND_TEXT[mod.kind]}</span>
              <span class="name">{mod.name}</span>
              {#if mod.kind === "plugin"}
                <code class="plugin-id" data-testid="safe-mode-banner-plugin-id">{mod.id}</code>
              {/if}
              {#if confirmKey === mod.key}
                <button type="button" class="button-danger ui-compact" disabled={busy} data-testid="safe-mode-banner-remove-confirm" onclick={() => void remove(mod)}>Confirmer</button>
                <button type="button" class="button-ghost ui-compact" onclick={() => (confirmKey = null)}>Annuler</button>
              {:else}
                <button type="button" class="button-ghost ui-compact" data-testid="safe-mode-banner-remove" onclick={() => (confirmKey = mod.key)}>Supprimer</button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      {#if error}
        <p class="text error" role="alert">{error}</p>
      {/if}
      <div class="actions">
        {#if $app.user !== null}
          <button type="button" class="button-ghost ui-compact" data-testid="safe-mode-banner-manage" onclick={manage}>Gérer les mods</button>
        {/if}
        <button type="button" class="button-primary ui-compact" disabled={busy} data-testid="safe-mode-banner-leave" onclick={() => void leave()}>
          Quitter le mode sans échec
        </button>
      </div>
    </section>
  {/if}
</div>

<style>
  .safe-banner {
    position: fixed;
    top: 8px;
    left: 50%;
    z-index: var(--rcord-protected-z);
    box-sizing: border-box;
    width: min(560px, calc(100vw - 32px));
    transform: translateX(-50%);
    font-size: var(--rcord-font-size-sm);
  }
  .safe-banner.collapsed {
    width: auto;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: calc(100dvh - 32px);
    padding: 12px 14px;
    overflow-y: auto;
    border: 1px solid var(--rcord-warning);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-secondary);
    box-shadow: var(--rcord-shadow-lg);
    color: var(--rcord-text-strong);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-warning);
  }
  h2 {
    flex: 1;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .text {
    margin: 0;
    color: var(--rcord-text-normal);
  }
  .muted {
    color: var(--rcord-text-muted);
  }
  .error {
    color: var(--rcord-text-danger);
  }
  .mods {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .mods li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 4px 0;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .kind {
    flex: none;
    color: var(--rcord-text-muted);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .plugin-id {
    flex: none;
    max-width: 45%;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }
  .icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    padding: 0;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--rcord-warning);
    box-shadow: var(--rcord-shadow-lg);
  }
</style>
