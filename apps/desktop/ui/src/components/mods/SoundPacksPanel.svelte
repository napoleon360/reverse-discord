<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { SOUND_LABELS } from "../../lib/audio/soundCatalog";
  import type { SoundId } from "../../lib/audio/soundManifest";
  import { previewGain } from "../../lib/audio/soundPrefs";
  import { formatBytes } from "../../lib/format";
  import { CEILING_DBTP, dbOf } from "../../lib/mods/limiter";
  import { blockedFor, forgetLocalInstall, marketRegistry } from "../../lib/mods/marketRegistry";
  import { PACKS_MAX, orderedPacks, shadowedSounds } from "../../lib/mods/packStack";
  import type { PackMeta, StackEntry } from "../../lib/mods/packStack";
  import {
    exportPack,
    loadPacks,
    movePack,
    packState,
    playWholePack,
    previewPackSound,
    removePack,
    setNormalize,
    togglePack,
  } from "../../lib/mods/soundPacks";
  import type { PackDraft, PlayStep } from "../../lib/mods/soundPacks";
  import { app } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = {
    safe: boolean;
    importing: boolean;
    onimport: (file: File) => void;
    onedit: (draft: PackDraft | null, packId: string) => void;
    onsounds?: () => void;
  };

  let { safe, importing, onimport, onedit, onsounds }: Props = $props();

  let openId = $state<string | null>(null);
  let confirmId = $state<string | null>(null);
  let busyId = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let playing = $state<{ packId: string; step: PlayStep | null } | null>(null);
  let stopRequested = false;

  const rows = $derived(orderedPacks($packState.stack, $packState.packs));
  const activeCount = $derived(rows.filter((row) => row.entry.enabled).length);

  onMount(() => {
    void loadPacks(true);
  });

  onDestroy(() => {
    stopRequested = true;
  });

  function soundLabel(id: string): string {
    return SOUND_LABELS[id as SoundId] ?? id;
  }

  function level(id: string): number {
    return previewGain($app.soundfx, id as SoundId);
  }

  async function act(packId: string, task: () => Promise<string | null | void>): Promise<void> {
    if (busyId !== null) {
      return;
    }
    busyId = packId;
    actionError = null;
    try {
      const outcome = await task();
      if (typeof outcome === "string") {
        actionError = outcome;
      }
    } catch {
      actionError = "L'opération a échoué : la base locale des packs est peut-être pleine ou bloquée par un autre onglet.";
    } finally {
      busyId = null;
    }
  }

  function toggle(pack: PackMeta, on: boolean): void {
    const block = blockedFor($marketRegistry, "soundpack", pack.id);
    if (on && block !== null) {
      actionError = `Ce pack a été révoqué par l'administration de l'instance et reste désactivé. Motif : ${block.reason}`;
      return;
    }
    void act(pack.id, () => togglePack(pack.id, on));
  }

  function pick(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file !== null) {
      onimport(file);
    }
  }

  async function playAll(pack: PackMeta, entry: StackEntry): Promise<void> {
    if (playing !== null) {
      stopRequested = true;
      return;
    }
    stopRequested = false;
    playing = { packId: pack.id, step: null };
    await playWholePack(
      pack.id,
      entry.normalize,
      level("chat.message"),
      (step) => {
        if (playing !== null) {
          playing = { packId: pack.id, step };
        }
      },
      () => stopRequested,
    );
    playing = null;
  }

  async function edit(pack: PackMeta): Promise<void> {
    const { draftFromPack } = await import("../../lib/mods/soundPacks");
    onedit(await draftFromPack(pack.id), pack.id);
  }

  function reduction(packId: string, soundId: string): string | null {
    const report = $packState.reports[soundId];
    if (report === undefined || report.packId !== packId) {
      return null;
    }
    const peak = dbOf(report.peakAfter).toFixed(1).replace(".", ",").replace("-", "−");
    return report.reductionDb > 0.05
      ? `limiteur −${report.reductionDb.toFixed(1).replace(".", ",")} dB, crête ${peak} dBTP`
      : `crête ${peak} dBTP`;
  }
</script>

<fieldset class="ui-section" id="settings-anchor-sound-packs" data-testid="sound-packs">
  <legend>Packs de sons</legend>
  <p class="ui-hint">
    Un pack remplace des sons de rcord sur cet appareil, pour ce compte seulement. Le premier pack actif de la liste qui définit un son
    l'emporte ; un son qu'aucun pack ne définit, ou qu'un pack ne parvient pas à lire, reste le son d'origine. Chaque
    son de pack passe par un limiteur plafonné à {String(CEILING_DBTP).replace("-", "−")} dBTP puis suit vos volumes
    (principal, catégorie, nuit).
  </p>
  <div class="ui-actions">
    <label class="button-primary file" class:disabled={importing}>
      {importing ? "Vérification…" : "Importer un pack .rcordmod"}
      <input type="file" accept=".rcordmod,application/zip" disabled={importing} data-testid="sound-pack-import" onchange={pick} />
    </label>
    {#if onsounds !== undefined}
      <button type="button" class="button-secondary" data-testid="sound-packs-native-settings" onclick={onsounds}>
        Régler les sons de rcord
      </button>
    {/if}
    <span class="ui-hint num" data-testid="sound-pack-count">
      {$packState.packs.length} pack{$packState.packs.length > 1 ? "s" : ""} sur {PACKS_MAX}, {activeCount} actif{activeCount > 1 ? "s" : ""}
    </span>
  </div>
  {#if safe}
    <p class="ui-alert warning" role="status" data-testid="sound-packs-safe">
      Mode sans échec : aucun pack n'est joué. Vous pouvez les réordonner, les exporter ou les supprimer, puis
      réactiver la personnalisation en haut de cette page.
    </p>
  {/if}
  {#if actionError}
    <p class="ui-alert danger" role="alert" data-testid="sound-packs-error">{actionError}</p>
  {/if}
  {#if !$packState.loaded}
    <p class="ui-hint" role="status">Chargement des packs…</p>
  {:else if $packState.error !== null}
    <p class="ui-alert danger" role="alert" data-testid="sound-packs-db-error">{$packState.error}</p>
  {:else if rows.length === 0}
    <p class="ui-empty" data-testid="sound-packs-empty">
      Aucun pack de sons installé. Importez un fichier .rcordmod ou créez le vôtre ci-dessous.
    </p>
  {:else}
    <ul class="packs" data-testid="sound-pack-list">
      {#each rows as { entry, pack }, index (pack.id)}
        {@const shadowed = shadowedSounds($packState.stack, $packState.packs, pack.id)}
        <li class="pack" data-testid="sound-pack-item" data-pack-name={pack.name} data-enabled={entry.enabled}>
          <div class="ui-row head">
            <RcordSwitch
              bare
              label={`Activer le pack ${pack.modId}`}
              bind:checked={() => entry.enabled, (on) => toggle(pack, on)}
              disabled={busyId !== null}
              testid="sound-pack-toggle"
            />
            <span class="grow">
              <bdi class="name" data-testid="sound-pack-name">{pack.name}</bdi>
              <span class="ui-hint num">
                v{pack.version} · par <bdi class="mod-text" data-testid="sound-pack-author">{pack.author}</bdi> · {pack.sounds.length} son{pack.sounds.length > 1 ? "s" : ""} · {formatBytes(pack.bytes)}
              </span>
              {#if blockedFor($marketRegistry, "soundpack", pack.id) !== null}
                <span class="ui-badge danger" data-testid="sound-pack-revoked">Révoqué par l'administration</span>
              {/if}
            </span>
            <button type="button" class="icon-text" aria-label={`Monter le pack ${pack.modId}`} disabled={index === 0 || busyId !== null} data-testid="sound-pack-up" onclick={() => void act(pack.id, () => movePack(pack.id, -1))}><Icon name="arrow-up" size={16} /></button>
            <button type="button" class="icon-text" aria-label={`Descendre le pack ${pack.modId}`} disabled={index === rows.length - 1 || busyId !== null} data-testid="sound-pack-down" onclick={() => void act(pack.id, () => movePack(pack.id, 1))}><Icon name="arrow-down" size={16} /></button>
            <button
              type="button"
              class="button-ghost ui-compact"
              aria-expanded={openId === pack.id}
              data-testid="sound-pack-preview"
              onclick={() => (openId = openId === pack.id ? null : pack.id)}
            >
              Aperçu
            </button>
          </div>
          {#if openId === pack.id}
            <div class="detail" data-testid="sound-pack-detail">
              {#if pack.description !== ""}
                <section class="about" aria-labelledby={`sound-pack-about-${pack.id}`}>
                  <h4 id={`sound-pack-about-${pack.id}`}>Description fournie par le mod</h4>
                  <p class="description" data-testid="sound-pack-description"><bdi>{pack.description}</bdi></p>
                </section>
              {/if}
              <RcordSwitch
                label="Égaliser le volume des sons"
                hint="Ramène chaque son vers −20 dBFS de sonie mesurée à l'import, pour qu'un pack ne crie pas plus fort que les sons d'origine."
                bind:checked={() => entry.normalize, (on) => void act(pack.id, () => setNormalize(pack.id, on))}
                disabled={busyId !== null}
                testid="sound-pack-normalize"
              />
              <ul class="sounds" aria-label={`Sons remplacés par le pack ${pack.modId}`}>
                {#each pack.sounds as sound (sound.id)}
                  {@const report = reduction(pack.id, sound.id)}
                  <li class="sound" data-sound={sound.id}>
                    <span class="grow">
                      <span class="label">{soundLabel(sound.id)}</span>
                      <span class="ui-hint num">
                        {sound.duration.toFixed(1).replace(".", ",")} s
                        {#if entry.normalize && Math.abs(sound.gainDb) >= 0.5}
                          · gain {sound.gainDb > 0 ? "+" : "−"}{Math.abs(sound.gainDb).toFixed(1).replace(".", ",")} dB
                        {/if}
                        {#if report !== null}
                          · <span data-testid="sound-pack-limiter">{report}</span>
                        {/if}
                      </span>
                      {#if shadowed.has(sound.id)}
                        <span class="badge" data-testid="sound-pack-shadowed">Masqué par « <bdi class="mod-text" data-testid="sound-pack-shadowed-by">{shadowed.get(sound.id)}</bdi> »</span>
                      {/if}
                    </span>
                    <button
                      type="button"
                      class="button-quiet ui-compact"
                      aria-label={`Écouter : ${soundLabel(sound.id)}, pack ${pack.modId}`}
                      data-testid={`sound-pack-listen-${sound.id}`}
                      onclick={() => void previewPackSound(pack.id, sound.id, entry.normalize ? sound.gainDb : 0, level(sound.id))}
                    >
                      <Icon name="volume" size={14} />
                      Écouter
                    </button>
                  </li>
                {/each}
              </ul>
              <div class="ui-actions">
                <button
                  type="button"
                  class="button-secondary"
                  data-testid="sound-pack-play-all"
                  disabled={playing !== null && playing.packId !== pack.id}
                  onclick={() => void playAll(pack, entry)}
                >
                  <Icon name={playing?.packId === pack.id ? "stop" : "play"} size={14} />
                  {playing?.packId === pack.id ? "Arrêter" : "Écouter tout le pack"}
                </button>
                {#if playing?.packId === pack.id && playing.step !== null}
                  <span class="ui-hint num" role="status" data-testid="sound-pack-play-step">
                    {playing.step.index + 1}/{playing.step.total} : {soundLabel(playing.step.soundId)}
                  </span>
                {/if}
              </div>
            </div>
          {/if}
          <div class="ui-actions row-actions">
            <button type="button" class="button-ghost ui-compact" data-testid="sound-pack-edit" disabled={busyId !== null} onclick={() => void act(pack.id, () => edit(pack))}>Modifier</button>
            <button type="button" class="button-ghost ui-compact" data-testid="sound-pack-export" disabled={busyId !== null} onclick={() => void act(pack.id, () => exportPack(pack.id))}>
              <Icon name="download" size={14} />
              Exporter
            </button>
            {#if confirmId === pack.id}
              <button type="button" class="button-danger ui-compact" data-testid="sound-pack-remove-confirm" disabled={busyId !== null} onclick={() => void act(pack.id, async () => { confirmId = null; await removePack(pack.id); forgetLocalInstall("soundpack", pack.id); })}>
                Confirmer la suppression
              </button>
              <button type="button" class="button-ghost ui-compact" onclick={() => (confirmId = null)}>Annuler</button>
            {:else}
              <button type="button" class="button-ghost ui-compact danger" data-testid="sound-pack-remove" onclick={() => (confirmId = pack.id)}>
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
  .packs,
  .sounds {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .pack {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .pack[data-enabled="false"] .name {
    color: var(--rcord-text-muted);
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
  .name,
  .label {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-actions {
    justify-content: flex-end;
  }
  .row-actions button,
  .detail button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .icon-text {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-sm);
    background-color: transparent;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .icon-text:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .icon-text:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: default;
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--rcord-space-2);
    padding: var(--rcord-space-2) var(--rcord-space-3);
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .about h4 {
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
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-normal);
    overflow-wrap: anywhere;
  }
  .grow .ui-badge {
    align-self: flex-start;
  }
  .sound {
    display: flex;
    align-items: center;
    gap: var(--rcord-space-2);
    min-width: 0;
  }
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .badge {
    align-self: flex-start;
    padding: 1px 6px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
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
