<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    app,
    chooseAudioInput,
    chooseAudioOutput,
    outputSelectable,
    refreshAudioDevices,
    testMicrophone,
  } from "../lib/store";
  import type { MicrophoneTest } from "../lib/webrtc";
  import Icon from "./Icon.svelte";

  let test = $state<MicrophoneTest | null>(null);
  let starting = $state(false);
  let level = $state(0);
  let loopback = $state(false);

  function pickInput(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    stopTest();
    void chooseAudioInput(value === "" ? null : value);
  }

  function pickOutput(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    stopTest();
    void chooseAudioOutput(value === "" ? null : value);
  }

  function stopTest(): void {
    test?.stop();
    test = null;
    level = 0;
  }

  async function toggleTest(): Promise<void> {
    if (test !== null) {
      stopTest();
      return;
    }
    if (starting) {
      return;
    }
    starting = true;
    test = await testMicrophone((value) => (level = value), loopback);
    starting = false;
  }

  function toggleLoopback(event: Event): void {
    loopback = (event.currentTarget as HTMLInputElement).checked;
    test?.setLoopback(loopback);
  }

  onMount(() => {
    void refreshAudioDevices();
  });

  onDestroy(stopTest);
</script>

<div class="devices" data-testid="audio-devices">
  <label>
    Entrée
    <select class="ui-field" data-testid="audio-input" value={$app.audioInputId ?? ""} onchange={pickInput}>
      <option value="">Micro par défaut</option>
      {#each $app.audioDevices.inputs as device (device.id)}
        <option value={device.id}>{device.label}</option>
      {/each}
    </select>
  </label>
  <label>
    Sortie
    <select
      class="ui-field"
      data-testid="audio-output"
      value={$app.audioOutputId ?? ""}
      disabled={!outputSelectable()}
      onchange={pickOutput}
    >
      <option value="">Sortie par défaut</option>
      {#each $app.audioDevices.outputs as device (device.id)}
        <option value={device.id}>{device.label}</option>
      {/each}
    </select>
  </label>
  {#if !outputSelectable()}
    <p class="hint">Ce navigateur ne permet pas de choisir la sortie.</p>
  {/if}
  <div class="test">
    <button type="button" class="button-quiet" data-testid="mic-test" disabled={starting} onclick={() => void toggleTest()}>
      <Icon name={test ? "stop" : "mic"} size={14} />
      <span>{test ? "Arrêter le test" : "Tester le micro"}</span>
    </button>
    <label class="check">
      <input type="checkbox" checked={loopback} onchange={toggleLoopback} />
      M'entendre
    </label>
  </div>
  <div
    class="meter"
    role="meter"
    aria-label="Niveau du microphone"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(level * 100)}
    data-testid="mic-level"
  >
    <span class="fill" style:width={`${Math.round(level * 100)}%`}></span>
  </div>
</div>

<style>
  .devices {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    font-size: 0.75rem;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    color: var(--text-muted);
    font-weight: 600;
  }
  select {
    min-width: 0;
    background-color: var(--bg-input);
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
    font-weight: 500;
  }
  .check input {
    margin: 0;
    accent-color: var(--accent);
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
  }
  .test {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .test .button-quiet {
    min-height: 1.875rem;
    padding: 0.25rem 0.625rem;
  }
  .meter {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background-color: var(--bg-selected);
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    background-image: linear-gradient(90deg, var(--emerald), var(--amber));
    transition: width 60ms linear;
  }
  @media (max-width: 767px) {
    .test .button-quiet {
      min-height: 44px;
    }
  }
</style>
