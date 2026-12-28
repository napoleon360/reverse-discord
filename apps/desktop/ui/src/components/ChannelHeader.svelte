<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Channel, Id } from "../lib/api";
  import { channelGlyph } from "../lib/channelView";
  import { headerFit } from "../lib/headerFit";
  import { threadPanel, topicsPanel, whiteboardPanel } from "../lib/panels";
  import { app } from "../lib/store";
  import { summarizedChannel } from "../lib/summaryRules";
  import Icon from "./StartIcon.svelte";
  import InboxButton from "./InboxButton.svelte";

  type Props = {
    channel: Channel | null;
    membersHidden: boolean;
    channelMuted: boolean;
    search: Snippet;
    ontopic: (channelId: Id) => void;
    onthreads: () => void;
    onpins: () => void;
    ontopics: () => void;
    onmembers: () => void;
    onnotifications: () => void;
    onfollow: (channelId: Id) => void;
  };

  let {
    channel,
    membersHidden,
    channelMuted,
    search,
    ontopic,
    onthreads,
    onpins,
    ontopics,
    onmembers,
    onnotifications,
    onfollow,
  }: Props = $props();

  let truncated = $state(false);

  const summarized = $derived(summarizedChannel(channel, $app.guilds));

  const subtitle = $derived(
    channel === null ? "" : channel.kind === "voice" ? (channel.voice_status ?? "") : (channel.topic ?? ""),
  );

  function measured(node: HTMLElement, text: string) {
    let shown = text;
    const check = (): void => {
      truncated = shown !== "" && node.scrollWidth > node.clientWidth + 1;
    };
    const observer = new ResizeObserver(check);
    observer.observe(node);
    check();
    return {
      update(next: string) {
        shown = next;
        check();
      },
      destroy: () => observer.disconnect(),
    };
  }
</script>

<header
  class="chat-header ui-glass"
  data-testid="channel-header"
  use:headerFit={`${channel?.id ?? ""}|${channel?.is_announcement === true}|${summarized}|${subtitle !== ""}`}
>
  <h2 class:grow={subtitle === ""}>
    {#if channel}
      <span class="sigil" aria-hidden="true"><Icon name={channelGlyph(channel)} size={20} /></span><span
        class="sr-only">{channel.kind === "voice" ? "Chat vocal " : "# "}</span
      >{channel.name}
    {:else}
      Aucun salon
    {/if}
  </h2>
  {#if channel && subtitle !== ""}
    {#if channel.kind === "voice"}
      <p class="topic status" data-testid="header-voice-status" use:measured={subtitle}>{subtitle}</p>
    {:else}
      <button
        type="button"
        class="topic"
        class:truncated
        title={truncated ? "Lire le sujet en entier" : "Ouvrir le sujet du salon"}
        aria-label={`Sujet du salon : ${subtitle}`}
        data-testid="channel-topic"
        use:measured={subtitle}
        onclick={() => ontopic(channel.id)}
      >
        {subtitle}
      </button>
    {/if}
  {/if}
  {#if channel?.is_announcement}
    <button
      type="button"
      class="follow"
      title="Suivre ce salon d'annonces depuis un autre serveur"
      data-testid="channel-follow"
      onclick={() => onfollow(channel.id)}
    >
      <Icon name="megaphone" size={16} />
      <span>Suivre</span>
    </button>
  {/if}
  {#if channel?.public_web}
    {#await import("./PublicMark.svelte")}
      <span>Public sur le web</span>
    {:then loaded}
      <loaded.default {channel} compact />
    {:catch}
      <span>Public sur le web</span>
    {/await}
  {/if}
  <div class="search-slot">{@render search()}</div>
  <button
    type="button"
    class="icon-button header-button"
    title="Fils de discussion"
    aria-label="Fils de discussion"
    aria-pressed={$threadPanel !== null}
    data-testid="open-threads"
    disabled={channel === null || channel.kind === "voice"}
    onclick={onthreads}
  >
    <Icon name="thread" size={18} />
  </button>
  <button
    type="button"
    class="icon-button header-button"
    title="Messages épinglés"
    aria-label="Messages épinglés"
    aria-pressed={$app.pinsOpen}
    disabled={channel === null}
    onclick={onpins}
  >
    <Icon name="pin" size={18} />
  </button>
  {#if summarized}
    <button
      type="button"
      class="icon-button header-button"
      title="Sujets récents, résumés par l'IA de l'instance"
      aria-label="Sujets récents : ce salon est résumé par l'IA de l'instance"
      aria-pressed={$topicsPanel !== null}
      data-testid="open-topics"
      onclick={ontopics}
    >
      <Icon name="sparkle" size={18} />
    </button>
  {/if}
  <button
    type="button"
    class="icon-button header-button"
    title="Tableau blanc"
    aria-label="Tableau blanc collaboratif"
    data-testid="open-whiteboard"
    disabled={channel === null}
    onclick={() =>
      channel !== null &&
      whiteboardPanel.set({ channelId: channel.id, dmId: null, guildId: channel.guild_id, title: `#${channel.name}` })}
  >
    <Icon name="pencil" size={18} />
  </button>
  <button
    type="button"
    class="icon-button header-button member-toggle"
    title={membersHidden ? "Afficher la liste des membres" : "Masquer la liste des membres"}
    aria-label={membersHidden ? "Afficher la liste des membres" : "Masquer la liste des membres"}
    aria-pressed={!membersHidden}
    aria-controls="members-drawer"
    data-testid="toggle-member-list"
    onclick={onmembers}
  >
    <Icon name="users" size={18} />
  </button>
  <button
    type="button"
    class="icon-button header-button"
    class:muted={channelMuted}
    title="Notifications du salon"
    aria-label={channel === null
      ? "Notifications du salon"
      : `Notifications du salon ${channel.name}${channelMuted ? ", en sourdine" : ""}`}
    data-testid="open-channel-notifications"
    disabled={channel === null}
    onclick={onnotifications}
  >
    <Icon name={channelMuted ? "bell-off" : "bell"} size={18} />
  </button>
  <span class="plugin-slot" data-plugin-slot="toolbar"></span>
  <InboxButton />
</header>

<style>
  .plugin-slot {
    display: contents;
  }
  .chat-header {
    position: relative;
    z-index: 3;
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    min-height: var(--header-height);
    margin: 8px 12px 0;
    padding: 0 8px 0 14px;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .chat-header h2 {
    position: relative;
    flex: 0 1 auto;
    min-width: 80px;
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 1rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 1.5;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sigil {
    display: inline-flex;
    margin-right: 6px;
    color: var(--text-faint);
    vertical-align: -0.25em;
  }
  .topic {
    flex: 1 1 auto;
    min-width: 0;
    margin: 0;
    padding: 2px 8px;
    overflow: hidden;
    border: 0;
    border-left: 1px solid var(--border-muted);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
    line-height: 1.5;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button.topic {
    cursor: pointer;
  }
  button.topic:hover,
  button.topic:focus-visible {
    color: var(--text-strong);
  }
  .topic.status {
    font-style: italic;
  }
  .follow {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 1.875rem;
    padding: 0 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--bg-hover);
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
    transition: border-color var(--transition);
  }
  .follow:hover {
    border-color: var(--brand);
  }
  .chat-header h2.grow {
    flex: 1;
  }
  .header-button[aria-pressed="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .header-button.muted {
    color: var(--text-warning);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .search-slot {
    display: flex;
    flex: none;
    min-width: 0;
  }
  @media (min-width: 768px) {
    .chat-header:global(.narrow) {
      flex-wrap: wrap;
      row-gap: 4px;
      padding-block: 6px;
    }
    .chat-header:global(.narrow) .topic {
      flex-basis: 0;
    }
    .chat-header:global(.narrow) .search-slot {
      order: 10;
      flex: 1 0 100%;
    }
    .chat-header:global(.narrow) .search-slot > :global(*) {
      flex: 1;
      width: auto;
    }
  }
  @media (max-width: 767px) {
    .chat-header {
      flex-wrap: wrap;
      gap: 4px;
      min-height: 0;
      margin: 6px 8px 0;
      padding: 4px 6px;
    }
    .search-slot {
      order: 10;
      flex: 1 0 100%;
    }
    .member-toggle,
    .follow span {
      display: none;
    }
    .chat-header h2 {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
    .header-button {
      width: 44px;
      height: 44px;
    }
  }
</style>
