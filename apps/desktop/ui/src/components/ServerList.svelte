<script lang="ts">
  import { safeHttpUrl } from "../lib/markdown";
  import {
    acceptInvite,
    addGuild,
    app,
    guildBadge,
    scopeMuted,
    selectGuild,
    showHome,
    totalDmUnread,
  } from "../lib/store";

  let panelOpen = $state(false);
  let guildName = $state("");
  let inviteCode = $state("");
  let busy = $state(false);
  let addButton = $state<HTMLButtonElement | null>(null);

  function onKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !panelOpen) {
      return;
    }
    const inside = document.activeElement?.closest(".servers") !== null;
    panelOpen = false;
    if (inside) {
      addButton?.focus();
    }
  }

  const homeActive = $derived($app.mode === "home");
  const notifications = $derived(
    totalDmUnread($app) + $app.relationships.filter((entry) => entry.kind === "pending_in").length,
  );

  function initials(name: string): string {
    const letters = name
      .split(/\s+/)
      .filter((word) => word !== "")
      .slice(0, 2)
      .map((word) => word.charAt(0).toUpperCase())
      .join("");
    return letters === "" ? "?" : letters;
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const name = guildName.trim();
    if (name === "" || busy) {
      return;
    }
    busy = true;
    const created = await addGuild(name);
    busy = false;
    if (created) {
      guildName = "";
      panelOpen = false;
    }
  }

  async function join(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const code = inviteCode.trim();
    if (code === "" || busy) {
      return;
    }
    busy = true;
    const joined = await acceptInvite(code);
    busy = false;
    if (joined) {
      inviteCode = "";
      panelOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<aside class="servers">
  {#if $app.user}
    <button
      type="button"
      class="guild home"
      class:active={homeActive}
      title="Accueil : amis et messages privés"
      aria-label={notifications > 0
        ? `Accueil, ${notifications} notification${notifications > 1 ? "s" : ""}`
        : "Accueil : amis et messages privés"}
      aria-pressed={homeActive}
      onclick={showHome}
    >
      💬
      {#if notifications > 0}
        <span class="count" aria-hidden="true">{notifications > 99 ? "99+" : notifications}</span>
      {/if}
    </button>
    <span class="separator" aria-hidden="true"></span>
  {/if}

  {#each $app.guilds as guild (guild.id)}
    {@const icon = safeHttpUrl(guild.icon_url)}
    {@const badge = guildBadge($app, guild.id)}
    {@const muted = scopeMuted($app, "guild", guild.id)}
    <span class="guild-slot">
      {#if badge.unread}
        <span class="unread-pill" aria-hidden="true"></span>
      {/if}
      <button
        type="button"
        class="guild"
        class:active={!homeActive && guild.id === $app.activeGuildId}
        class:pictured={icon !== null}
        class:unread={badge.unread}
        title={guild.name}
        aria-label={`${guild.name}${badge.unread ? ", messages non lus" : ""}${badge.mentions > 0 ? `, ${badge.mentions} mention${badge.mentions > 1 ? "s" : ""}` : ""}${muted ? ", en sourdine" : ""}`}
        aria-pressed={!homeActive && guild.id === $app.activeGuildId}
        onclick={() => void selectGuild(guild.id)}
      >
        {#if icon}
          <img src={icon} alt="" loading="lazy" referrerpolicy="no-referrer" />
        {:else}
          <span class="initials" aria-hidden="true" data-initials={initials(guild.name)}></span>
        {/if}
      </button>
      {#if badge.mentions > 0}
        <span class="count" aria-hidden="true">{badge.mentions > 99 ? "99+" : badge.mentions}</span>
      {/if}
      {#if muted}
        <span class="muted-flag" aria-hidden="true" title="En sourdine" data-testid="guild-muted">🔕</span>
      {/if}
    </span>
  {/each}

  {#if $app.user}
    <button
      type="button"
      class="guild add"
      title="Créer ou rejoindre un serveur"
      aria-label="Créer ou rejoindre un serveur"
      aria-expanded={panelOpen}
      aria-controls={panelOpen ? "server-panel" : undefined}
      bind:this={addButton}
      onclick={() => (panelOpen = !panelOpen)}
    >
      +
    </button>
  {/if}

  {#if panelOpen}
    <div class="panel" id="server-panel">
      <form onsubmit={create}>
        <label>
          Nouveau serveur
          <input type="text" bind:value={guildName} placeholder="Nom du serveur" maxlength="64" />
        </label>
        <button type="submit" disabled={busy || guildName.trim() === ""}>Créer</button>
      </form>
      <form onsubmit={join}>
        <label>
          Code d'invitation
          <input type="text" bind:value={inviteCode} placeholder="Code" />
        </label>
        <button type="submit" disabled={busy || inviteCode.trim() === ""}>Rejoindre</button>
      </form>
    </div>
  {/if}
</aside>

<style>
  .servers {
    position: relative;
    z-index: 5;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    min-height: 0;
    padding: 8px;
    background: var(--bg-deep);
  }
  .guild {
    position: relative;
    flex: none;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    background: var(--bg-primary);
    color: inherit;
    font-weight: 600;
    cursor: pointer;
    transition:
      border-radius 0.15s ease,
      background-color 0.15s ease;
  }
  .guild:hover,
  .guild.active {
    border-radius: 16px;
    background: var(--accent);
    color: var(--text-on-accent);
  }
  .guild.home {
    font-size: 1.25rem;
  }
  .guild.pictured {
    padding: 0;
    overflow: hidden;
  }
  .guild img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .count {
    position: absolute;
    right: -4px;
    bottom: -4px;
    min-width: 18px;
    padding: 1px 4px;
    border: 3px solid var(--bg-deep);
    border-radius: 10px;
    background: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    text-align: center;
    pointer-events: none;
  }
  .guild-slot {
    position: relative;
    display: flex;
    flex: none;
  }
  .muted-flag {
    position: absolute;
    top: -4px;
    right: -4px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--bg-deep);
    font-size: 0.625rem;
    pointer-events: none;
  }
  .unread-pill {
    position: absolute;
    top: 50%;
    left: -10px;
    width: 6px;
    height: 10px;
    border-radius: 0 4px 4px 0;
    background: var(--interactive-strong);
    transform: translateY(-50%);
  }
  .separator {
    width: 32px;
    height: 2px;
    border-radius: 1px;
    background: var(--divider);
  }
  .guild.add {
    color: var(--text-success);
    font-size: 1.375rem;
  }
  .guild.add:hover {
    color: var(--text-on-accent);
  }
  .initials::before {
    content: attr(data-initials);
  }
  .panel {
    position: absolute;
    top: 8px;
    left: 72px;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 220px;
    padding: 12px;
    border-radius: 8px;
    background: var(--bg-secondary);
    box-shadow: 0 8px 24px var(--shadow-medium);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  input {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-strong);
  }
  form button {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  form button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
