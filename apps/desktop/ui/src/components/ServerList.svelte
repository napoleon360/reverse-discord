<script lang="ts">
  import { acceptInvite, addGuild, app, selectGuild } from "../lib/store";

  let panelOpen = $state(false);
  let guildName = $state("");
  let inviteCode = $state("");
  let busy = $state(false);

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
  {#each $app.guilds as guild (guild.id)}
    <button
      type="button"
      class="guild"
      class:active={guild.id === $app.activeGuildId}
      title={guild.name}
      aria-label={guild.name}
      aria-pressed={guild.id === $app.activeGuildId}
      onclick={() => void selectGuild(guild.id)}
    >
      {initials(guild.name)}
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
          <input type="text" bind:value={guildName} placeholder="Nom du serveur" maxlength="100" />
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
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 8px;
    background: #111214;
  }
  .guild {
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    background: #313338;
    color: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .guild.active {
    border-radius: 16px;
    background: #5865f2;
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
