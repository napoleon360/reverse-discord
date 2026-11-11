<script lang="ts">
  import { safeHttpUrl } from "../lib/markdown";
  import { acceptInvite, addGuild, app, selectGuild, showHome } from "../lib/store";

  let panelOpen = $state(false);
  let guildName = $state("");
  let inviteCode = $state("");
  let busy = $state(false);

  const homeActive = $derived($app.mode === "home");
  const notifications = $derived(
    Object.values($app.dmUnread).reduce((total, count) => total + count, 0) +
      $app.relationships.filter((entry) => entry.kind === "pending_in").length,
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

<aside class="servers">
  {#if $app.user}
    <button
      type="button"
      class="guild home"
      class:active={homeActive}
      title="Accueil : amis et messages privés"
      aria-label={notifications > 0
        ? `Accueil, ${notifications} notifications`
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
    <button
      type="button"
      class="guild"
      class:active={!homeActive && guild.id === $app.activeGuildId}
      class:pictured={icon !== null}
      title={guild.name}
      aria-label={guild.name}
      aria-pressed={!homeActive && guild.id === $app.activeGuildId}
      onclick={() => void selectGuild(guild.id)}
    >
      {#if icon}
        <img src={icon} alt="" loading="lazy" referrerpolicy="no-referrer" />
      {:else}
        {initials(guild.name)}
      {/if}
    </button>
  {/each}

  {#if $app.user}
    <button
      type="button"
      class="guild add"
      title="Créer ou rejoindre un serveur"
      aria-label="Créer ou rejoindre un serveur"
      aria-expanded={panelOpen}
      onclick={() => (panelOpen = !panelOpen)}
    >
      +
    </button>
  {/if}

  {#if panelOpen}
    <div class="panel">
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
    background: #111214;
  }
  .guild {
    position: relative;
    flex: none;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    background: #313338;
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
    background: #5865f2;
  }
  .guild.home {
    font-size: 20px;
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
    border: 3px solid #111214;
    border-radius: 10px;
    background: #f23f43;
    color: #fff;
    font-size: 11px;
    font-weight: 700;
  }
  .separator {
    width: 32px;
    height: 2px;
    border-radius: 1px;
    background: #35373c;
  }
  .guild.add {
    color: #23a559;
    font-size: 22px;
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
    background: #2b2d31;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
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
    color: #b5bac1;
    font-size: 12px;
  }
  input {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
    color: #f2f3f5;
  }
  form button {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  form button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
