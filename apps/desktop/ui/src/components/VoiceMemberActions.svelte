<script lang="ts">
  import type { Channel, Id } from "../lib/api";
  import { moderateVoice, openProfile } from "../lib/store";
  import type { VoiceModerationRights } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Member = {
    id: Id;
    name: string;
    serverMuted: boolean;
    serverDeafened: boolean;
    suppressed?: boolean;
    rights: VoiceModerationRights;
  };

  type Props = { participant: Member; destinations: Channel[] };

  let { participant, destinations }: Props = $props();

  let chosen = $state<Id | null>(null);

  const silencedByModerator = $derived(participant.serverMuted && participant.suppressed !== true);

  const target = $derived(
    chosen !== null && destinations.some((entry) => entry.id === chosen) ? chosen : (destinations[0]?.id ?? null),
  );

  function move(): void {
    if (target !== null) {
      void moderateVoice(participant.id, { channel_id: target });
    }
  }
</script>

<div class="actions">
  <button
    type="button"
    class="chip"
    onclick={(event) => openProfile(participant.id, event.clientX, event.clientY, undefined, event.currentTarget)}
  >
    <Icon name="user" size={14} />
    <span>Profil et volume</span>
  </button>
  {#if participant.rights.mute}
    <button
      type="button"
      class="chip"
      data-testid="moderate-mute"
      aria-pressed={silencedByModerator}
      onclick={() => void moderateVoice(participant.id, { server_mute: !silencedByModerator })}
    >
      <Icon name={silencedByModerator ? "mic" : "mic-off"} size={14} />
      <span>{silencedByModerator ? "Rétablir le micro" : "Couper le micro (serveur)"}</span>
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
      <span>{participant.serverDeafened ? "Rétablir le casque" : "Couper le casque (serveur)"}</span>
    </button>
  {/if}
  {#if participant.rights.move && destinations.length > 0}
    <span class="move">
      <RcordSelect
        testid="moderate-move-target"
        label={`Salon de destination pour ${participant.name}`}
        compact
        block={false}
        value={target ?? ""}
        options={destinations.map((entry) => ({ value: entry.id, label: entry.name }))}
        onchange={(value) => (chosen = value)}
      />
      <button type="button" class="chip" data-testid="moderate-move" onclick={move}>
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

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 2px 0 4px 38px;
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
  .move :global(.rcord-select) {
    max-width: 7.5rem;
  }
  @media (max-width: 767px) {
    .actions {
      padding-left: 12px;
    }
  }
</style>
