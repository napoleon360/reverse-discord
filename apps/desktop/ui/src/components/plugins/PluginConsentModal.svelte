<script lang="ts">
  import { onMount, tick } from "svelte";
  import { focusTrap } from "../../lib/a11y";
  import { formatBytes } from "../../lib/format";
  import type { VerifiedMod } from "../../lib/mods/modFormat";
  import { LEVEL_TEXT, permissionInfo, unusualName } from "../../lib/plugins/permissions";
  import Icon from "../Icon.svelte";

  type Mode = "install" | "update" | "consent";

  type Props = {
    mod: VerifiedMod;
    mode: Mode;
    added: readonly string[];
    homonym: string | null;
    unverified?: boolean;
    busy: boolean;
    error: string | null;
    onconfirm: () => void;
    oncancel: () => void;
  };

  let { mod, mode, added, homonym, unverified = false, busy, error, onconfirm, oncancel }: Props = $props();

  let cancelButton = $state<HTMLButtonElement | null>(null);
  let showCode = $state(false);

  const lines = $derived(mod.code === null ? 0 : mod.code.split("\n").length);
  const titleLead = $derived(mode === "install" ? "Installer le plugin" : mode === "update" ? "Mettre à jour" : "Nouvelles permissions pour");
  const titleTail = $derived(mode === "consent" ? "" : " ?");
  const confirmLabel = $derived(mode === "install" ? "Installer et activer" : mode === "update" ? "Mettre à jour" : "Accepter et réactiver");

  onMount(() => {
    void tick().then(() => cancelButton?.focus());
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !busy) {
      event.preventDefault();
      event.stopImmediatePropagation();
      oncancel();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="ui-overlay" data-rcord-protected="plugin-consent">
  <button type="button" class="ui-backdrop" aria-label="Annuler" tabindex="-1" onclick={() => !busy && oncancel()}></button>
  <div
    class="ui-dialog consent"
    role="dialog"
    aria-modal="true"
    aria-labelledby="plugin-consent-title"
    aria-describedby="plugin-consent-summary"
    data-testid="plugin-consent"
    data-mode={mode}
    use:focusTrap
  >
    <div class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="shield" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="plugin-consent-title">{titleLead} « <bdi class="plugin-text" data-testid="plugin-consent-name">{mod.manifest.name}</bdi> »{titleTail}</h2>
        <p class="ui-dialog-subtitle" id="plugin-consent-summary">
          Plugin JavaScript · version {mod.manifest.version} · par <bdi class="plugin-text" data-testid="plugin-consent-author">{mod.manifest.author}</bdi>
        </p>
      </div>
    </div>
    <div class="ui-dialog-body">
      {#if homonym !== null}
        <p class="ui-alert warning" role="note" data-testid="plugin-consent-homonym">
          <Icon name="alert" size={16} />
          <span>
            Un autre plugin installé porte déjà ce nom, ou un nom qui s'y confond à l'écran, sous l'identifiant <code class="plugin-id">{homonym}</code>. Ce fichier n'est pas
            une mise à jour de cet autre plugin : vérifiez son identifiant ci-dessous avant de continuer.
          </span>
        </p>
      {:else if unusualName(mod.manifest)}
        <p class="ui-alert warning" role="note" data-testid="plugin-consent-unusual">
          <Icon name="alert" size={16} />
          <span>
            Ce nom contient des signes peu courants, que l'on peut prendre pour d'autres. Fiez-vous à l'identifiant ci-dessous plutôt qu'au nom.
          </span>
        </p>
      {/if}
      {#if unverified}
        <p class="ui-alert warning" role="note" data-testid="plugin-consent-unverified">
          <Icon name="alert" size={16} />
          <span>rcord n'a pas pu demander à l'instance si ce plugin est révoqué : il ne démarrera qu'après cette vérification.</span>
        </p>
      {/if}
      {#if mod.manifest.description !== ""}
        <section class="about" aria-labelledby="plugin-consent-about">
          <h3 id="plugin-consent-about">Description fournie par le plugin</h3>
          <p class="description" data-testid="plugin-consent-description"><bdi>{mod.manifest.description}</bdi></p>
        </section>
      {/if}
      <p class="ui-alert warning level" role="note">
        <Icon name="shield-check" size={16} />
        <span>
          <strong>{LEVEL_TEXT.code}.</strong> Ce plugin exécute du code dans un bac à sable sans réseau, sans accès à vos messages,
          clés, mots de passe ou sessions. rcord l'arrête s'il bloque plus de 2 secondes, plante deux fois de suite ou abuse
          des appels.
        </span>
      </p>
      <section class="permissions" aria-labelledby="plugin-consent-permissions">
        <h3 id="plugin-consent-permissions">Permissions demandées</h3>
        {#if mod.manifest.permissions.length === 0}
          <p class="ui-hint" data-testid="plugin-consent-none">Aucune : le plugin tourne isolé et ne peut rien afficher ni modifier.</p>
        {:else}
          <ul class="permission-list">
            {#each mod.manifest.permissions as permission (permission)}
              {@const info = permissionInfo(permission)}
              <li class="permission" class:added={added.includes(permission)} data-testid="plugin-consent-permission" data-permission={permission}>
                <span class="permission-head">
                  <strong>{info.title}</strong>
                  <span class={`ui-badge ${info.level === "code" ? "warning" : "success"}`}>{LEVEL_TEXT[info.level]}</span>
                  {#if added.includes(permission)}
                    <span class="ui-badge accent" data-testid="plugin-consent-added">Nouvelle</span>
                  {/if}
                </span>
                <span class="permission-detail">{info.detail}</span>
                <code class="permission-id">{permission}</code>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <dl class="facts">
        <div>
          <dt>Identifiant</dt>
          <dd><code class="plugin-id" data-testid="plugin-consent-id">{mod.manifest.id}</code></dd>
        </div>
        <div>
          <dt>Taille</dt>
          <dd class="num">{formatBytes(mod.bytes)} · script de {lines} ligne{lines > 1 ? "s" : ""}</dd>
        </div>
        <div>
          <dt>Empreinte SHA-256</dt>
          <dd class="hash" data-testid="plugin-consent-hash">{mod.sha256}</dd>
        </div>
      </dl>
      <button type="button" class="button-secondary inspect" aria-expanded={showCode} aria-controls="plugin-consent-code" data-testid="plugin-consent-inspect" onclick={() => (showCode = !showCode)}>
        <Icon name="eye" size={14} />
        {showCode ? "Masquer le code source" : "Inspecter le code source"}
      </button>
      {#if showCode}
        <textarea class="code" id="plugin-consent-code" readonly rows="12" spellcheck="false" aria-label={`Code source du plugin ${mod.manifest.id}`} data-testid="plugin-consent-code" value={mod.code ?? ""}></textarea>
      {/if}
      {#if error}
        <p class="ui-alert danger" role="alert" data-testid="plugin-consent-error">{error}</p>
      {/if}
    </div>
    <div class="ui-dialog-foot">
      <button type="button" class="button-quiet" bind:this={cancelButton} disabled={busy} data-testid="plugin-consent-cancel" onclick={oncancel}>
        {mode === "consent" ? "Laisser en pause" : "Annuler"}
      </button>
      <button type="button" class="button-primary" data-testid="plugin-consent-confirm" disabled={busy} onclick={onconfirm}>
        {busy ? "Enregistrement…" : confirmLabel}
      </button>
    </div>
  </div>
</div>

<style>
  .consent {
    width: min(560px, 100%);
  }
  .consent .ui-dialog-title,
  .consent .ui-dialog-subtitle {
    white-space: normal;
  }
  .plugin-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .description {
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .level {
    display: flex;
    gap: var(--rcord-space-2);
    align-items: flex-start;
  }
  .permissions {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .permission-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-border-subtle);
    list-style: none;
  }
  .permission {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 10px;
    background-color: var(--rcord-surface-inset);
  }
  .permission.added {
    box-shadow: inset 3px 0 0 var(--rcord-accent);
  }
  .permission-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
  }
  .permission-detail {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .permission-id {
    color: var(--rcord-text-muted);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
  .facts {
    display: grid;
    gap: 1px;
    margin: 0;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-border-subtle);
  }
  .facts div {
    display: grid;
    grid-template-columns: minmax(110px, 0.4fr) 1fr;
    gap: var(--rcord-space-3);
    padding: 6px 10px;
    background-color: var(--rcord-surface-inset);
  }
  dt {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  dd {
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .hash {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
  .plugin-id {
    font-family: var(--rcord-font-mono);
    overflow-wrap: anywhere;
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .inspect {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 6px;
  }
  .code {
    box-sizing: border-box;
    width: 100%;
    max-height: 240px;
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
</style>
