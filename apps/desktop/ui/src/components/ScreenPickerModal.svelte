<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { scrollFocus } from "../lib/scrollFocus";
  import {
    PICKER_FPS,
    PICKER_RESOLUTIONS,
    PICKER_TABS,
    fpsLabel,
    initialTab,
    keptSelection,
    pickerCards,
    sameSource,
  } from "../lib/screenPicker";
  import { SHARE_PROFILES, assembleShareProfile, pickerDefaults } from "../lib/shareProfile";
  import { presetVerdict, probeEncoders } from "../lib/sharePresets";
  import type { PresetLimits, PresetVerdict } from "../lib/sharePresets";
  import type { ShareProfile } from "../lib/sharePresets";
  import { SIMULCAST_SEND } from "../lib/videoCodecs";
  import type { CaptureSources, PickerFps, PickerResolution, PickerTab, SourceRef } from "../lib/screenPicker";
  import { MINIMAL_RETRY_TEXT, WINDOWS_AUDIO_TIPS, isAudioFailure } from "../lib/shareAudio";
  import type { ShareSurface } from "../lib/shareAudio";
  import { app, rtc } from "../lib/store";
  import { holdShareFailures, startNativeScreenShare, startScreenShare, takeShareFailure } from "../lib/lateActions";
  import Icon from "./Icon.svelte";

  type Props = { mode: "native" | "web"; onclose: () => void };

  let { mode, onclose }: Props = $props();

  const defaults = pickerDefaults($app.shareProfile);

  let resolution = $state<PickerResolution>(defaults.resolution);
  let fps = $state<PickerFps>(defaults.fps);
  let audio = $state($app.audio.shareAudio);
  let tab = $state<PickerTab>("applications");
  let sources = $state<CaptureSources>({ screens: [], windows: [] });
  let selection = $state<SourceRef | null>(null);
  let loading = $state(false);
  let failure = $state<string | null>(null);
  let failureKind = $state<string | null>(null);
  let retrying = $state<string | null>(null);
  let starting = $state(false);
  let primaryButton = $state<HTMLButtonElement | null>(null);
  let smooth = $state<Partial<Record<ShareProfile, boolean>>>({});

  const native = $derived(mode === "native");
  const cards = $derived(pickerCards(sources, tab));
  const choice = $derived(assembleShareProfile(resolution, fps, audio));
  const counts = $derived({ applications: sources.windows.length, screens: sources.screens.length });
  const sourceSize = $derived.by((): { width: number; height: number } | null => {
    if (!native) {
      const ratio = typeof window === "undefined" ? 1 : window.devicePixelRatio || 1;
      return typeof screen === "undefined" ? null : { width: Math.round(screen.width * ratio), height: Math.round(screen.height * ratio) };
    }
    if (selection === null) {
      return null;
    }
    const picked = selection;
    const found = picked.kind === "screen" ? sources.screens.find((entry) => entry.id === picked.id) : sources.windows.find((entry) => entry.id === picked.id);
    return found === undefined ? null : { width: found.width, height: found.height };
  });
  const limits = $derived<PresetLimits>({
    sourceWidth: sourceSize?.width ?? null,
    sourceHeight: sourceSize?.height ?? null,
    smooth,
    uplinkKbps: rtc?.measuredUplinkKbps() ?? null,
  });
  const verdictOf = (entry: PickerResolution, rate: PickerFps): PresetVerdict =>
    presetVerdict(assembleShareProfile(entry, rate, audio).profile, limits);
  const blocked = $derived(
    PICKER_RESOLUTIONS.flatMap((entry) => PICKER_FPS.map((rate) => ({ entry, rate, verdict: verdictOf(entry, rate) }))).find(
      (option) => !option.verdict.allowed,
    ) ?? null,
  );
  const canStart = $derived(!starting && (!native || selection !== null) && verdictOf(resolution, fps).allowed);

  function resolutionAllowed(entry: PickerResolution): boolean {
    return PICKER_FPS.some((rate) => verdictOf(entry, rate).allowed);
  }

  function resolutionLabel(entry: PickerResolution): string {
    return entry === "2160p" ? "4K" : entry;
  }

  function blockedReason(entry: PickerResolution, rate: PickerFps | null): string | undefined {
    const verdicts = rate === null ? PICKER_FPS.map((candidate) => verdictOf(entry, candidate)) : [verdictOf(entry, rate)];
    if (verdicts.some((verdict) => verdict.allowed)) {
      return undefined;
    }
    const first = verdicts[0];
    return first.allowed ? undefined : first.reason;
  }

  $effect(() => {
    if (verdictOf(resolution, fps).allowed) {
      return;
    }
    if (verdictOf(resolution, 30).allowed) {
      fps = 30;
      return;
    }
    const fallback = [...PICKER_RESOLUTIONS].reverse().find((entry) => verdictOf(entry, fps).allowed || verdictOf(entry, 30).allowed);
    if (fallback !== undefined) {
      resolution = fallback;
      fps = verdictOf(fallback, fps).allowed ? fps : 30;
    }
  });

  async function refresh(first: boolean): Promise<void> {
    if (!native || loading) {
      return;
    }
    loading = true;
    failure = null;
    try {
      const module = await import("../lib/desktopCapture");
      const listed = await module.listCaptureSources();
      sources = listed;
      if (first) {
        tab = initialTab(listed);
      }
      selection = keptSelection(listed, tab, selection);
    } catch (error) {
      failure = error instanceof Error ? error.message : String(error);
    } finally {
      loading = false;
    }
  }

  function pickTab(next: PickerTab): void {
    tab = next;
    if (selection === null || (selection.kind === "screen") !== (next === "screens")) {
      selection = keptSelection(sources, next, null);
    }
  }

  function pick(source: SourceRef): void {
    selection = source;
  }

  function settle(started: boolean): void {
    starting = false;
    retrying = null;
    if (started) {
      onclose();
      return;
    }
    const held = takeShareFailure();
    failure = held?.text ?? "Le partage n'a pas pu démarrer.";
    failureKind = held?.kind ?? null;
  }

  async function browserShare(surface: ShareSurface, withAudio: boolean, remember: boolean): Promise<void> {
    if (starting) {
      return;
    }
    starting = true;
    failure = null;
    failureKind = null;
    const started = await startScreenShare(choice.profile, {
      fps: choice.fps,
      audio: withAudio,
      surface,
      remember,
      onRetry: () => {
        retrying = MINIMAL_RETRY_TEXT;
      },
    });
    settle(started);
  }

  async function goLive(): Promise<void> {
    if (!canStart) {
      return;
    }
    if (!native || selection === null) {
      await browserShare("any", choice.audio, true);
      return;
    }
    starting = true;
    failure = null;
    failureKind = null;
    settle(await startNativeScreenShare(choice, selection));
  }

  function systemPicker(): Promise<void> {
    return browserShare("any", choice.audio, true);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      onclose();
    }
  }

  onMount(() => {
    const release = holdShareFailures();
    void refresh(true);
    void probeEncoders(SHARE_PROFILES, SIMULCAST_SEND).then((verdicts) => {
      smooth = verdicts;
    });
    return release;
  });
</script>

{#snippet shareFailure()}
  {#if failure}
    <div class="ui-alert danger alert" role="alert" data-testid="screen-picker-error" data-kind={failureKind ?? "other"}>
      <p>{failure}</p>
      {#if isAudioFailure(failureKind)}
        <div class="remedies">
          <button type="button" class="button-quiet" disabled={starting} data-testid="screen-picker-retry-window" onclick={() => void browserShare("window", true, false)}>
            Réessayer avec une fenêtre
          </button>
          {#if !native}
            <button type="button" class="button-quiet" disabled={starting} data-testid="screen-picker-retry-tab" onclick={() => void browserShare("browser", true, false)}>
              Réessayer avec un onglet
            </button>
          {/if}
          {#if failureKind === "audio"}
            <button type="button" class="button-quiet" disabled={starting} data-testid="screen-picker-retry-screen" onclick={() => void browserShare("monitor", true, false)}>
              Réessayer avec tout l'écran
            </button>
          {/if}
          <button type="button" class="button-quiet" disabled={starting} data-testid="screen-picker-retry-silent" onclick={() => void browserShare("any", false, false)}>
            Passer en direct sans le son
          </button>
        </div>
        {#if failureKind === "audio_blocked"}
          <details class="tips" data-testid="screen-picker-windows-tips">
            <summary>Pistes sous Windows</summary>
            <ul>
              {#each WINDOWS_AUDIO_TIPS as tip (tip)}
                <li>{tip}</li>
              {/each}
            </ul>
          </details>
        {/if}
      {/if}
    </div>
  {/if}
{/snippet}

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Fermer le partage d'écran" onclick={onclose}></button>
  <div
    class="ui-dialog picker"
    class:native
    role="dialog"
    aria-modal="true"
    aria-labelledby="screen-picker-title"
    data-testid="screen-picker"
    data-mode={mode}
    use:focusTrap={{ initial: () => primaryButton }}
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="screen-share" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="screen-picker-title">Partage d'écran</h2>
        <p class="ui-dialog-subtitle">
          {native ? "Choisissez une application ou un écran à diffuser" : "Réglez la qualité, puis choisissez quoi partager"}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" data-testid="screen-picker-close" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if native}
      <div class="bar">
        <div class="ui-tabs tabs" role="tablist" aria-label="Sources de partage">
          {#each PICKER_TABS as entry (entry.id)}
            <button
              type="button"
              class="ui-tab"
              role="tab"
              aria-selected={tab === entry.id}
              data-testid={`screen-picker-tab-${entry.id}`}
              onclick={() => pickTab(entry.id)}
            >
              <Icon name={entry.id === "screens" ? "screen" : "layout"} size={15} />
              {entry.label}
              <span class="count">{counts[entry.id]}</span>
            </button>
          {/each}
        </div>
        <button
          type="button"
          class="button-quiet refresh"
          disabled={loading}
          data-testid="screen-picker-refresh"
          onclick={() => void refresh(false)}
        >
          <Icon name="refresh" size={15} />
          Actualiser les aperçus
        </button>
      </div>
      <div class="grid" role="listbox" aria-label={tab === "screens" ? "Écrans" : "Applications"} aria-busy={loading} data-testid="screen-picker-grid">
        {#each cards as card (`${card.kind}:${card.id}`)}
          {@const chosen = sameSource(selection, { kind: card.kind, id: card.id })}
          <button
            type="button"
            class="card"
            class:chosen
            role="option"
            aria-selected={chosen}
            data-testid="screen-picker-card"
            data-source-kind={card.kind}
            data-source-id={card.id}
            onclick={() => pick({ kind: card.kind, id: card.id })}
            ondblclick={() => {
              pick({ kind: card.kind, id: card.id });
              void goLive();
            }}
          >
            <span class="thumb">
              {#if card.thumbnail}
                <img src={card.thumbnail} alt="" draggable="false" />
              {:else}
                <Icon name={card.kind === "screen" ? "screen" : "layout"} size={32} />
              {/if}
            </span>
            <span class="title" title={card.title}>{card.title}</span>
            <span class="detail">{card.detail}</span>
          </button>
        {:else}
          <p class="ui-empty empty">
            {loading
              ? "Recherche des sources…"
              : tab === "screens"
                ? "Aucun écran détecté."
                : "Aucune application à partager pour l'instant."}
          </p>
        {/each}
      </div>
      {#if audio}
        <p class="native-note" data-testid="screen-picker-audio-hint">
          Son partagé : celui de l'application choisie, ou pour un écran tout le son de l'ordinateur sauf rcord. Avec le
          sélecteur système, le son dépend de WebView2 : choisissez l'écran entier si la case du son n'apparaît pas pour
          une fenêtre.
        </p>
      {/if}
    {:else}
      <div class="ui-dialog-body web" use:scrollFocus={"Explications du partage d'écran"}>
        <p>
          Après « Passer en direct », votre navigateur vous demandera quel onglet, quelle fenêtre ou quel écran
          partager.
        </p>
        {#if audio}
          <p class="hint" data-testid="screen-picker-audio-hint">
            Pour partager le son, cochez la case audio du sélecteur. Le son d'une fenêtre ou d'un écran n'est gardé que
            si votre navigateur sait en retirer celui de l'appel. Si la capture du son échoue pour une source,
            essayez-en une autre : une fenêtre, un onglet ou l'écran entier.
          </p>
        {/if}
        {@render shareFailure()}
      </div>
    {/if}

    {#if retrying}
      <p class="ui-alert alert" role="status" data-testid="screen-picker-retry">{retrying}</p>
    {/if}

    {#if native}
      {@render shareFailure()}
    {/if}

    {#if blocked !== null && !blocked.verdict.allowed}
      <p class="limits" data-testid="screen-picker-limits">
        {resolutionLabel(blocked.entry)} à {blocked.rate} i/s indisponible : {blocked.verdict.reason}
      </p>
    {/if}

    <footer class="ui-dialog-foot settings">
      <div class="group" role="radiogroup" aria-label="Résolution">
        <span class="label">Résolution</span>
        <div class="segments">
          {#each PICKER_RESOLUTIONS as entry (entry)}
            <button
              type="button"
              role="radio"
              aria-checked={resolution === entry}
              disabled={!resolutionAllowed(entry)}
              title={blockedReason(entry, null)}
              data-testid={`screen-picker-resolution-${entry}`}
              onclick={() => (resolution = entry)}
            >
              {resolutionLabel(entry)}
            </button>
          {/each}
        </div>
      </div>
      <div class="group" role="radiogroup" aria-label="Fluidité">
        <span class="label">Fluidité</span>
        <div class="segments">
          {#each PICKER_FPS as entry (entry)}
            <button
              type="button"
              role="radio"
              aria-checked={fps === entry}
              disabled={!verdictOf(resolution, entry).allowed}
              title={blockedReason(resolution, entry)}
              data-testid={`screen-picker-fps-${entry}`}
              onclick={() => (fps = entry)}
            >
              {fpsLabel(entry)}
            </button>
          {/each}
        </div>
      </div>
      <label class="switch">
        <input type="checkbox" role="switch" bind:checked={audio} data-testid="screen-picker-audio" />
        <span>Partager l'audio</span>
      </label>
      <span class="spacer"></span>
      {#if native}
        <button
          type="button"
          class="button-quiet"
          disabled={starting}
          data-testid="screen-picker-system"
          onclick={() => void systemPicker()}
        >
          Utiliser le sélecteur système
        </button>
      {/if}
      <button
        type="button"
        class="button-primary"
        disabled={!canStart}
        data-testid="screen-picker-go-live"
        bind:this={primaryButton}
        onclick={() => void goLive()}
      >
        <Icon name="radio" size={16} />
        {starting ? "Démarrage…" : "Passer en direct"}
      </button>
    </footer>
  </div>
</div>

<style>
  .picker {
    width: min(560px, 100%);
  }
  .picker.native {
    width: min(920px, 100%);
    height: min(720px, 100%);
  }
  .bar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-right: 14px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .tabs {
    border-bottom: 0;
  }
  .count {
    min-width: 1.25rem;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-selected);
    color: var(--text-muted);
    font-size: 0.6875rem;
    line-height: 1.25rem;
  }
  .refresh {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .grid {
    display: grid;
    flex: 1;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    grid-auto-rows: min-content;
    align-content: start;
    gap: 14px;
    min-height: 0;
    padding: 16px 18px;
    overflow-y: auto;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding: 8px;
    border: 2px solid transparent;
    border-radius: var(--radius-lg);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  .card:hover {
    background-color: var(--bg-selected);
  }
  .card.chosen {
    border-color: var(--accent);
    background-color: var(--bg-accent-soft);
  }
  .thumb {
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .title {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .detail {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .empty {
    grid-column: 1 / -1;
  }
  .web > p {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.875rem;
    line-height: 1.5;
  }
  .alert {
    flex-direction: column;
    align-items: stretch;
    margin: 0 18px 12px;
  }
  .web .alert {
    margin: 0;
  }
  .alert p {
    margin: 0;
  }
  .remedies {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }
  .tips {
    margin-top: 8px;
    font-size: 0.8125rem;
    line-height: 1.45;
  }
  .tips summary {
    width: fit-content;
    border-radius: var(--radius-sm);
    font-weight: 600;
    cursor: pointer;
  }
  .tips ul {
    margin: 6px 0 0;
    padding-left: 18px;
  }
  .tips li + li {
    margin-top: 4px;
  }
  .native-note {
    flex: none;
    margin: 0;
    padding: 0 18px 10px;
    color: var(--text-muted);
    font-size: 0.8125rem;
    line-height: 1.45;
  }
  .web .hint {
    margin-top: 8px;
    font-size: 0.8125rem;
  }
  .settings {
    justify-content: flex-start;
    gap: 14px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .label {
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .segments {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-md);
    background-color: var(--bg-hover);
  }
  .segments button {
    padding: 5px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
  }
  .segments button[aria-checked="true"] {
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  .segments button:disabled {
    color: var(--text-faint, var(--text-muted));
    cursor: not-allowed;
    opacity: 0.55;
  }
  .segments button:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .limits {
    margin: 0;
    padding: 0 16px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .switch {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    align-self: flex-end;
    padding-bottom: 4px;
    color: var(--text-normal);
    font-size: 0.875rem;
    font-weight: 500;
    cursor: pointer;
  }
  .switch input {
    position: relative;
    flex: none;
    width: 2.5rem;
    height: 1.375rem;
    margin: 0;
    border-radius: var(--radius-pill);
    background-color: var(--bg-selected-strong);
    appearance: none;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .switch input::after {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 1rem;
    height: 1rem;
    border-radius: 50%;
    background-color: var(--text-strong);
    content: "";
    transition: transform var(--transition);
  }
  .switch input:checked {
    background-color: var(--emerald);
  }
  .switch input:checked::after {
    transform: translateX(1.125rem);
  }
  .spacer {
    flex: 1;
  }
  .settings .button-primary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-end;
  }
  .settings .button-quiet {
    align-self: flex-end;
  }
  @media (max-width: 767px) {
    .bar {
      flex-direction: column;
      align-items: stretch;
      padding: 0 0 8px;
    }
    .refresh {
      margin: 0 14px;
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    }
  }
</style>
