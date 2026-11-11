<script lang="ts">
  import { app, connectVoice, disconnectVoice, toggleDeafen, toggleMute } from "../lib/store";
  import type { Id } from "../lib/api";

  type Participant = {
    id: Id;
    name: string;
    self: boolean;
    muted: boolean;
    deafened: boolean;
    link: string | null;
  };

  const LINK_LABELS: Record<string, string> = {
    connecting: "connexion…",
    connected: "connecté",
    failed: "échec",
  };

  let joining = $state(false);

  const selected = $derived(
    $app.channels.find((entry) => entry.id === $app.voiceChannelId) ?? null,
  );
  const current = $derived(
    $app.channels.find((entry) => entry.id === $app.voice.channelId) ?? null,
  );
  const shownChannelId = $derived($app.voice.connected ? $app.voice.channelId : $app.voiceChannelId);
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
      const status = $app.voice.connected && !self ? $app.voice.peers[userId] : undefined;
      listed.push({
        id: userId,
        name: member?.display_name ?? member?.username ?? `Utilisateur ${userId}`,
        self,
        muted: presence.muted,
        deafened: presence.deafened,
        link: status ? LINK_LABELS[status] : null,
      });
    }
    return listed.sort((left, right) => left.name.localeCompare(right.name));
  });

  async function join(): Promise<void> {
    if (joining) {
      return;
    }
    joining = true;
    await connectVoice();
    joining = false;
  }
</script>

<section class="voice">
  <h3>Vocal</h3>
  {#if $app.voice.connected}
    <p class="state">
      Connecté{current ? ` à ${current.name}` : ""}
      {#if $app.voice.endpoint}
        <span class="endpoint">{$app.voice.endpoint}</span>
      {/if}
    </p>
    {#if !$app.voice.microphone}
      <p class="hint">Aucun microphone disponible : écoute seule.</p>
    {/if}
    <div class="controls">
      <button
        type="button"
        class:on={$app.voice.muted}
        aria-pressed={$app.voice.muted}
        disabled={!$app.voice.microphone}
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
    <button type="button" disabled={joining} onclick={() => void join()}>
      {joining ? "Connexion…" : "Rejoindre"}
    </button>
  {:else}
    <p class="hint">Sélectionnez un salon vocal pour le rejoindre.</p>
  {/if}
  {#if participants.length > 0}
    <ul class="participants">
      {#each participants as participant (participant.id)}
        <li>
          <span class="name">{participant.name}{participant.self ? " (vous)" : ""}</span>
          {#if participant.muted}
            <span class="flag">micro coupé</span>
          {/if}
          {#if participant.deafened}
            <span class="flag">sourdine</span>
          {/if}
          {#if participant.link}
            <span class="link">{participant.link}</span>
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
  .endpoint {
    display: block;
    color: #949ba4;
    font-size: 11px;
  }
  .hint {
    margin: 0 0 8px;
    color: #949ba4;
    font-size: 13px;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .participants {
    margin: 10px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }
  .participants li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: baseline;
    padding: 2px 0;
  }
  .flag,
  .link {
    color: #949ba4;
    font-size: 11px;
  }
  button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: #4e5058;
    color: #fff;
    cursor: pointer;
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
