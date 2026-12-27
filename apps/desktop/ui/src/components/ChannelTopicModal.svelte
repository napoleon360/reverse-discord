<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { formatSlowmode } from "../lib/channelSettings";
  import { topicSegments } from "../lib/channelTexts";
  import { channelGlyph } from "../lib/channelView";
  import { uiIntent } from "../lib/contextMenu";
  import { inviteCover } from "../lib/inviteCover";
  import { MANAGE_CHANNELS, grants } from "../lib/permissions";
  import { app, guildPermissions } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id; onclose: () => void };

  let { channelId, onclose }: Props = $props();

  const channel = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const canEdit = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));
  const segments = $derived(topicSegments(channel?.topic ?? ""));
  const links = $derived(segments.filter((segment) => segment.href !== null).length);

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
      <span class="ui-dialog-mark" aria-hidden="true">
        <Icon name={channel === null ? "hash" : channelGlyph(channel)} size={20} />
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="channel-topic-title">{channel?.name ?? ""}</h2>
        <p class="ui-dialog-subtitle">
          {channel?.is_announcement ? "Description du salon d'annonces" : "Description du salon"}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      <p class="topic" data-testid="channel-topic-text">
        {#each segments as segment, index (index)}
          {#if segment.href !== null}
            {@const cover = inviteCover(segment.href, segment.text, $streamer.hideInvites)}
            <a
              href={cover.href ?? segment.href}
              data-rcord-sensitive={cover.mark}
              target="_blank"
              rel="noopener noreferrer nofollow"
              data-testid="channel-topic-link"
              onclick={cover.follow}
              onauxclick={cover.follow}>{segment.text}</a
            >
          {:else}
            {segment.text}
          {/if}
        {/each}
      </p>
      {#if links > 0}
        <p class="ui-hint">Les liens s'ouvrent dans un nouvel onglet.</p>
      {/if}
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
    width: min(560px, 100%);
  }
  .topic {
    max-height: min(60vh, 480px);
    margin: 0 0 8px;
    overflow-y: auto;
    color: var(--text-normal);
    font-size: 0.9375rem;
    line-height: 1.55;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .topic a {
    color: var(--text-link);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .topic a:hover {
    text-decoration-thickness: 2px;
  }
</style>
