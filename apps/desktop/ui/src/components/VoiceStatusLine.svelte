<script lang="ts">
  import { tick } from "svelte";
  import { channelPermissions } from "../lib/api";
  import type { Channel } from "../lib/api";
  import { saveVoiceStatus } from "../lib/channelTools";
  import { VOICE_STATUS_MAX, VOICE_STATUS_SUGGESTIONS, voiceStatusIssue } from "../lib/channelTexts";
  import { MANAGE_CHANNELS, SPEAK, grantsAny } from "../lib/permissions";
  import Icon from "./Icon.svelte";

  type Props = { channel: Channel; editable: boolean; seated: boolean; manages?: boolean };

  let { channel, editable, seated, manages = false }: Props = $props();

  let editing = $state(false);
  let draft = $state("");
  let failure = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);
  let speaks = $state<boolean | null>(null);
  let checkedFor: string | null = null;

  const issue = $derived(voiceStatusIssue(draft));
  const allowed = $derived(editable && (!seated || manages || speaks !== false));

  $effect(() => {
    const id = channel.id;
    if (!editable || !seated || manages || checkedFor === id) {
      return;
    }
    checkedFor = id;
    speaks = null;
    channelPermissions(id)
      .then((found) => {
        if (checkedFor === id) {
          speaks = grantsAny(found.permissions, SPEAK | MANAGE_CHANNELS);
        }
      })
      .catch(() => {
        if (checkedFor === id) {
          speaks = null;
        }
      });
  });

  async function begin(): Promise<void> {
    failure = null;
    draft = channel.voice_status ?? "";
    editing = true;
    await tick();
    field?.focus();
  }

  async function store(value: string): Promise<void> {
    const problem = voiceStatusIssue(value);
    if (problem !== null) {
      failure = problem;
      return;
    }
    const saved = await saveVoiceStatus(channel.id, value.trim());
    if (saved.ok) {
      editing = false;
      failure = null;
    } else {
      failure = saved.error;
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    await store(draft);
  }

  function leaving(event: FocusEvent): void {
    const next = event.relatedTarget;
    if (next instanceof Node && (event.currentTarget as HTMLElement).contains(next)) {
      return;
    }
    if (failure === null) {
      editing = false;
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
  <form class="status-editor" data-rcord-protected="compose" data-rcord-target="Statut du salon, visible de tous" onsubmit={(event) => void submit(event)} onfocusout={leaving}>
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
    />
    <span class="count" aria-hidden="true">{[...draft].length}/{VOICE_STATUS_MAX}</span>
    <div class="suggestions" role="group" aria-label="Suggestions de statut" data-testid="channel-voice-status-suggestions">
      {#each VOICE_STATUS_SUGGESTIONS as suggestion (suggestion)}
        <button
          type="button"
          class="chip"
          data-testid="channel-voice-status-suggestion"
          onkeydown={onKey}
          onclick={() => void store(suggestion)}
        >
          {suggestion}
        </button>
      {/each}
      {#if channel.voice_status}
        <button
          type="button"
          class="chip clear"
          data-testid="channel-voice-status-clear"
          onkeydown={onKey}
          onclick={() => void store("")}
        >
          Effacer
        </button>
      {/if}
    </div>
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
  </form>
{:else if channel.voice_status}
  <button
    type="button"
    class="voice-status"
    disabled={!allowed}
    title={allowed ? "Modifier le statut du salon" : channel.voice_status}
    data-testid="channel-voice-status"
    onclick={() => void begin()}
  >
    <span>{channel.voice_status}</span>
    {#if allowed}
      <Icon name="pencil" size={12} />
    {/if}
  </button>
{:else if allowed && seated}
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
  .suggestions {
    display: flex;
    flex-basis: 100%;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    min-height: 1.5rem;
    padding: 0 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 999px;
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.6875rem;
    cursor: pointer;
  }
  .chip:hover,
  .chip:focus-visible {
    border-color: var(--rcord-accent);
    color: var(--text-strong);
  }
  .chip.clear {
    color: var(--text-danger);
  }
  .error {
    flex-basis: 100%;
    margin: 0;
    color: var(--text-danger);
    font-size: 0.6875rem;
  }
</style>
