<script lang="ts">
  import { onMount } from "svelte";
  import type { GuildBan, Id } from "../lib/apiAll";
  import { displayName, formatDate } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import { loadBans, unbanMember } from "../lib/moderation";
  import Icon from "./Icon.svelte";

  let filter = $state("");
  let busyId = $state<Id | null>(null);
  let rowErrors = $state<Record<Id, string>>({});

  const list = $derived($app.bans);
  const shown = $derived.by((): GuildBan[] => {
    const bans = list?.bans ?? [];
    const needle = filter.trim().toLocaleLowerCase("fr-FR");
    if (needle === "") {
      return bans;
    }
    return bans.filter((ban) =>
      `${ban.user.username} ${ban.user.display_name ?? ""}`
        .toLocaleLowerCase("fr-FR")
        .includes(needle),
    );
  });

  onMount(() => {
    void loadBans();
  });

  function moderatorName(ban: GuildBan): string | null {
    return ban.moderator_id === null
      ? null
      : displayName(findUser($app, ban.moderator_id), ban.moderator_id);
  }

  async function unban(userId: Id): Promise<void> {
    if (busyId !== null) {
      return;
    }
    busyId = userId;
    const outcome = await unbanMember(userId);
    busyId = null;
    const next = { ...rowErrors };
    if (outcome.ok) {
      delete next[userId];
    } else {
      next[userId] = outcome.error;
    }
    rowErrors = next;
  }
</script>

<section class="tab" aria-label="Membres bannis">
  <div class="toolbar">
    <input
      class="ui-field"
      type="search"
      bind:value={filter}
      placeholder="Rechercher un membre banni"
      aria-label="Rechercher un membre banni"
    />
    <button type="button" class="button-quiet" disabled={list?.loading} onclick={() => void loadBans()}>
      Actualiser
    </button>
  </div>
  {#if list?.error}
    <p class="ui-alert danger" role="alert">{list.error}</p>
  {/if}
  <ul class="rows">
    {#each shown as ban (ban.user.id)}
      {@const moderator = moderatorName(ban)}
      <li data-testid={`ban-${ban.user.id}`}>
        <span class="text">
          <strong>{displayName(ban.user)}</strong>
          <small>@{ban.user.username}</small>
          <small>
            Banni le {formatDate(ban.created_at)}{moderator === null ? "" : ` par ${moderator}`}
          </small>
          {#if ban.reason}
            <small class="reason">Raison : {ban.reason}</small>
          {/if}
          {#if rowErrors[ban.user.id]}
            <small class="error" role="alert">{rowErrors[ban.user.id]}</small>
          {/if}
        </span>
        <button
          class="button-quiet ui-compact"
          type="button"
          data-testid={`unban-${ban.user.id}`}
          disabled={busyId !== null}
          onclick={() => void unban(ban.user.id)}
        >
          {busyId === ban.user.id ? "Révocation…" : "Révoquer le bannissement"}
        </button>
      </li>
    {:else}
      <li class="empty">
        {list === null || list.loading ? "Chargement des bannissements…" : "Aucun membre banni."}
      </li>
    {/each}
  </ul>
</section>

<style>
  .toolbar {
    display: flex;
    gap: 8px;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  small {
    color: var(--text-faint);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .reason {
    color: var(--text-normal);
  }
  .tab {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .rows {
    gap: 6px;
  }
  .rows > li {
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    transition: border-color var(--transition);
  }
  .rows > li:hover {
    border-color: var(--border-strong);
  }
  .rows > li.empty {
    padding: 20px 12px;
    border-color: transparent;
    background-color: transparent;
    text-align: center;
  }
  .error {
    color: var(--text-danger);
  }
  .toolbar input {
    flex: 1;
  }
  .rows > li strong {
    color: var(--text-strong);
  }
  @media (max-width: 767px) {
    .rows > li {
      flex-wrap: wrap;
    }
  }
  .rows > li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 0.8125rem;
  }
</style>
