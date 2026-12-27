<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Id } from "../lib/api";
  import { currentEncryption, sampleLinks } from "../lib/voiceDiagnostics";
  import type { LinkSample } from "../lib/voiceDiagnostics";
  import type { PingSample, VoiceStatus } from "../lib/voicePopover";
  import { outboundLoss, ratesBetween, readCounters } from "../lib/voiceStats";
  import type { EncryptionStatus, StatsCounters, StatsRates } from "../lib/voiceStats";
  import { sealState } from "../lib/sealView";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";
  import VoiceConnectionTab from "./VoiceConnectionTab.svelte";
  import VoiceStreamStats from "./VoiceStreamStats.svelte";
  import VoicePrivacyTab from "./VoicePrivacyTab.svelte";
  import VoiceParticipants from "./VoiceParticipants.svelte";

  type Props = {
    history: PingSample[];
    status: VoiceStatus;
    place: string;
    rosterId: Id | null;
    proofTurn?: number;
    onvoicesettings: () => void;
  };

  type Tab = "connection" | "privacy";

  const loadInvite = () => import("./VoiceInvitePicker.svelte");

  const SAMPLE_MS = 1_000;
  const LOSS_WINDOW = 5;

  let { history, status, place, rosterId, proofTurn = 0, onvoicesettings }: Props = $props();

  let tab = $state<Tab>("connection");
  let inviting = $state(false);
  let samples = $state<LinkSample[]>([]);
  let rates = $state<StatsRates | null>(null);
  let lossOut = $state<number | null>(null);
  let audioCodec = $state<string | null>(null);
  let videoCodec = $state<string | null>(null);
  let sampled = $state(false);
  let now = $state(Date.now());
  let recent: StatsCounters[] = [];
  let timer: ReturnType<typeof setInterval> | null = null;
  let busy = false;

  $effect(() => {
    if (proofTurn > 0) {
      tab = "privacy";
    }
  });

  const encryption = $derived.by((): EncryptionStatus => {
    void $app.voice;
    void $app.watching;
    void $app.screenSharing;
    void $app.cameraOn;
    void $sealState;
    return currentEncryption(samples);
  });
  const inviteChannel = $derived(
    $app.voice.connected && $app.voice.guildId !== null ? $app.voice.channelId : null,
  );

  async function sample(): Promise<void> {
    now = Date.now();
    if (busy) {
      return;
    }
    busy = true;
    try {
      const read = await sampleLinks();
      samples = read;
      sampled = true;
      if (read.length === 0) {
        recent = [];
        rates = null;
        lossOut = null;
        audioCodec = null;
        videoCodec = null;
        return;
      }
      const next = readCounters(
        read.map((entry) => entry.stats),
        performance.now(),
      );
      const previous = recent[recent.length - 1];
      rates = previous === undefined ? rates : ratesBetween(previous, next);
      recent = [...recent, next].slice(-(LOSS_WINDOW + 1));
      lossOut = recent.length > 1 ? outboundLoss(recent[0], next) : null;
      audioCodec = next.audioCodec;
      videoCodec = next.videoCodec;
    } finally {
      busy = false;
    }
  }

  function select(next: Tab): void {
    tab = next;
  }

  function onTabKey(event: KeyboardEvent): void {
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      const next: Tab = tab === "connection" ? "privacy" : "connection";
      tab = next;
      document.getElementById(`voice-tab-${next}`)?.focus();
    }
  }

  onMount(() => {
    void sample();
    timer = setInterval(() => void sample(), SAMPLE_MS);
  });

  onDestroy(() => {
    if (timer !== null) {
      clearInterval(timer);
    }
  });
</script>

<div class="summary">
  <span class="state {status.tone}">{status.label}</span>
  <span class="place" title={place}>{place}</span>
</div>

<div class="tabs" role="tablist" aria-label="Détails de la connexion vocale">
  <button
    type="button"
    id="voice-tab-connection"
    role="tab"
    class="tab"
    aria-selected={tab === "connection"}
    aria-controls="voice-panel-connection"
    tabindex={tab === "connection" ? 0 : -1}
    data-testid="voice-tab-connection"
    onclick={() => select("connection")}
    onkeydown={onTabKey}
  >
    <Icon name="signal" size={14} />
    <span>Connexion</span>
  </button>
  <button
    type="button"
    id="voice-tab-privacy"
    role="tab"
    class="tab"
    aria-selected={tab === "privacy"}
    aria-controls="voice-panel-privacy"
    tabindex={tab === "privacy" ? 0 : -1}
    data-testid="voice-tab-privacy"
    onclick={() => select("privacy")}
    onkeydown={onTabKey}
  >
    <Icon name="shield" size={14} />
    <span>Confidentialité</span>
  </button>
</div>

{#if tab === "connection"}
  <div id="voice-panel-connection" role="tabpanel" aria-labelledby="voice-tab-connection" class="panel" data-testid="voice-panel-connection">
    <VoiceConnectionTab
      {history}
      {now}
      {samples}
      {rates}
      {lossOut}
      {audioCodec}
      {videoCodec}
      {sampled}
      {encryption}
    />
    <VoiceStreamStats />
    {#if inviteChannel !== null}
      <div class="invite">
        <button
          type="button"
          class="button-secondary ui-compact"
          aria-expanded={inviting}
          data-testid="voice-invite-open"
          onclick={() => (inviting = !inviting)}
        >
          <Icon name="phone-incoming" size={14} />
          <span>{inviting ? "Fermer" : "Inviter au vocal"}</span>
        </button>
        {#if inviting}
          {#await loadInvite() then loaded}
            {@const VoiceInvitePicker = loaded.default}
            <VoiceInvitePicker channelId={inviteChannel} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Invitation indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}
      </div>
    {/if}
    {#if rosterId !== null}
      <div class="roster">
        <p class="key">Dans le salon</p>
        <VoiceParticipants channelId={rosterId} />
      </div>
    {/if}
  </div>
{:else}
  <div id="voice-panel-privacy" role="tabpanel" aria-labelledby="voice-tab-privacy" class="panel" data-testid="voice-panel-privacy">
    <VoicePrivacyTab {samples} {encryption} {onvoicesettings} />
  </div>
{/if}

<footer class="lock {encryption.tone}" data-testid="voice-encryption" data-tone={encryption.tone} title={encryption.detail}>
  <Icon name={encryption.tone === "ok" ? "lock" : encryption.tone === "pending" ? "hourglass" : "alert"} size={14} />
  <span class="lock-label" data-testid="voice-encryption-label">{encryption.label}</span>
</footer>

<style>
  .summary {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .state {
    color: var(--rcord-text-success);
    font-size: var(--rcord-font-size-md);
    font-weight: 700;
  }
  .state.pending {
    color: var(--rcord-text-warning);
  }
  .state.bad {
    color: var(--rcord-text-danger);
  }
  .place {
    overflow: hidden;
    color: var(--rcord-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  .tab {
    display: inline-flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 28px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--rcord-radius-xs);
    background-color: transparent;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .tab:hover {
    color: var(--rcord-text-strong);
  }
  .tab[aria-selected="true"] {
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-strong);
    box-shadow: var(--rcord-elevation-1);
  }
  .tab:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .invite {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .invite > button {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .roster {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .roster :global(.participants) {
    padding-left: 0;
  }
  .key {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  .lock {
    position: sticky;
    bottom: -12px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 -12px -12px;
    padding: 8px 12px;
    border-top: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
  }
  .lock.ok {
    background-color: color-mix(in srgb, var(--rcord-status-online) 14%, var(--rcord-bg-floating));
    color: var(--rcord-text-success);
  }
  .lock.warn {
    background-color: color-mix(in srgb, var(--rcord-status-idle) 14%, var(--rcord-bg-floating));
    color: var(--rcord-text-warning);
  }
  .lock.bad {
    background-color: color-mix(in srgb, var(--rcord-status-dnd) 14%, var(--rcord-bg-floating));
    color: var(--rcord-text-danger);
  }
  .lock-label {
    min-width: 0;
  }
</style>
