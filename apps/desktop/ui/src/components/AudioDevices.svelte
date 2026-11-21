<script lang="ts">
  import { onMount } from "svelte";
  import { AUDIO_VOLUME_MAX, chosenProfile } from "../lib/audioPrefs";
  import type { InputProfile } from "../lib/audioPrefs";
  import {
    app,
    chooseAudioInput,
    chooseAudioOutput,
    outputSelectable,
    refreshAudioDevices,
    setAudioPrefs,
  } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Variant = "input" | "output" | "settings";

  type Props = { variant?: Variant; onsettings?: () => void };

  const PROFILE_LABELS: ReadonlyArray<{ id: InputProfile; label: string }> = [
    { id: "isolation", label: "Isolement de la voix" },
    { id: "studio", label: "Studio" },
    { id: "custom", label: "Personnalisés" },
  ];

  let { variant = "settings", onsettings }: Props = $props();

  const showInput = $derived(variant !== "output");
  const showOutput = $derived(variant !== "input");
  const profile = $derived(chosenProfile($app.audio, $app.settings.ui));
  const canRoute = outputSelectable();

  function pickInput(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    void chooseAudioInput(value === "" ? null : value);
  }

  function pickOutput(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    void chooseAudioOutput(value === "" ? null : value);
  }

  function slide(event: Event, key: "inputVolume" | "outputVolume"): void {
    const value = Number((event.currentTarget as HTMLInputElement).value);
    setAudioPrefs(key === "inputVolume" ? { inputVolume: value } : { outputVolume: value });
  }

  onMount(() => {
    void refreshAudioDevices();
  });
</script>

{#snippet volume(key: "inputVolume" | "outputVolume", label: string, testid: string)}
  <label class="range">
    <span>{label} : <output data-testid={`${testid}-value`}>{$app.audio[key]} %</output></span>
    <input
      type="range"
      min="0"
      max={AUDIO_VOLUME_MAX}
      step="1"
      value={$app.audio[key]}
      data-testid={testid}
      oninput={(event) => slide(event, key)}
    />
  </label>
{/snippet}

<div class="devices {variant}" data-testid={variant === "settings" ? "audio-devices" : `audio-quick-${variant}`}>
  <div class="grid">
    {#if showInput}
      <label>
        Micro
        <select class="ui-field" data-testid="audio-input" value={$app.audioInputId ?? ""} onchange={pickInput}>
          <option value="">Micro par défaut</option>
          {#each $app.audioDevices.inputs as device (device.id)}
            <option value={device.id}>{device.label}</option>
          {/each}
        </select>
      </label>
    {/if}
    {#if showOutput}
      <label>
        Haut-parleur
        <select
          class="ui-field"
          data-testid="audio-output"
          value={$app.audioOutputId ?? ""}
          disabled={!canRoute}
          onchange={pickOutput}
        >
          <option value="">Sortie par défaut</option>
          {#each $app.audioDevices.outputs as device (device.id)}
            <option value={device.id}>{device.label}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>
  {#if showOutput && !canRoute}
    <p class="hint">Ce navigateur ne permet pas de choisir la sortie.</p>
  {/if}
  {#if variant === "input"}
    <fieldset class="profiles">
      <legend>Profil d'entrée audio</legend>
      {#each PROFILE_LABELS as entry (entry.id)}
        <label class="choice">
          <input
            type="radio"
            name="quick-input-profile"
            value={entry.id}
            checked={profile === entry.id}
            data-testid={`quick-profile-${entry.id}`}
            onchange={() => setAudioPrefs({ inputProfile: entry.id })}
          />
          {entry.label}
        </label>
      {/each}
    </fieldset>
  {/if}
  <div class="grid">
    {#if showInput}
      {@render volume("inputVolume", variant === "input" ? "Volume d'entrée" : "Volume du micro", "input-volume")}
    {/if}
    {#if showOutput}
      {@render volume(
        "outputVolume",
        variant === "output" ? "Volume de sortie" : "Volume du haut-parleur",
        "output-volume",
      )}
    {/if}
  </div>
  {#if variant !== "settings" && onsettings}
    <button type="button" class="more" data-testid={`audio-quick-${variant}-settings`} onclick={onsettings}>
      <Icon name="settings" size={14} />
      <span>Paramètres vocaux</span>
    </button>
  {/if}
</div>

<style>
  .devices {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    font-size: 0.75rem;
  }
  .devices.input,
  .devices.output {
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }
  .devices.settings .grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    color: var(--text-muted);
    font-weight: 600;
  }
  .devices.settings label {
    font-size: 0.8125rem;
  }
  select {
    min-width: 0;
    background-color: var(--bg-input);
  }
  .range output {
    color: var(--text-strong);
    font-variant-numeric: tabular-nums;
  }
  .range input {
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .profiles {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .profiles legend {
    margin-bottom: 4px;
    padding: 0;
    color: var(--text-muted);
    font-weight: 600;
  }
  .choice {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
    font-weight: 500;
  }
  .choice input {
    margin: 0;
    accent-color: var(--accent);
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
  }
  .more {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 6px;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--text-link);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .more:hover {
    text-decoration: underline;
  }
  @media (max-width: 767px) {
    .devices.settings .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
