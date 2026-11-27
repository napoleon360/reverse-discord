<script lang="ts">
  import { tick } from "svelte";
  import type { Channel } from "../lib/api";
  import { saveVoiceStatus } from "../lib/channelTools";
  import { VOICE_STATUS_MAX, voiceStatusIssue } from "../lib/channelTexts";
  import Icon from "./Icon.svelte";

  type Props = { channel: Channel; editable: boolean; seated: boolean };

  let { channel, editable, seated }: Props = $props();

  let editing = $state(false);
  let draft = $state("");
  let failure = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);

  const issue = $derived(voiceStatusIssue(draft));

  async function begin(): Promise<void> {
    failure = null;
    draft = channel.voice_status ?? "";
    editing = true;
    await tick();
    field?.focus();
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (issue !== null) {
      failure = issue;
      return;
    }
    const saved = await saveVoiceStatus(channel.id, draft);
    if (saved.ok) {
      editing = false;
    } else {
      failure = saved.error;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      editing = false;
      failure = null;
    }
  }
</script>

{#if editing}
  <form class="status-editor" onsubmit={(event) => void submit(event)}>
    <input
      class="ui-field"
      type="text"
      bind:this={field}
      bind:value={draft}
      maxlength={VOICE_STATUS_MAX}
      placeholder="En ranked, Chill musique…"
      aria-label={`Statut de ${channel.name}`}
      data-testid="channel-voice-status-input"
      onkeydown={onKey}
      onblur={() => (failure === null ? (editing = false) : undefined)}
    />
    <span class="count" aria-hidden="true">{[...draft].length}/{VOICE_STATUS_MAX}</span>
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
  </form>
{:else if channel.voice_status}
  <button
    type="button"
    class="voice-status"
    disabled={!editable}
    title={editable ? "Modifier le statut du salon" : channel.voice_status}
    data-testid="channel-voice-status"
    onclick={() => void begin()}
  >
    <span>{channel.voice_status}</span>
    {#if editable}
      <Icon name="pencil" size={12} />
    {/if}
  </button>
{:else if editable && seated}
  <button type="button" class="voice-status placeholder" data-testid="channel-voice-status-set" onclick={() => void begin()}>
    <Icon name="pencil" size={12} />
    <span>Définir un statut</span>
  </button>
{/if}

<style>
  .voice-status {
    display: flex;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    max-width: calc(100% - 30px);
    margin: 0 0 2px 30px;
    padding: 1px 6px;
    border: 0;
    border-radius: var(--radius-xs);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-align: left;
    cursor: pointer;
  }
  .voice-status span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .voice-status:disabled {
    cursor: default;
  }
  .voice-status:not(:disabled):hover {
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .voice-status.placeholder {
    color: var(--text-faint);
    font-style: italic;
  }
  .status-editor {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin: 2px 0 4px 30px;
  }
  .status-editor input {
    flex: 1;
    min-width: 0;
    height: 1.75rem;
    font-size: 0.75rem;
  }
  .count {
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
  }
  .error {
    flex-basis: 100%;
    margin: 0;
    color: var(--text-danger);
    font-size: 0.6875rem;
  }
</style>
