<script lang="ts">
  import type { Id, VideoSource } from "../lib/api";
  import { animatedAvatarUrl } from "../lib/api";
  import { openContextMenu } from "../lib/contextMenu";
  import { accentColor, avatarSource, displayName, initials } from "../lib/format";
  import {
    app,
    findUser,
    moderateVoice,
    openProfile,
    setWhisper,
    toggleWhisper,
    voiceModerationRights,
  } from "../lib/store";
  import type { VoiceModerationRights } from "../lib/store";
  import { showStream } from "../lib/voiceDock";
  import type { PeerStatus } from "../lib/webrtc";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id };

  type Participant = {
    id: Id;
    name: string;
    picture: string | null;
    self: boolean;
    muted: boolean;
    deafened: boolean;
    serverMuted: boolean;
    serverDeafened: boolean;
    streaming: boolean;
    video: boolean;
    speaking: boolean;
    whispering: boolean;
    whispered: boolean;
    link: PeerStatus | null;
    relayed: boolean;
    watchable: boolean;
    rights: VoiceModerationRights;
  };

  const WHISPER_HOLD_MS = 350;

  const LINK_LABELS: Record<PeerStatus, string> = {
    connecting: "connexion…",
    connected: "connecté",
    failed: "échec",
  };

  let { channelId }: Props = $props();

  let expandedId = $state<Id | null>(null);
  let moveTargets = $state<Record<Id, Id>>({});
  let holdTimer: ReturnType<typeof setTimeout> | null = null;
  let holding = false;
  let heldUntil = 0;

  const joined = $derived($app.voice.connected && $app.voice.channelId === channelId);
  const destinations = $derived(
    $app.channels.filter((entry) => entry.kind === "voice" && entry.id !== channelId),
  );
  const participants = $derived.by((): Participant[] => {
    const listed: Participant[] = [];
    for (const [userId, presence] of Object.entries($app.voiceStates)) {
      if (presence.channelId !== channelId) {
        continue;
      }
      const self = userId === $app.user?.id;
      const user = findUser($app, userId);
      const profile = presence.guildId === $app.activeGuildId ? $app.memberProfiles[userId] : undefined;
      const peer = joined && !self && $app.voice.mode === "p2p" ? $app.voice.peers[userId] : undefined;
      listed.push({
        id: userId,
        name: profile?.nick ?? displayName(user, userId),
        picture: avatarSource(profile?.avatar_url ?? user?.avatar_url),
        self,
        muted: presence.muted,
        deafened: presence.deafened,
        serverMuted: presence.serverMuted,
        serverDeafened: presence.serverDeafened,
        streaming: presence.streaming,
        video: presence.video,
        speaking: $app.speaking[userId] === true && !presence.muted && !presence.serverMuted,
        whispering: $app.whisper.from.includes(userId),
        whispered: $app.whisper.targets.includes(userId),
        link: peer ?? null,
        relayed: joined && !self && $app.voice.relayPeers.includes(userId),
        watchable: joined && !self && $app.voice.videoReady,
        rights: voiceModerationRights($app, userId),
      });
    }
    return listed.sort((left, right) => left.name.localeCompare(right.name));
  });

  function watched(userId: Id, source: VideoSource): boolean {
    return $app.watching.some((entry) => entry.userId === userId && entry.source === source);
  }

  function live(participant: Participant): boolean {
    return participant.watchable && (participant.streaming || participant.video);
  }

  function moderated(participant: Participant): boolean {
    return participant.rights.mute || participant.rights.deafen || participant.rights.move;
  }

  function activate(participant: Participant, event: MouseEvent): void {
    if (!live(participant)) {
      openProfile(participant.id, event.clientX, event.clientY);
      return;
    }
    showStream(participant.id, participant.streaming ? "screen" : "camera");
  }

  function describe(participant: Participant): string {
    const parts: string[] = [];
    if (participant.speaking) {
      parts.push("en train de parler");
    }
    if (participant.streaming) {
      parts.push("partage son écran");
    }
    if (participant.video) {
      parts.push("caméra allumée");
    }
    return parts.map((part) => `, ${part}`).join("");
  }

  function pressWhisper(userId: Id): void {
    holding = false;
    holdTimer = setTimeout(() => {
      holdTimer = null;
      holding = true;
      void setWhisper([userId]);
    }, WHISPER_HOLD_MS);
  }

  function releaseWhisper(): void {
    if (holdTimer !== null) {
      clearTimeout(holdTimer);
      holdTimer = null;
    }
    if (holding) {
      holding = false;
      heldUntil = performance.now();
      void setWhisper([]);
    }
  }

  function clickWhisper(userId: Id): void {
    if (performance.now() - heldUntil > WHISPER_HOLD_MS) {
      toggleWhisper(userId);
    }
  }

  function moveTarget(participant: Participant): Id | null {
    const chosen = moveTargets[participant.id];
    if (chosen !== undefined && destinations.some((entry) => entry.id === chosen)) {
      return chosen;
    }
    return destinations[0]?.id ?? null;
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
</script>

{#if participants.length > 0}
  <ul class="participants">
    {#each participants as participant (participant.id)}
      {@const open = expandedId === participant.id}
      {@const badge = $app.soundboard.badges[participant.id] ?? null}
      <li
        class="participant"
        data-testid="voice-participant"
        data-user-id={participant.id}
        oncontextmenu={(event) => openContextMenu(event, { kind: "member", userId: participant.id })}
      >
        <div class="line">
          <button
            type="button"
            class="who"
            class:speaking={participant.speaking}
            title={live(participant) ? "Regarder la diffusion en grand" : "Voir le profil"}
            onclick={(event) => activate(participant, event)}
          >
            <span class="avatar-wrap">
              <span
                class="avatar"
                class:speaking={participant.speaking}
                class:whispering={participant.whispering}
                aria-hidden="true"
                style:background={participant.picture === null ? accentColor(participant.id) : undefined}
              >
                {#if participant.picture}
                  <img
                    src={participant.speaking
                      ? (animatedAvatarUrl(participant.picture) ?? participant.picture)
                      : participant.picture}
                    alt=""
                    loading="lazy"
                    referrerpolicy="no-referrer"
                  />
                {:else}
                  {initials(participant.name)}
                {/if}
              </span>
              {#if badge !== null}
                <span class="sound-badge" data-testid="sound-badge" title={`Joue ${badge.name}`} aria-hidden="true">
                  {badge.emoji ?? "🔊"}
                </span>
              {/if}
            </span>
            <span class="name">{participant.name}{participant.self ? " (vous)" : ""}</span>
            {#if participant.whispering}
              <span class="whisper-badge" data-testid="badge-whisper">Chuchote</span>
            {/if}
            {#if badge !== null}
              <span class="sr-only">joue {badge.name}</span>
            {/if}
            {#if describe(participant) !== ""}
              <span class="sr-only">{describe(participant)}</span>
            {/if}
          </button>
          <span class="flags">
            {#if participant.link}
              <span class="link {participant.link}" title={`Liaison directe : ${LINK_LABELS[participant.link]}`}>
                <span class="sr-only">{LINK_LABELS[participant.link]}</span>
              </span>
            {/if}
            {#if participant.relayed}
              <span class="flag relayed" title="Son relayé par le serveur" data-testid="badge-relay">
                <Icon name="server" size={14} />
                <span class="sr-only">son relayé par le serveur</span>
              </span>
            {/if}
            {#if participant.serverMuted}
              <span class="flag server" title="Rendu muet par un modérateur" data-testid="badge-server-mute">
                <Icon name="mic-off" size={14} />
                <span class="sr-only">muet (serveur)</span>
              </span>
            {:else if participant.muted}
              <span class="flag" title="Micro coupé">
                <Icon name="mic-off" size={14} />
                <span class="sr-only">micro coupé</span>
              </span>
            {/if}
            {#if participant.serverDeafened}
              <span class="flag server" title="Mis en sourdine par un modérateur" data-testid="badge-server-deaf">
                <Icon name="headphones-off" size={14} />
                <span class="sr-only">sourdine (serveur)</span>
              </span>
            {:else if participant.deafened}
              <span class="flag" title="Sourdine">
                <Icon name="headphones-off" size={14} />
                <span class="sr-only">sourdine</span>
              </span>
            {/if}
            {#if participant.video}
              {#if participant.watchable}
                <button
                  type="button"
                  class="tap"
                  title="Regarder la caméra en grand"
                  aria-label={`Regarder en grand la caméra de ${participant.name}`}
                  data-testid="badge-camera"
                  onclick={() => showStream(participant.id, "camera")}
                >
                  <span class="ui-badge accent"><Icon name="camera" size={12} /></span>
                </button>
              {:else}
                <span class="ui-badge accent" title="Caméra allumée" data-testid="badge-camera">
                  <Icon name="camera" size={12} />
                  <span class="sr-only">caméra</span>
                </span>
              {/if}
            {/if}
            {#if participant.streaming}
              {#if participant.watchable}
                <button
                  type="button"
                  class="tap"
                  title="Regarder l'écran partagé en grand"
                  aria-label={`En direct : regarder en grand l'écran de ${participant.name}`}
                  data-testid="badge-live"
                  onclick={() => showStream(participant.id, "screen")}
                >
                  <span class="ui-badge live">EN DIRECT</span>
                </button>
              {:else}
                <span class="ui-badge live" title="Partage son écran" data-testid="badge-live">EN DIRECT</span>
              {/if}
            {/if}
          </span>
          {#if joined && !participant.self}
            <button
              type="button"
              class="icon-button whisper"
              class:on={participant.whispered}
              aria-pressed={participant.whispered}
              aria-label={participant.whispered
                ? `Arrêter de chuchoter à ${participant.name}`
                : `Chuchoter à ${participant.name}`}
              title={`Chuchoter à ${participant.name} (clic : bascule, appui long : maintien)`}
              data-testid="whisper-toggle"
              onpointerdown={() => pressWhisper(participant.id)}
              onpointerup={releaseWhisper}
              onpointerleave={releaseWhisper}
              onpointercancel={releaseWhisper}
              onclick={() => clickWhisper(participant.id)}
            >
              <Icon name="radio" size={14} />
            </button>
          {/if}
          {#if moderated(participant) || live(participant)}
            <button
              type="button"
              class="icon-button more"
              aria-expanded={open}
              aria-label={`Actions pour ${participant.name}`}
              title="Actions"
              onclick={() => (expandedId = open ? null : participant.id)}
            >
              <Icon name="more" size={16} />
            </button>
          {/if}
        </div>
        {#if live(participant)}
          <div class="watch">
            {#if participant.streaming}
              <button
                type="button"
                class="chip"
                data-testid="watch-screen"
                aria-pressed={watched(participant.id, "screen")}
                aria-label={watched(participant.id, "screen")
                  ? `Afficher en grand l'écran de ${participant.name}, déjà regardé`
                  : `Regarder l'écran partagé de ${participant.name}`}
                onclick={() => showStream(participant.id, "screen")}
              >
                <Icon name={watched(participant.id, "screen") ? "eye" : "screen"} size={14} />
                <span>Écran</span>
              </button>
            {/if}
            {#if participant.video}
              <button
                type="button"
                class="chip"
                data-testid="watch-camera"
                aria-pressed={watched(participant.id, "camera")}
                aria-label={watched(participant.id, "camera")
                  ? `Afficher en grand la caméra de ${participant.name}, déjà regardée`
                  : `Regarder la caméra de ${participant.name}`}
                onclick={() => showStream(participant.id, "camera")}
              >
                <Icon name={watched(participant.id, "camera") ? "eye" : "camera"} size={14} />
                <span>Caméra</span>
              </button>
            {/if}
          </div>
        {/if}
        {#if moderated(participant) || live(participant)}
          <div class="actions" hidden={!open}>
            <button
              type="button"
              class="chip"
              onclick={(event) => openProfile(participant.id, event.clientX, event.clientY)}
            >
              <Icon name="user" size={14} />
              <span>Profil et volume</span>
            </button>
            {#if participant.rights.mute}
              <button
                type="button"
                class="chip"
                data-testid="moderate-mute"
                aria-pressed={participant.serverMuted}
                onclick={() => void moderateVoice(participant.id, { server_mute: !participant.serverMuted })}
              >
                <Icon name={participant.serverMuted ? "mic" : "mic-off"} size={14} />
                <span>{participant.serverMuted ? "Rendre la parole" : "Rendre muet (serveur)"}</span>
              </button>
            {/if}
            {#if participant.rights.deafen}
              <button
                type="button"
                class="chip"
                data-testid="moderate-deaf"
                aria-pressed={participant.serverDeafened}
                onclick={() => void moderateVoice(participant.id, { server_deaf: !participant.serverDeafened })}
              >
                <Icon name={participant.serverDeafened ? "headphones" : "headphones-off"} size={14} />
                <span>{participant.serverDeafened ? "Rendre le son" : "Sourdine (serveur)"}</span>
              </button>
            {/if}
            {#if participant.rights.move && destinations.length > 0}
              <span class="move">
                <select
                  data-testid="moderate-move-target"
                  aria-label={`Salon de destination pour ${participant.name}`}
                  value={moveTarget(participant) ?? ""}
                  onchange={(event) => chooseMoveTarget(participant, event)}
                >
                  {#each destinations as target (target.id)}
                    <option value={target.id}>{target.name}</option>
                  {/each}
                </select>
                <button type="button" class="chip" data-testid="moderate-move" onclick={() => move(participant)}>
                  <Icon name="arrow-right" size={14} />
                  <span>Déplacer</span>
                </button>
              </span>
            {/if}
            {#if participant.rights.move}
              <button
                type="button"
                class="chip danger"
                data-testid="moderate-disconnect"
                onclick={() => void moderateVoice(participant.id, { disconnect: true })}
              >
                <Icon name="phone-off" size={14} />
                <span>Déconnecter</span>
              </button>
            {/if}
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .participants {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 2px 0 6px;
    padding: 0 0 0 22px;
    list-style: none;
  }
  .participant {
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding-right: 2px;
    border-radius: var(--radius-sm);
    transition: background-color var(--transition);
  }
  .line:hover {
    background-color: var(--bg-hover);
  }
  .who {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 4px 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
    transition: color var(--transition);
  }
  .who:hover,
  .who.speaking {
    color: var(--text-strong);
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.5625rem;
    font-weight: 700;
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow var(--transition);
  }
  .avatar-wrap {
    position: relative;
    display: flex;
    flex: none;
  }
  .sound-badge {
    position: absolute;
    right: -6px;
    bottom: -6px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 1rem;
    height: 1rem;
    border-radius: 50%;
    background-color: var(--bg-floating);
    box-shadow: 0 0 0 2px var(--surface-sidebar);
    font-size: 0.5625rem;
    animation: sound-pop 0.9s var(--ease) infinite alternate;
  }
  @keyframes sound-pop {
    from {
      transform: scale(1);
    }
    to {
      transform: scale(1.25);
    }
  }
  .avatar.speaking {
    box-shadow:
      0 0 0 2px var(--surface-sidebar),
      0 0 0 4px var(--emerald);
    animation: speak 1.4s var(--ease) infinite;
  }
  .avatar.whispering {
    box-shadow:
      0 0 0 2px var(--surface-sidebar),
      0 0 0 4px var(--brand-end);
  }
  .whisper-badge {
    flex: none;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background-color: var(--brand-end);
    color: #fff;
    font-size: 0.625rem;
    font-weight: 700;
    line-height: 1rem;
  }
  .whisper {
    width: 1.5rem;
    height: 1.5rem;
  }
  .whisper.on {
    color: var(--amber);
  }
  .avatar img {

    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .flags {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }
  .flag {
    position: relative;
    display: inline-flex;
    color: var(--text-faint);
  }
  .flag.server {
    color: var(--text-danger);
  }
  .flag.relayed {
    color: var(--text-warning);
  }
  .tap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius-pill);
    background-color: transparent;
    cursor: pointer;
    transition: transform var(--transition);
  }
  .tap:hover {
    transform: scale(1.08);
  }
  .link {
    position: relative;
    width: 0.4375rem;
    height: 0.4375rem;
    border-radius: 50%;
    background-color: var(--status-idle);
  }
  .link.connected {
    background-color: var(--status-online);
  }
  .link.failed {
    background-color: var(--status-dnd);
  }
  .ui-badge.live {
    box-shadow: 0 0 0 0 var(--glow-coral);
    animation: live 2s var(--ease) infinite;
  }
  .more {
    width: 1.5rem;
    height: 1.5rem;
  }
  .watch,
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 2px 0 4px 38px;
  }
  .actions[hidden] {
    display: none;
  }
  .chip {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    font-size: 0.6875rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--transition),
      border-color var(--transition),
      color var(--transition);
  }
  .chip:hover {
    border-color: var(--border-strong);
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .chip[aria-pressed="true"] {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .chip.danger {
    border-color: transparent;
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  .move {
    display: inline-flex;
    gap: 4px;
    min-width: 0;
  }
  select {
    min-width: 0;
    max-width: 7.5rem;
    padding: 3px 6px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-sm);
    background-color: var(--surface-inset);
    color: var(--text-strong);
    font-size: 0.6875rem;
  }
  @keyframes speak {
    0%,
    100% {
      box-shadow:
        0 0 0 2px var(--surface-sidebar),
        0 0 0 4px var(--emerald),
        0 0 0 4px var(--glow-emerald);
    }
    50% {
      box-shadow:
        0 0 0 2px var(--surface-sidebar),
        0 0 0 4px var(--emerald),
        0 0 0 8px transparent;
    }
  }
  @keyframes live {
    0% {
      box-shadow: 0 0 0 0 var(--glow-coral);
    }
    70%,
    100% {
      box-shadow: 0 0 0 5px transparent;
    }
  }
  @media (max-width: 767px) {
    .participants {
      padding-left: 12px;
    }
    .watch,
    .actions {
      padding-left: 12px;
    }
  }
</style>
