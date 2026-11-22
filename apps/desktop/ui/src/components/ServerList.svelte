<script lang="ts">
  import { openContextMenu } from "../lib/contextMenu";
  import { avatarSource, initials } from "../lib/format";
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
  import Icon from "./Icon.svelte";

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

<aside class="servers" aria-label="Serveurs">
  <span class="guild-slot" class:active={homeActive}>
    <span class="pill" aria-hidden="true"></span>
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
      <Icon name="message" size={22} />
    </button>
    {#if notifications > 0}
      <span class="count" aria-hidden="true">{notifications > 99 ? "99+" : notifications}</span>
    {/if}
  </span>
  <span class="separator" aria-hidden="true"></span>

  <div class="guilds">
    {#each $app.guilds as guild (guild.id)}
      {@const icon = avatarSource(guild.icon_url)}
      {@const badge = guildBadge($app, guild.id)}
      {@const muted = scopeMuted($app, "guild", guild.id)}
      {@const active = !homeActive && guild.id === $app.activeGuildId}
      <span class="guild-slot" class:active class:unread={badge.unread}>
        <span class="pill" aria-hidden="true"></span>
        <button
          type="button"
          class="guild"
          class:active
          class:pictured={icon !== null}
          title={guild.name}
          aria-label={`${guild.name}${badge.unread ? ", messages non lus" : ""}${badge.mentions > 0 ? `, ${badge.mentions} mention${badge.mentions > 1 ? "s" : ""}` : ""}${muted ? ", en sourdine" : ""}`}
          aria-pressed={active}
          data-testid={`guild-${guild.id}`}
          onclick={() => void selectGuild(guild.id)}
          oncontextmenu={(event) => openContextMenu(event, { kind: "guild", guildId: guild.id })}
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
          <span class="muted-flag" aria-hidden="true" title="En sourdine" data-testid="guild-muted">
            <Icon name="bell-off" size={11} />
          </span>
        {/if}
      </span>
    {/each}

    <span class="guild-slot">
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
        <Icon name="plus" size={22} />
      </button>
    </span>
  </div>

  {#if panelOpen}
    <div class="panel ui-glass" id="server-panel">
      <form onsubmit={create}>
        <label>
          Nouveau serveur
          <input class="ui-field" type="text" bind:value={guildName} placeholder="Nom du serveur" maxlength="64" />
        </label>
        <button type="submit" class="button-primary" disabled={busy || guildName.trim() === ""}>Créer</button>
      </form>
      <span class="or" aria-hidden="true"></span>
      <form onsubmit={join}>
        <label>
          Rejoindre un serveur
          <input
            class="ui-field"
            type="text"
            bind:value={inviteCode}
            placeholder="Lien d'invitation ou code"
            autocomplete="off"
            data-testid="join-invite-input"
          />
        </label>
        <button
          type="submit"
          class="button-quiet"
          disabled={busy || inviteCode.trim() === ""}
          data-testid="join-invite-submit"
        >
          Rejoindre
        </button>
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
    box-sizing: border-box;
    width: var(--rail-width);
    min-height: 0;
    padding: 12px 0 0;
    background-color: var(--surface-rail);
  }
  .guilds {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    width: 100%;
    min-height: 0;
    padding: 4px 0 12px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .guild-slot {
    position: relative;
    display: flex;
    flex: none;
    justify-content: center;
    width: 100%;
  }
  .pill {
    position: absolute;
    top: 50%;
    left: 0;
    width: 4px;
    height: 0;
    border-radius: 0 4px 4px 0;
    background-color: var(--interactive-strong);
    opacity: 0;
    transform: translateY(-50%);
    transition:
      height var(--transition),
      opacity var(--transition);
  }
  .guild-slot.unread .pill {
    height: 8px;
    opacity: 1;
  }
  .guild-slot:hover .pill {
    height: 20px;
    opacity: 1;
  }
  .guild-slot.active .pill {
    height: 34px;
    background-image: var(--brand-gradient);
    opacity: 1;
  }
  .guild {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 46px;
    height: 46px;
    padding: 0;
    border: 0;
    border-radius: 23px;
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font-size: 0.875rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      border-radius var(--transition),
      background-color var(--transition),
      color var(--transition),
      box-shadow var(--transition),
      transform var(--transition);
  }
  .guild:hover {
    border-radius: 15px;
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  .guild:active {
    transform: translateY(1px);
  }
  .guild.active {
    border-radius: 15px;
    background-color: var(--accent);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    box-shadow:
      0 0 0 2px var(--surface-rail),
      0 0 0 4px var(--brand),
      0 6px 16px var(--glow-brand);
  }
  .guild.pictured {
    overflow: hidden;
    background-image: none;
  }
  .guild img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .initials::before {
    content: attr(data-initials);
  }
  .guild.add {
    border: 1px dashed var(--border-strong);
    background-color: transparent;
    color: var(--text-success);
  }
  .guild.add:hover,
  .guild.add[aria-expanded="true"] {
    border-color: transparent;
    border-radius: 15px;
    background-color: var(--success);
    color: var(--text-on-accent);
  }
  .count {
    position: absolute;
    right: 8px;
    bottom: -3px;
    min-width: 1.125rem;
    padding: 1px 4px;
    border: 2px solid var(--surface-rail);
    border-radius: var(--radius-pill);
    background-color: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    line-height: 1.25;
    text-align: center;
    box-sizing: border-box;
    pointer-events: none;
  }
  .muted-flag {
    position: absolute;
    top: -3px;
    right: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border: 2px solid var(--surface-rail);
    border-radius: 50%;
    background-color: var(--surface-raised);
    color: var(--text-muted);
    box-sizing: border-box;
    pointer-events: none;
  }
  .separator {
    flex: none;
    width: 32px;
    height: 2px;
    border-radius: 1px;
    background-image: linear-gradient(90deg, transparent, var(--border-strong), transparent);
  }
  .panel {
    position: absolute;
    top: 8px;
    left: calc(var(--rail-width) + 4px);
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-sizing: border-box;
    width: 236px;
    padding: 14px;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .or {
    height: 1px;
    background-color: var(--border-muted);
  }
  @media (max-width: 767px) {
    .panel {
      width: min(236px, calc(100vw - var(--rail-width) - 60px));
    }
  }
</style>
