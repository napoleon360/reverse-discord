<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { SOUND_LABELS } from "../../lib/audio/soundCatalog";
  import type { SoundId } from "../../lib/audio/soundManifest";
  import { focusTrap } from "../../lib/a11y";
  import { formatBytes } from "../../lib/format";
  import { shownKeys } from "../../lib/modKeys";
  import type { VerifiedMod } from "../../lib/mods/modFormat";
  import type { SoundAnalysis } from "../../lib/mods/soundPacks";
  import { unusualName } from "../../lib/plugins/permissions";
  import Icon from "../Icon.svelte";

  type Props = {
    mod: VerifiedMod;
    analysis: Map<string, SoundAnalysis>;
    replacing: string | null;
    unverified?: boolean;
    busy: boolean;
    error: string | null;
    onconfirm: () => void;
    oncancel: () => void;
  };

  let { mod, analysis, replacing, unverified = false, busy, error, onconfirm, oncancel }: Props = $props();

  let cancelButton = $state<HTMLButtonElement | null>(null);
  let previewUrl = $state<string | null>(null);

  const theme = $derived(mod.manifest.class === "theme");
  const kind = $derived(theme ? "Thème" : "Pack de sons");
  const shortHash = $derived(`${mod.sha256.slice(0, 16)}…${mod.sha256.slice(-8)}`);
  const sounds = $derived(
    mod.sounds.map((sound) => ({
      id: sound.id,
      label: SOUND_LABELS[sound.id as SoundId] ?? sound.id,
      seconds: (analysis.get(sound.path)?.duration ?? sound.duration).toFixed(1).replace(".", ","),
    })),
  );

  onMount(() => {
    if (mod.preview !== null) {
      previewUrl = URL.createObjectURL(new Blob([mod.preview.bytes as Uint8Array<ArrayBuffer>], { type: mod.preview.type }));
    }
    void tick().then(() => cancelButton?.focus());
  });

  onDestroy(() => {
    if (previewUrl !== null) {
      URL.revokeObjectURL(previewUrl);
    }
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

<div class="ui-overlay" data-rcord-protected="mod-consent">
  <button type="button" class="ui-backdrop" aria-label="Annuler l'installation" tabindex="-1" onclick={() => !busy && oncancel()}></button>
  <div
    class="ui-dialog consent"
    role="dialog"
    aria-modal="true"
    aria-labelledby="mod-consent-title"
    aria-describedby="mod-consent-summary"
    data-testid="mod-consent"
    data-mod-class={mod.manifest.class}
    use:focusTrap
  >
    <div class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name={theme ? "layout" : "volume"} size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="mod-consent-title">Installer « <bdi class="mod-text" data-testid="mod-consent-name">{mod.manifest.name}</bdi> » ?</h2>
        <p class="ui-dialog-subtitle" id="mod-consent-summary">
          {kind} · version {mod.manifest.version} · par <bdi class="mod-text" data-testid="mod-consent-author">{mod.manifest.author}</bdi>
        </p>
      </div>
    </div>
    <div class="ui-dialog-body">
      {#if mod.manifest.description !== ""}
        <section class="about" aria-labelledby="mod-consent-about">
          <h3 id="mod-consent-about">Description fournie par le mod</h3>
          <p class="description" data-testid="mod-consent-description"><bdi>{mod.manifest.description}</bdi></p>
        </section>
      {/if}
      {#if previewUrl !== null}
        <img class="preview" src={previewUrl} alt="Aperçu fourni avec le thème" />
      {/if}
      <dl class="facts">
        <div>
          <dt>Contenu</dt>
          <dd data-testid="mod-consent-content">
            {theme
              ? `${mod.styles.length} feuille${mod.styles.length > 1 ? "s" : ""} CSS vérifiée${mod.styles.length > 1 ? "s" : ""}`
              : `${mod.sounds.length} son${mod.sounds.length > 1 ? "s" : ""} remplacé${mod.sounds.length > 1 ? "s" : ""}`}
          </dd>
        </div>
        <div>
          <dt>Permissions</dt>
          <dd>Aucune : ce mod est déclaratif et n'exécute aucun code.</dd>
        </div>
        <div>
          <dt>Taille</dt>
          <dd class="num">{formatBytes(mod.bytes)} ({formatBytes(mod.unpacked)} décompressés)</dd>
        </div>
        <div>
          <dt>Empreinte SHA-256</dt>
          <dd class="hash" title={mod.sha256} data-testid="mod-consent-hash">{shortHash}</dd>
        </div>
      </dl>
      {#if !theme}
        <ul class="sounds" aria-label="Sons remplacés">
          {#each sounds as sound (sound.id)}
            <li><span class="label">{sound.label}</span><span class="num">{sound.seconds} s</span></li>
          {/each}
        </ul>
      {/if}
      {#if unusualName(mod.manifest)}
        <p class="ui-alert warning" role="note" data-testid="mod-consent-unusual">
          <Icon name="alert" size={16} />
          <span>
            Ce nom contient des signes peu courants, que l'on peut prendre pour d'autres. Vérifiez d'où vient ce fichier avant de l'installer.
          </span>
        </p>
      {/if}
      {#if unverified}
        <p class="ui-alert warning" role="note" data-testid="mod-consent-unverified">
          <span>rcord n'a pas pu demander à l'instance si ce mod est révoqué. Il le vérifiera dès que possible et désactivera le mod s'il l'est.</span>
        </p>
      {/if}
      {#if replacing !== null}
        <p class="ui-alert warning" role="status" data-testid="mod-consent-replace">
          <span>Ce mod remplace « <bdi class="mod-text" data-testid="mod-consent-replaced">{replacing}</bdi> », déjà installé avec le même identifiant.</span>
        </p>
      {/if}
      <p class="ui-hint">
        Un mod change l'apparence ou les sons de rcord pour ce compte, sur cet appareil seulement. Il ne peut ni masquer ni recouvrir
        les zones protégées (connexion, sudo, passkeys, code QR, conversations secrètes). En cas de problème :
        {shownKeys("Ctrl+Maj+F12")} ou l'adresse ?safemode=1.
      </p>
      {#if error}
        <p class="ui-alert danger" role="alert" data-testid="mod-consent-error">{error}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" bind:this={cancelButton} disabled={busy} onclick={oncancel}>Annuler</button>
      <button type="button" class="button-primary" data-testid="mod-consent-confirm" disabled={busy} onclick={onconfirm}>
        {busy ? "Installation…" : "Installer"}
      </button>
    </footer>
  </div>
</div>

<style>
  .consent {
    width: min(480px, 100%);
  }
  .consent .ui-dialog-title,
  .consent .ui-dialog-subtitle {
    white-space: normal;
  }
  .mod-text {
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
  .about h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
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
  .preview {
    display: block;
    max-width: 100%;
    max-height: 180px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    object-fit: contain;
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
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .sounds {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 160px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .sounds li {
    display: flex;
    justify-content: space-between;
    gap: var(--rcord-space-2);
    min-width: 0;
    padding: 4px 2px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
  }
  .sounds .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
