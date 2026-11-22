<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { formatSlowmode } from "../lib/channelSettings";
  import { uiIntent } from "../lib/contextMenu";
  import { MANAGE_CHANNELS, grants } from "../lib/permissions";
  import { app, guildPermissions } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id; onclose: () => void };

  let { channelId, onclose }: Props = $props();

  const channel = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const canEdit = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));

  $effect(() => {
    if (channel === null) {
      onclose();
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  function edit(): void {
    uiIntent.set({ kind: "channel-edit", channelId });
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer le sujet du salon" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="channel-topic-title"
    data-testid="channel-topic-dialog"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="hash" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="channel-topic-title">{channel?.name ?? ""}</h2>
        <p class="ui-dialog-subtitle">Sujet du salon</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      <p class="topic" data-testid="channel-topic-text">{channel?.topic ?? ""}</p>
      {#if (channel?.slowmode_secs ?? 0) > 0}
        <p class="ui-hint">
          Mode lent : un message toutes les {formatSlowmode(channel?.slowmode_secs ?? 0)}.
        </p>
      {/if}
    </div>
    {#if canEdit}
      <footer class="ui-dialog-foot">
        <button type="button" class="button-quiet" data-testid="channel-topic-edit" onclick={edit}>
          Modifier le salon
        </button>
      </footer>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  .topic {
    margin: 0 0 8px;
    color: var(--text-normal);
    font-size: 0.9375rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
</style>
