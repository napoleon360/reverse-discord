<script lang="ts">
  import type { Snippet } from "svelte";
  import type { ChannelKind, Id } from "../lib/api";
  import { MANAGE_CHANNELS, grants } from "../lib/permissions";
  import {
    addChannel,
    app,
    guildPermissions,
    makeInvite,
    selectChannel,
    selectVoiceChannel,
  } from "../lib/store";

  type Props = {
    participants?: Snippet<[Id]>;
    onroles?: () => void;
  };

  let { participants, onroles }: Props = $props();

  let name = $state("");
  let kind = $state<ChannelKind>("text");
  let busy = $state(false);
  let invite = $state<{ guildId: string; code: string } | null>(null);

  const guild = $derived($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null);
  const textChannels = $derived($app.channels.filter((channel) => channel.kind === "text"));
  const voiceChannels = $derived($app.channels.filter((channel) => channel.kind === "voice"));
  const inviteCode = $derived(
    invite !== null && invite.guildId === $app.activeGuildId ? invite.code : null,
  );
  const canCreate = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const channelName = name.trim();
    if (channelName === "" || busy) {
      return;
    }
    busy = true;
    const created = await addChannel(channelName, kind);
    busy = false;
    if (created) {
      name = "";
    }
  }

  async function createInvite(): Promise<void> {
    const guildId = $app.activeGuildId;
    if (guildId === null || busy) {
      return;
    }
    busy = true;
    const code = await makeInvite();
    busy = false;
    invite = code === null ? null : { guildId, code };
  }
</script>

<nav class="channels">
  {#if guild}
    <header>
      <h2>{guild.name}</h2>
      <span class="header-actions">
        <button type="button" class="small secondary" onclick={() => onroles?.()}>Rôles</button>
        <button type="button" class="small" disabled={busy} onclick={() => void createInvite()}>
          Inviter
        </button>
      </span>
    </header>
    {#if inviteCode}
      <p class="invite">Code : <code>{inviteCode}</code></p>
    {/if}

    <h3>Salons textuels</h3>
    <ul>
      {#each textChannels as channel (channel.id)}
        <li>
          <button
            type="button"
            class="channel"
            class:active={channel.id === $app.activeChannelId}
            aria-current={channel.id === $app.activeChannelId ? "page" : undefined}
            onclick={() => void selectChannel(channel.id)}
          >
            # {channel.name}
          </button>
        </li>
      {:else}
        <li class="empty">Aucun salon textuel</li>
      {/each}
    </ul>

    <h3>Salons vocaux</h3>
    <ul>
      {#each voiceChannels as channel (channel.id)}
        <li>
          <button
            type="button"
            class="channel"
            class:active={channel.id === $app.voiceChannelId}
            aria-pressed={channel.id === $app.voiceChannelId}
            onclick={() => selectVoiceChannel(channel.id)}
          >
            🔊 {channel.name}
          </button>
          {@render participants?.(channel.id)}
        </li>
      {:else}
        <li class="empty">Aucun salon vocal</li>
      {/each}
    </ul>

    {#if canCreate}
      <form onsubmit={create}>
        <label>
          Nouveau salon
          <input type="text" bind:value={name} placeholder="nom-du-salon" maxlength="64" />
        </label>
        <label>
          Type
          <select bind:value={kind}>
            <option value="text">Textuel</option>
            <option value="voice">Vocal</option>
          </select>
        </label>
        <button type="submit" disabled={busy || name.trim() === ""}>Créer le salon</button>
      </form>
    {/if}
  {:else if $app.user}
    <p class="empty">Créez ou rejoignez un serveur pour commencer.</p>
  {:else}
    <p class="empty">Connectez-vous pour voir vos salons.</p>
  {/if}
</nav>

<style>
  .channels {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    padding: 12px;
    background: #2b2d31;
    overflow-y: auto;
  }
  .header-actions {
    display: flex;
    flex: none;
    gap: 4px;
  }
  .small.secondary {
    background: #4e5058;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h3 {
    margin: 8px 0 0;
    color: #949ba4;
    font-size: 11px;
    text-transform: uppercase;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .channel {
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #b5bac1;
    text-align: left;
    cursor: pointer;
  }
  .channel.active {
    background: #404249;
    color: #fff;
  }
  .empty {
    color: #949ba4;
    font-size: 13px;
  }
  .invite {
    margin: 0;
    font-size: 12px;
    word-break: break-all;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 12px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
  }
  input,
  select {
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
    color: #f2f3f5;
  }
  form button,
  .small {
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  form button:disabled,
  .small:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
