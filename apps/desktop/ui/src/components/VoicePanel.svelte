<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    app,
    chooseAudioInput,
    chooseAudioOutput,
    connectVoice,
    disconnectVoice,
    moderateVoice,
    outputSelectable,
    refreshAudioDevices,
    stopWatching,
    testMicrophone,
    timeoutEnd,
    toggleDeafen,
    toggleMute,
    voiceModerationRights,
    watchStream,
  } from "../lib/store";
  import type { VoiceModerationRights } from "../lib/store";
  import type { Id, VideoSource } from "../lib/api";
  import type { MicrophoneTest, QualityLevel } from "../lib/webrtc";

  type Participant = {
    id: Id;
    name: string;
    self: boolean;
    muted: boolean;
    deafened: boolean;
    serverMuted: boolean;
    serverDeafened: boolean;
    streaming: boolean;
    video: boolean;
    link: string | null;
    rights: VoiceModerationRights;
  };

  const LINK_LABELS: Record<string, string> = {
    connecting: "connexion…",
    connected: "connecté",
    failed: "échec",
  };

  const QUALITY_LABELS: Record<QualityLevel, string> = {
    good: "bonne",
    fair: "moyenne",
    poor: "mauvaise",
  };

  let joining = $state(false);
  let devicesOpen = $state(false);
  let test = $state<MicrophoneTest | null>(null);
  let starting = $state(false);
  let level = $state(0);
  let loopback = $state(false);
  let moveTargets = $state<Record<Id, Id>>({});

  const selected = $derived(
    $app.channels.find((entry) => entry.id === $app.voiceChannelId) ?? null,
  );
  const current = $derived(
    $app.channels.find((entry) => entry.id === $app.voice.channelId) ?? null,
  );
  const shownChannelId = $derived($app.voice.connected ? $app.voice.channelId : $app.voiceChannelId);
  const silenced = $derived($app.user !== null && timeoutEnd($app, $app.user.id) !== null);
  const voiceChannels = $derived($app.channels.filter((entry) => entry.kind === "voice"));
  const modeLabel = $derived(
    $app.voice.mode === "sfu" ? "relais SFU chiffré (DTLS-SRTP)" : "pair-à-pair",
  );
  const quality = $derived($app.voice.quality);
  const participants = $derived.by((): Participant[] => {
    const channelId = shownChannelId;
    if (channelId === null) {
      return [];
    }
    const listed: Participant[] = [];
    for (const [userId, presence] of Object.entries($app.voiceStates)) {
      if (presence.channelId !== channelId) {
        continue;
      }
      const self = userId === $app.user?.id;
      const member = $app.members.find((entry) => entry.id === userId);
      const status =
        $app.voice.connected && !self && $app.voice.mode === "p2p" ? $app.voice.peers[userId] : undefined;
      listed.push({
        id: userId,
        name: member?.display_name ?? member?.username ?? `Utilisateur ${userId}`,
        self,
        muted: presence.muted,
        deafened: presence.deafened,
        serverMuted: presence.serverMuted,
        serverDeafened: presence.serverDeafened,
        streaming: presence.streaming,
        video: presence.video,
        link: status ? LINK_LABELS[status] : null,
        rights: voiceModerationRights($app, userId),
      });
    }
    return listed.sort((left, right) => left.name.localeCompare(right.name));
  });

  function watched(userId: Id, source: VideoSource): boolean {
    return $app.watching.some((entry) => entry.userId === userId && entry.source === source);
  }

  function toggleWatch(userId: Id, source: VideoSource): void {
    if (watched(userId, source)) {
      stopWatching(userId, source);
    } else {
      watchStream(userId, source);
    }
  }

  function canWatch(participant: Participant): boolean {
    return (
      !participant.self &&
      $app.voice.connected &&
      $app.voice.mode === "sfu" &&
      $app.voice.channelId === shownChannelId
    );
  }

  function formatMs(value: number | null): string {
    return value === null ? "—" : `${Math.round(value)} ms`;
  }

  function formatPercent(value: number | null): string {
    return value === null ? "—" : `${value.toFixed(1)} %`;
  }

  async function join(): Promise<void> {
    if (joining) {
      return;
    }
    joining = true;
    await connectVoice();
    joining = false;
  }

  async function toggleDevices(): Promise<void> {
    devicesOpen = !devicesOpen;
    if (devicesOpen) {
      await refreshAudioDevices();
    } else {
      stopTest();
    }
  }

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

  function moveTarget(participant: Participant): Id | null {
    const chosen = moveTargets[participant.id];
    if (chosen !== undefined) {
      return chosen;
    }
    return voiceChannels.find((entry) => entry.id !== shownChannelId)?.id ?? null;
  }

  function chooseMoveTarget(participant: Participant, event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    moveTargets = { ...moveTargets, [participant.id]: value };
  }

  function move(participant: Participant): void {
    const target = moveTarget(participant);
    if (target !== null) {
      void moderateVoice(participant.id, { channel_id: target });
    }
  }

  onDestroy(stopTest);
</script>

<section class="voice">
  <h3>Vocal</h3>
  {#if $app.voice.connected}
    <p class="state">
      Connecté{current ? ` à ${current.name}` : ""}
      <span class="detail" data-testid="voice-mode">
        {modeLabel}{$app.voice.mode === "sfu" && $app.voice.link
          ? ` · ${LINK_LABELS[$app.voice.link]}`
          : ""}
      </span>
    </p>
    <div class="quality" data-testid="voice-quality" data-level={quality?.level ?? "unknown"}>
      <span
        class="dot"
        class:good={quality?.level === "good"}
        class:fair={quality?.level === "fair"}
        class:poor={quality?.level === "poor"}
        aria-hidden="true"
      ></span>
      {#if quality}
        <span>Réseau {QUALITY_LABELS[quality.level]}</span>
        <span class="metrics">
          ping {formatMs(quality.rttMs)} · perte {formatPercent(quality.lossPercent)} · gigue {formatMs(
            quality.jitterMs,
          )}
        </span>
      {:else}
        <span class="metrics">Mesure du réseau…</span>
      {/if}
    </div>
    {#if !$app.voice.microphone}
      <p class="hint">Aucun microphone disponible : écoute seule.</p>
    {/if}
    {#if $app.voice.serverMuted}
      <p class="badge" data-testid="self-server-mute">Rendu muet par un modérateur</p>
    {/if}
    {#if $app.voice.serverDeafened}
      <p class="badge" data-testid="self-server-deaf">Mis en sourdine par un modérateur</p>
    {/if}
    <div class="controls">
      <button
        type="button"
        class:on={$app.voice.muted}
        aria-pressed={$app.voice.muted}
        disabled={!$app.voice.microphone || $app.voice.serverMuted}
        onclick={toggleMute}
      >
        {$app.voice.muted ? "Réactiver le micro" : "Mute"}
      </button>
      <button
        type="button"
        class:on={$app.voice.deafened}
        aria-pressed={$app.voice.deafened}
        onclick={toggleDeafen}
      >
        {$app.voice.deafened ? "Réactiver le son" : "Sourdine"}
      </button>
      <button type="button" class="leave" onclick={disconnectVoice}>Quitter</button>
    </div>
  {:else if selected}
    <p class="state">Salon sélectionné : {selected.name}</p>
    {#if silenced}
      <p class="hint">Exclu temporairement : impossible de rejoindre un salon vocal.</p>
    {/if}
    <button type="button" disabled={joining || silenced} onclick={() => void join()}>
      {joining ? "Connexion…" : "Rejoindre"}
    </button>
  {:else}
    <p class="hint">Sélectionnez un salon vocal pour le rejoindre.</p>
  {/if}

  <button
    type="button"
    class="link-button"
    aria-expanded={devicesOpen}
    onclick={() => void toggleDevices()}
  >
    {devicesOpen ? "Masquer les réglages audio" : "Réglages audio"}
  </button>
  {#if devicesOpen}
    <div class="devices" data-testid="audio-devices">
      <label>
        Entrée
        <select data-testid="audio-input" value={$app.audioInputId ?? ""} onchange={pickInput}>
          <option value="">Micro par défaut</option>
          {#each $app.audioDevices.inputs as device (device.id)}
            <option value={device.id}>{device.label}</option>
          {/each}
        </select>
      </label>
      <label>
        Sortie
        <select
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
        <button type="button" data-testid="mic-test" disabled={starting} onclick={() => void toggleTest()}>
          {test ? "Arrêter le test" : "Tester le micro"}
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
  {/if}

  {#if participants.length > 0}
    <ul class="participants">
      {#each participants as participant (participant.id)}
        <li data-testid="voice-participant" data-user-id={participant.id}>
          <div class="row">
            <span class="name">{participant.name}{participant.self ? " (vous)" : ""}</span>
            {#if participant.muted}
              <span class="flag">micro coupé</span>
            {/if}
            {#if participant.deafened}
              <span class="flag">sourdine</span>
            {/if}
            {#if participant.serverMuted}
              <span class="flag server" data-testid="badge-server-mute">muet (serveur)</span>
            {/if}
            {#if participant.serverDeafened}
              <span class="flag server" data-testid="badge-server-deaf">sourdine (serveur)</span>
            {/if}
            {#if participant.streaming}
              <span class="live" data-testid="badge-live">LIVE</span>
            {/if}
            {#if participant.video}
              <span class="live camera" data-testid="badge-camera">CAM</span>
            {/if}
            {#if participant.link}
              <span class="link">{participant.link}</span>
            {/if}
          </div>
          {#if canWatch(participant) && (participant.streaming || participant.video)}
            <div class="moderation">
              {#if participant.streaming}
                <button
                  type="button"
                  class="small"
                  data-testid="watch-screen"
                  aria-pressed={watched(participant.id, "screen")}
                  onclick={() => toggleWatch(participant.id, "screen")}
                >
                  {watched(participant.id, "screen") ? "Arrêter le stream" : "Regarder le stream"}
                </button>
              {/if}
              {#if participant.video}
                <button
                  type="button"
                  class="small"
                  data-testid="watch-camera"
                  aria-pressed={watched(participant.id, "camera")}
                  onclick={() => toggleWatch(participant.id, "camera")}
                >
                  {watched(participant.id, "camera") ? "Arrêter la caméra" : "Regarder la caméra"}
                </button>
              {/if}
            </div>
          {/if}
          {#if participant.rights.mute || participant.rights.deafen || participant.rights.move}
            <div class="moderation">
              {#if participant.rights.mute}
                <button
                  type="button"
                  class="small"
                  data-testid="moderate-mute"
                  aria-pressed={participant.serverMuted}
                  onclick={() =>
                    void moderateVoice(participant.id, { server_mute: !participant.serverMuted })}
                >
                  {participant.serverMuted ? "Rendre la parole" : "Rendre muet (serveur)"}
                </button>
              {/if}
              {#if participant.rights.deafen}
                <button
                  type="button"
                  class="small"
                  data-testid="moderate-deaf"
                  aria-pressed={participant.serverDeafened}
                  onclick={() =>
                    void moderateVoice(participant.id, { server_deaf: !participant.serverDeafened })}
                >
                  {participant.serverDeafened ? "Rendre le son" : "Sourdine (serveur)"}
                </button>
              {/if}
              {#if participant.rights.move && voiceChannels.length > 1}
                <span class="move">
                  <select
                    data-testid="moderate-move-target"
                    aria-label="Salon de destination"
                    value={moveTarget(participant) ?? ""}
                    onchange={(event) => chooseMoveTarget(participant, event)}
                  >
                    {#each voiceChannels.filter((entry) => entry.id !== shownChannelId) as target (target.id)}
                      <option value={target.id}>{target.name}</option>
                    {/each}
                  </select>
                  <button
                    type="button"
                    class="small"
                    data-testid="moderate-move"
                    onclick={() => move(participant)}
                  >
                    Déplacer
                  </button>
                </span>
              {/if}
              {#if participant.rights.move}
                <button
                  type="button"
                  class="small leave"
                  data-testid="moderate-disconnect"
                  onclick={() => void moderateVoice(participant.id, { disconnect: true })}
                >
                  Déconnecter
                </button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if shownChannelId !== null}
    <p class="hint">Personne dans ce salon.</p>
  {/if}
</section>

<style>
  .voice {
    padding: 12px;
    border-top: 1px solid #2b2d31;
  }
  h3 {
    margin: 0 0 8px;
    color: #949ba4;
    font-size: 11px;
    text-transform: uppercase;
  }
  .state {
    margin: 0 0 8px;
    font-size: 13px;
  }
  .detail {
    display: block;
    color: #949ba4;
    font-size: 11px;
  }
  .hint {
    margin: 0 0 8px;
    color: #949ba4;
    font-size: 13px;
  }
  .badge {
    margin: 0 0 6px;
    padding: 4px 6px;
    border-radius: 4px;
    background: #5c2b2e;
    font-size: 12px;
  }
  .quality {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 6px;
    align-items: center;
    margin: 0 0 8px;
    font-size: 12px;
  }
  .quality .metrics {
    color: #949ba4;
    font-size: 11px;
  }
  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #80848e;
  }
  .dot.good {
    background: #23a55a;
  }
  .dot.fair {
    background: #f0b232;
  }
  .dot.poor {
    background: #f23f43;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .link-button {
    margin: 8px 0 0;
    padding: 0;
    background: transparent;
    color: #00a8fc;
    font-size: 12px;
  }
  .devices {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 6px 0 0;
    padding: 8px;
    border: 1px solid #1e1f22;
    border-radius: 6px;
    font-size: 12px;
  }
  .devices label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: #b5bac1;
  }
  .devices .check {
    flex-direction: row;
    align-items: center;
    gap: 4px;
  }
  select {
    max-width: 100%;
    padding: 4px;
    border: 0;
    border-radius: 4px;
    background: #383a40;
    color: inherit;
  }
  .test {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .meter {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: #1e1f22;
  }
  .fill {
    display: block;
    height: 100%;
    background: #23a55a;
    transition: width 60ms linear;
  }
  .participants {
    margin: 10px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }
  .participants li {
    padding: 3px 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: baseline;
  }
  .moderation {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 3px 0 0;
  }
  .move {
    display: inline-flex;
    gap: 4px;
  }
  .flag,
  .link {
    color: #949ba4;
    font-size: 11px;
  }
  .flag.server {
    color: #f23f43;
  }
  .live {
    padding: 0 5px;
    border-radius: 8px;
    background: #f23f43;
    color: #fff;
    font-size: 10px;
    font-weight: 700;
  }
  .live.camera {
    background: #5865f2;
  }
  button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: #4e5058;
    color: #fff;
    cursor: pointer;
  }
  button.small {
    padding: 3px 6px;
    font-size: 11px;
  }
  button.on {
    background: #f0b232;
    color: #111214;
  }
  button.leave {
    background: #da373c;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
