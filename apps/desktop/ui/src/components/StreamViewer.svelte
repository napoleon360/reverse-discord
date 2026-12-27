<script lang="ts">
  import type { Id, VideoSource } from "../lib/api";
  import { clipStatus } from "../lib/clipState";
  import { accentColor, avatarPicture, compareIds, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app, dmTitle, findUser, hearsSpeech, inDmCall, selectChannel, streamKey } from "../lib/store";
  import { endCamera, endScreenShare } from "../lib/voiceSession";
  import { ringDmCall } from "../lib/lateActions";
  import { dismissShareAudioNotice } from "../lib/voiceActions";
  import type { VoicePresence } from "../lib/store";
  import { stageFocus, stageOffers, stageOpen, stageView, toggleStage } from "../lib/voiceDock";
  import { showStream } from "../lib/stageActions";
  import type { StageOffer } from "../lib/voiceDock";
  import CinemaStage from "./CinemaStage.svelte";
  import Icon from "./Icon.svelte";
  import CallSeal from "./CallSeal.svelte";
  import VoiceDock from "./VoiceDock.svelte";

  type Props = { call?: Id | null };

  type Seat = { userId: Id; presence: VoicePresence; speaking: boolean };

  let { call = null }: Props = $props();

  const inCall = $derived(call !== null && inDmCall($app, call));
  const shown = $derived(
    inCall || (call === null && !($app.voice.connected && $app.voice.guildId === null)),
  );
  const watchedCount = $derived(shown ? $app.watching.length : 0);
  const offers = $derived(shown ? stageOffers($app) : []);
  const pending = $derived(offers.filter((offer) => !offer.watched));
  const broadcasting = $derived(
    shown && $app.voice.connected && ($app.screenSharing || $app.cameraOn),
  );
  const visible = $derived(inCall || watchedCount > 0 || pending.length > 0 || broadcasting);
  const view = $derived(shown ? stageView($app, $stageFocus) : "none");
  const cinema = $derived(watchedCount > 0 && view === "full");
  const handedToMini = $derived(watchedCount > 0 && view === "mini");
  const stageChannel = $derived(call ?? $app.voice.channelId);
  const seats = $derived.by((): Seat[] => {
    if (!inCall || call === null) {
      return [];
    }
    return Object.entries($app.voiceStates)
      .filter(([, presence]) => presence.channelId === call)
      .map(([userId, presence]) => ({
        userId,
        presence,
        speaking: hearsSpeech($app, userId) && !presence.muted && !presence.serverMuted,
      }))
      .sort((left, right) => compareIds(left.userId, right.userId));
  });
  const alone = $derived(inCall && seats.length <= 1);
  const selfId = $derived($app.user?.id ?? null);
  const place = $derived.by((): string | null => {
    const id = $app.voice.channelId;
    if (call !== null) {
      const conversation = $app.dms.find((entry) => entry.id === call);
      return conversation === undefined ? null : dmTitle($app, conversation);
    }
    return (
      $app.channels.find((entry) => entry.id === id)?.name ??
      $app.channelIndex.find((entry) => entry.id === id)?.name ??
      null
    );
  });
  const summary = $derived.by((): string => {
    if (inCall && watchedCount === 0 && pending.length === 0) {
      return `${seats.length} participant${seats.length > 1 ? "s" : ""}`;
    }
    if (watchedCount > 0) {
      return `${watchedCount} flux regardé${watchedCount > 1 ? "s" : ""}`;
    }
    if (pending.length > 0) {
      return `${pending.length} diffusion${pending.length > 1 ? "s" : ""} en direct`;
    }
    return "Votre diffusion";
  });

  function name(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function picture(userId: Id): string | null {
    return avatarPicture(findUser($app, userId)?.avatar_url, { motion: $motion, hovering: hearsSpeech($app, userId) });
  }

  let ringing = $state(false);

  async function ringAgain(): Promise<void> {
    if (call === null || ringing) {
      return;
    }
    ringing = true;
    await ringDmCall(call);
    ringing = false;
  }

  function invitation(offer: StageOffer): string {
    return offer.source === "screen" ? "partage son écran" : "a allumé sa caméra";
  }

</script>

{#snippet face(userId: Id)}
  {@const portrait = picture(userId)}
  <span
    class="face"
    aria-hidden="true"
    style:background={portrait === null ? accentColor(userId) : undefined}
  >
    {#if portrait}
      <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(name(userId))}
    {/if}
  </span>
{/snippet}

{#snippet offerCard(offer: StageOffer)}
  <li class="offer">
    {@render face(offer.userId)}
    <span class="offer-text">
      <span class="offer-title">
        <strong>{name(offer.userId)}</strong>
        {invitation(offer)}
      </span>
      <span class="offer-note">
        <span class="ui-badge live">LIVE</span>
        <span>Rien ne s'affiche avant votre clic</span>
      </span>
    </span>
    <button
      type="button"
      class="button-primary watch"
      data-testid="stage-watch"
      data-user-id={offer.userId}
      data-source={offer.source}
      aria-label={`Regarder ${offer.source === "screen" ? "l'écran" : "la caméra"} de ${name(offer.userId)}`}
      onclick={() => showStream(offer.userId, offer.source)}
    >
      <Icon name="play" size={16} />
      <span>Regarder</span>
    </button>
  </li>
{/snippet}

{#if shown && $app.screenSharing && $app.shareAudioNotice !== null}
  <p class="share-notice" role="status" data-testid="share-audio-notice">
    <Icon name="volume-off" size={16} />
    <span>{$app.shareAudioNotice}</span>
    <button type="button" class="notice-close" aria-label="Masquer cet avis" title="Masquer" onclick={dismissShareAudioNotice}>
      <Icon name="close" size={14} />
    </button>
  </p>
{/if}

{#if handedToMini}
  <p class="sr-only" role="status" data-testid="stage-in-mini">Le stream continue dans le lecteur réduit.</p>
{:else if cinema}
  <section
    class="viewer cinema"
    class:call={inCall}
    class:paused={$app.voice.suspended === true}
    data-testid={inCall ? "call-stage" : "stream-viewer"}
    data-view="cinema"
    aria-label={inCall ? "Scène de l'appel" : "Scène de diffusion"}
  >
    <CinemaStage channelId={stageChannel} call={inCall} />
  </section>
{:else if visible && $stageOpen}
  <section
    class="viewer"
    class:call={inCall}
    data-testid={inCall ? "call-stage" : "stream-viewer"}
    data-view="stage"
    aria-label={inCall ? "Scène de l'appel" : "Scène de diffusion"}
  >
    <header class="stage-bar">
      <p class="stage-title">
        <Icon name={inCall ? "phone" : "screen"} size={16} />
        <strong>{inCall ? "Appel" : "Scène"}</strong>
        {#if place}
          <span class="stage-place">{place}</span>
        {/if}
      </p>
      <p class="stage-count" data-testid="stage-count">{summary}</p>
      <div class="stage-tools">
        {#if !inCall && $app.voice.connected && $app.voice.guildId !== null && $app.voice.channelId !== null}
          {@const voiceChannelId = $app.voice.channelId}
          <button
            type="button"
            class="stage-button"
            aria-label="Ouvrir le chat du salon vocal"
            aria-pressed={$app.activeChannelId === voiceChannelId}
            title="Chat du salon vocal"
            data-testid="stage-voice-chat"
            onclick={() => void selectChannel(voiceChannelId)}
          >
            <Icon name="message" size={16} />
          </button>
        {/if}
        <button
          type="button"
          class="stage-button"
          aria-label="Replier la scène"
          title="Replier la scène"
          data-testid="stage-collapse"
          onclick={toggleStage}
        >
          <Icon name="chevron-up" size={16} />
        </button>
      </div>
    </header>

    {#if inCall}
      <ul class="seats" data-testid="call-participants" aria-label="Participants de l'appel">
        {#each seats as seat (seat.userId)}
          {@const portrait = picture(seat.userId)}
          {@const badge = $app.soundboard.badges[seat.userId] ?? null}
          <li
            class="seat"
            class:speaking={seat.speaking}
            data-testid="call-participant"
            data-user-id={seat.userId}
            data-speaking={seat.speaking ? "true" : "false"}
          >
            <span class="seat-avatar">
              <span
                class="seat-face"
                class:speaking={seat.speaking}
                aria-hidden="true"
                style:background={portrait === null ? accentColor(seat.userId) : undefined}
              >
                {#if portrait}
                  <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else}
                  {initials(name(seat.userId))}
                {/if}
              </span>
              {#if badge !== null}
                <span class="sound-badge" data-testid="sound-badge" title={`Joue ${badge.name}`}>
                  {#if badge.emoji}{badge.emoji}{:else}<Icon name="volume" size={12} />{/if}
                </span>
              {/if}
            </span>
            <span class="seat-name">
              {name(seat.userId)}{seat.userId === selfId ? " (vous)" : ""}
            </span>
            <span class="seat-flags">
              {#if seat.presence.muted || seat.presence.serverMuted}
                <Icon name="mic-off" size={14} />
                <span class="sr-only">micro coupé</span>
              {/if}
              {#if seat.presence.deafened || seat.presence.serverDeafened}
                <Icon name="headphones-off" size={14} />
                <span class="sr-only">en sourdine</span>
              {/if}
              {#if seat.presence.streaming}
                <span class="ui-badge live">LIVE</span>
              {/if}
              {#if seat.presence.video}
                <span class="ui-badge accent">CAM</span>
              {/if}
              {#if seat.speaking}
                <span class="sr-only">parle</span>
              {/if}
              {#if badge !== null}
                <span class="sr-only">joue {badge.name}</span>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
      {#if alone}
        <p class="waiting" role="status" data-testid="call-waiting">
          <span>En attente des autres participants…</span>
          <button
            type="button"
            class="button-quiet"
            data-testid="call-ring-again"
            disabled={ringing}
            onclick={() => void ringAgain()}
          >
            <Icon name="phone-incoming" size={14} />
            <span>Faire sonner à nouveau</span>
          </button>
        </p>
      {/if}
    {/if}

    {#if pending.length > 0 || broadcasting}
      <ul class="offers hero" data-testid="stage-offers">
        {#each pending as offer (streamKey(offer.userId, offer.source))}
          {@render offerCard(offer)}
        {/each}
        {#if $app.voice.connected && $app.screenSharing}
          <li class="offer own">
            <span class="face glyph" aria-hidden="true"><Icon name="screen-share" size={18} /></span>
            <span class="offer-text">
              <span class="offer-title"><strong>Vous</strong> partagez votre écran</span>
              <span class="offer-note"><span>L'aperçu est dans le dock vocal</span></span>
              {#if $clipStatus?.phase === "recording" && $clipStatus.own}
                <span class="offer-note" data-testid="stage-clip-indicator">
                  <span>Tampon de clips actif : {$clipStatus.seconds} dernières secondes, sur cet appareil</span>
                </span>
              {/if}
            </span>
            <button type="button" class="button-quiet" onclick={() => void endScreenShare(true)}>Arrêter</button>
          </li>
        {/if}
        {#if $app.voice.connected && $app.cameraOn}
          <li class="offer own">
            <span class="face glyph" aria-hidden="true"><Icon name="camera" size={18} /></span>
            <span class="offer-text">
              <span class="offer-title"><strong>Votre caméra</strong> est allumée</span>
              <span class="offer-note"><span>L'aperçu est dans le dock vocal</span></span>
            </span>
            <button type="button" class="button-quiet" onclick={() => void endCamera(true)}>Couper</button>
          </li>
        {/if}
      </ul>
    {/if}

    {#if inCall}
      <div class="call-controls">
        <CallSeal plain />
        <VoiceDock compact />
      </div>
    {/if}
  </section>
{:else if visible}
  <button type="button" class="stage-strip" data-testid="stage-expand" onclick={toggleStage}>
    <Icon name={inCall ? "phone" : "screen"} size={16} />
    <span>{inCall ? "Afficher l'appel" : "Afficher la scène"} · {summary}</span>
    <Icon name="chevron-down" size={16} />
  </button>
{/if}

<style>
  .share-notice {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 8px 12px 0;
    padding: 6px 8px 6px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    font-size: 0.8125rem;
    line-height: 1.4;
  }
  .share-notice span {
    flex: 1;
    min-width: 0;
  }
  .notice-close {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .notice-close:hover {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .notice-close:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .viewer {
    --stage-cap: min(44vh, calc(100vh - 26rem));
    display: flex;
    flex: none;
    flex-direction: column;
    min-height: 0;
    max-height: 74vh;
    margin: 8px 12px 0;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-stage);
    color: var(--stage-text);
    color-scheme: dark;
    box-shadow: var(--shadow-md);
  }
  .stage-bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    padding: 0 12px;
  }
  .stage-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 0;
    color: var(--stage-text);
    font-size: 0.8125rem;
  }
  .stage-place {
    overflow: hidden;
    color: var(--stage-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stage-count {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--stage-text-muted);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stage-tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }
  .viewer.cinema {
    max-height: none;
    border-color: transparent;
    background-color: var(--rcord-surface-stage);
  }
  .stage-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: var(--stage-control);
    color: var(--stage-text);
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition),
      transform var(--transition);
  }
  .stage-button:hover {
    background-color: var(--stage-control-hover);
    color: var(--stage-text);
  }
  .stage-button:active {
    transform: scale(0.94);
  }
  .offers {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 0 12px 12px;
    list-style: none;
  }
  .offers.hero {
    justify-content: center;
    padding: 6px 12px 16px;
  }
  .offer {
    display: flex;
    flex: 1 1 280px;
    align-items: center;
    gap: 10px;
    min-width: 0;
    max-width: 460px;
    padding: 8px 10px;
    border: 1px solid var(--stage-border);
    border-radius: var(--radius-lg);
    background-color: var(--stage-surface);
  }
  .face {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
    box-shadow:
      0 0 0 2px var(--stage-surface),
      0 0 0 4px var(--coral);
  }
  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .face.glyph {
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
    box-shadow: none;
  }
  .offer-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .offer-title {
    overflow: hidden;
    color: var(--stage-text);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .offer-note {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--stage-text-muted);
    font-size: 0.6875rem;
  }
  .offer-note > span:last-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .offer .button-quiet {
    flex: none;
    border-color: var(--stage-border);
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
  }
  .offer .button-quiet:hover:not(:disabled) {
    border-color: var(--stage-border);
    background-color: var(--stage-control-hover);
    color: var(--stage-text);
  }
  .watch {
    flex: none;
  }
  .seats {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    justify-content: center;
    gap: 14px;
    margin: 0;
    padding: 8px 12px 12px;
    list-style: none;
  }
  .seat {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 6.5rem;
    min-width: 0;
  }
  .seat-avatar {
    position: relative;
    display: flex;
  }
  .sound-badge {
    position: absolute;
    right: -4px;
    bottom: -4px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border: 2px solid var(--stage-surface);
    border-radius: 50%;
    background-color: var(--bg-floating);
    font-size: 0.875rem;
    animation: sound-pop 0.9s var(--ease) infinite alternate;
  }
  @keyframes sound-pop {
    from {
      transform: scale(1);
    }
    to {
      transform: scale(1.18);
    }
  }
  .seat-face {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 4rem;
    height: 4rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 1.125rem;
    font-weight: 700;
    box-shadow: 0 0 0 3px transparent;
    transition: box-shadow var(--transition);
  }
  .seat-face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .seat-face.speaking {
    box-shadow:
      0 0 0 3px var(--surface-stage),
      0 0 0 6px var(--emerald);
    animation: speak 1.4s var(--ease) infinite;
  }
  .seat-name {
    max-width: 100%;
    overflow: hidden;
    color: var(--stage-text);
    font-size: 0.8125rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .seat-flags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 1rem;
    color: var(--stage-text-muted);
  }
  .waiting {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 10px;
    margin: 0;
    padding: 0 12px 10px;
    color: var(--stage-text-muted);
    font-size: 0.8125rem;
  }
  .waiting .button-quiet {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-color: var(--stage-border);
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
  }
  .call-controls {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 8px 12px 12px;
    border-top: 1px solid var(--stage-border);
  }
  .call-controls > :global(*) {
    max-width: 100%;
  }
  @keyframes speak {
    0%,
    100% {
      box-shadow:
        0 0 0 3px var(--surface-stage),
        0 0 0 6px var(--emerald);
    }
    50% {
      box-shadow:
        0 0 0 3px var(--surface-stage),
        0 0 0 4px var(--emerald);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .seat-face.speaking,
    .sound-badge {
      animation: none;
    }
  }
  .stage-strip {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 2rem;
    margin: 8px 12px 0;
    padding: 4px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-stage);
    color: var(--stage-text);
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .stage-strip:hover {
    background-color: var(--stage-surface);
  }
  @media (max-width: 767px) {
    .viewer {
      --stage-cap: 46vh;
    }
    .stage-button {
      width: 44px;
      height: 44px;
    }
    .offer {
      flex-wrap: wrap;
    }
    .offer-title,
    .offer-note > span:last-child {
      white-space: normal;
    }
    .stage-strip {
      min-height: 44px;
      margin: 6px 8px 0;
    }
    .viewer {
      margin: 6px 8px 0;
    }
    .viewer.cinema.paused:not(:has(:global(.fullscreen))) {
      display: none;
    }
  }
</style>
