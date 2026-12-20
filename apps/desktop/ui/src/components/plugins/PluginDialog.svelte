<script lang="ts">
  import { onMount, tick } from "svelte";
  import { focusTrap } from "../../lib/a11y";
  import { displayNow } from "../../lib/displayPrefs";
  import { localeTag } from "../../lib/format";
  import { LEVEL_TEXT, acceptPending, permissionInfo } from "../../lib/plugins/permissions";
  import { patchPlugin } from "../../lib/plugins/pluginStore";
  import type { PluginMeta } from "../../lib/plugins/pluginStore";
  import { pluginJournal } from "../../lib/plugins/surfaces";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Mode = "code" | "permissions" | "journal";

  type Props = {
    plugin: PluginMeta;
    mode: Mode;
    code: string | null;
    onchanged: () => void;
    onclose: () => void;
  };

  let { plugin, mode, code, onchanged, onclose }: Props = $props();

  let closeButton = $state<HTMLButtonElement | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const entries = $derived([...($pluginJournal[plugin.id] ?? [])].reverse());
  const clock = $derived(new Intl.DateTimeFormat(localeTag(displayNow().locale), { hour: "2-digit", minute: "2-digit", second: "2-digit" }));
  const titleLead = $derived(mode === "code" ? "Code source de" : mode === "permissions" ? "Permissions de" : "Journal de");

  onMount(() => {
    void tick().then(() => closeButton?.focus());
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !busy) {
      event.preventDefault();
      event.stopImmediatePropagation();
      onclose();
    }
  }

  async function save(patch: Parameters<typeof patchPlugin>[1]): Promise<void> {
    busy = true;
    error = null;
    try {
      if ((await patchPlugin(plugin.id, patch)) === null) {
        error = "Ce plugin n'est plus installé.";
        return;
      }
      onchanged();
    } catch {
      error = "Enregistrement impossible : la base locale est peut-être bloquée par un autre onglet.";
    } finally {
      busy = false;
    }
  }

  function grant(permission: string, on: boolean): void {
    const granted = on ? [...new Set([...plugin.granted, permission])] : plugin.granted.filter((entry) => entry !== permission);
    void save({ granted });
  }

  function accept(): void {
    const next = acceptPending(plugin);
    void save({ granted: next.granted, pending: next.pending, status: next.status, reason: next.reason });
  }

  function clearJournal(): void {
    pluginJournal.update((all) => ({ ...all, [plugin.id]: [] }));
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="ui-overlay" data-rcord-protected="plugin-dialog">
  <button type="button" class="ui-backdrop" aria-label="Fermer" tabindex="-1" onclick={() => !busy && onclose()}></button>
  <div class="ui-dialog sheet" role="dialog" aria-modal="true" aria-labelledby="plugin-dialog-title" data-testid={`plugin-dialog-${mode}`} use:focusTrap>
    <div class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name={mode === "code" ? "eye" : mode === "permissions" ? "key" : "notebook"} size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="plugin-dialog-title">{titleLead} « <bdi class="plugin-text" data-testid="plugin-dialog-name">{plugin.name}</bdi> »</h2>
        <p class="ui-dialog-subtitle"><code class="plugin-id" data-testid="plugin-dialog-id">{plugin.id}</code> · version {plugin.version} · par <bdi class="plugin-text" data-testid="plugin-dialog-author">{plugin.author}</bdi></p>
      </div>
    </div>
    <div class="ui-dialog-body">
      {#if mode === "code"}
        {#if code === null}
          <p class="ui-alert danger" role="alert">Le code n'a pas pu être relu : l'archive locale est endommagée. Réimportez le plugin.</p>
        {:else}
          <p class="ui-hint">
            Empreinte SHA-256 de l'archive : <code class="hash">{plugin.sha256}</code>. Ce code tourne dans un bac à sable
            sans réseau ; il ne voit que ce que ses permissions lui donnent.
          </p>
          <textarea class="code" readonly rows="18" spellcheck="false" aria-label={`Code source de ${plugin.name}`} data-testid="plugin-code" value={code}></textarea>
        {/if}
      {:else if mode === "permissions"}
        <p class="ui-hint">
          Retirer une permission relance le plugin sans elle : ses appels correspondants sont alors refusés. Une mise à jour
          qui en demande une nouvelle le met en pause jusqu'à votre accord.
        </p>
        {#if plugin.pending.length > 0}
          <div class="ui-alert warning pending" role="status" data-testid="plugin-pending">
            <span>
              En attente de votre accord :
              {plugin.pending.map((permission) => permissionInfo(permission).title).join(", ")}.
            </span>
            <button type="button" class="button-primary ui-compact" disabled={busy} data-testid="plugin-accept-pending" onclick={accept}>Accepter</button>
          </div>
        {/if}
        {#if plugin.permissions.length === 0}
          <p class="ui-empty">Ce plugin ne demande aucune permission.</p>
        {:else}
          <ul class="grants">
            {#each plugin.permissions as permission (permission)}
              {@const info = permissionInfo(permission)}
              <li class="grant" data-permission={permission}>
                <RcordSwitch
                  label={info.title}
                  hint={`${LEVEL_TEXT[info.level]} · ${info.detail}`}
                  checked={plugin.granted.includes(permission)}
                  disabled={busy || plugin.pending.includes(permission)}
                  testid={`plugin-grant-${permission}`}
                  onchange={(on) => grant(permission, on)}
                />
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <p class="ui-hint">
          Les 60 derniers appels du plugin depuis l'ouverture de rcord sur cet appareil : ce qu'il a affiché, enregistré ou
          tenté sans permission. Rien n'est envoyé au serveur.
        </p>
        {#if entries.length === 0}
          <p class="ui-empty" data-testid="plugin-journal-empty">Aucun appel enregistré pour l'instant.</p>
        {:else}
          <ol class="journal" data-testid="plugin-journal">
            {#each entries as entry, index (index)}
              <li class={`entry ${entry.outcome}`}>
                <span class="time num">{clock.format(entry.at)}</span>
                <code class="method">{entry.method}</code>
                <span class="outcome">{entry.outcome === "ok" ? "accepté" : entry.outcome === "refused" ? "refusé" : "arrêt"}</span>
                {#if entry.detail !== ""}
                  <span class="detail">{entry.detail}</span>
                {/if}
              </li>
            {/each}
          </ol>
        {/if}
      {/if}
      {#if error}
        <p class="ui-alert danger" role="alert">{error}</p>
      {/if}
    </div>
    <div class="ui-dialog-foot">
      {#if mode === "journal" && entries.length > 0}
        <button type="button" class="button-ghost" data-testid="plugin-journal-clear" onclick={clearJournal}>Effacer le journal</button>
      {/if}
      <button type="button" class="button-primary" bind:this={closeButton} disabled={busy} data-testid="plugin-dialog-close" onclick={onclose}>Fermer</button>
    </div>
  </div>
</div>

<style>
  .sheet .ui-dialog-title,
  .sheet .ui-dialog-subtitle {
    white-space: normal;
  }
  .plugin-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .plugin-id {
    font-family: var(--rcord-font-mono);
    overflow-wrap: anywhere;
  }
  .sheet {
    width: min(640px, 100%);
  }
  .hash {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    overflow-wrap: anywhere;
  }
  .code {
    box-sizing: border-box;
    width: 100%;
    max-height: min(60dvh, 480px);
    margin: 0;
    resize: vertical;
    padding: 8px 10px;
    overflow: auto;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    white-space: pre;
  }
  .code:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .pending {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--rcord-space-2);
  }
  .grants,
  .journal {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .journal {
    max-height: min(55dvh, 420px);
    overflow-y: auto;
  }
  .entry {
    display: grid;
    grid-template-columns: auto auto 1fr;
    gap: 2px 8px;
    padding: 4px 8px;
    border-left: 3px solid var(--rcord-border-subtle);
    font-size: var(--rcord-font-size-sm);
  }
  .entry.refused {
    border-left-color: var(--rcord-warning);
  }
  .entry.violation {
    border-left-color: var(--rcord-danger);
  }
  .time,
  .outcome {
    color: var(--rcord-text-muted);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .method {
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
  .detail {
    grid-column: 1 / -1;
    color: var(--rcord-text-strong);
    overflow-wrap: anywhere;
  }
</style>
