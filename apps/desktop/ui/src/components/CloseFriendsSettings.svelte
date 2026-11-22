<script lang="ts">
  import type { Relationship } from "../lib/api";
  import { accentColor, avatarSource, displayName, initials } from "../lib/format";
  import { app, setCloseFriend, setDndAllowCloseFriends } from "../lib/store";
  import Icon from "./Icon.svelte";

  const CLOSE_FRIENDS_MAX = 50;

  let filter = $state("");
  let busy = $state<string | null>(null);

  const allowed = $derived($app.settings.ui.dnd_allow_close_friends !== false);
  const friends = $derived($app.relationships.filter((entry) => entry.kind === "friend"));
  const close = $derived(
    $app.closeFriends.flatMap((id) => friends.filter((entry) => entry.user.id === id)),
  );
  const full = $derived($app.closeFriends.length >= CLOSE_FRIENDS_MAX);
  const candidates = $derived.by((): Relationship[] => {
    const wanted = filter.trim().toLocaleLowerCase("fr");
    return friends.filter(
      (entry) =>
        !$app.closeFriends.includes(entry.user.id) &&
        (wanted === "" ||
          displayName(entry.user).toLocaleLowerCase("fr").includes(wanted) ||
          entry.user.username.toLocaleLowerCase("fr").includes(wanted)),
    );
  });

  async function change(entry: Relationship, closeFriend: boolean): Promise<void> {
    busy = entry.user.id;
    try {
      await setCloseFriend(entry.user.id, closeFriend);
    } finally {
      busy = null;
    }
  }
</script>

{#snippet person(entry: Relationship)}
  {@const picture = avatarSource(entry.user.avatar_url)}
  <span class="avatar" style:background={picture === null ? accentColor(entry.user.id) : undefined} aria-hidden="true">
    {#if picture}
      <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(displayName(entry.user))}
    {/if}
  </span>
  <span class="name">
    <strong>{displayName(entry.user)}</strong>
    <span>{entry.user.username}</span>
  </span>
{/snippet}

<fieldset class="ui-section close-friends" id="settings-anchor-close-friends" data-testid="close-friends-settings">
  <legend>Exceptions Ne pas déranger (Amis proches)</legend>
  <label class="switch" data-setting="Exceptions Ne pas déranger (Amis proches)">
    <span>
      <span class="label">Laisser mes amis proches passer en « Ne pas déranger »</span>
      <span class="help">
        Leurs messages privés, leurs mentions directes et leurs appels sonnent et s'affichent ; tout
        le reste reste muet. Les sourdines et le niveau « Rien » s'appliquent toujours.
      </span>
    </span>
    <input
      type="checkbox"
      role="switch"
      checked={allowed}
      data-testid="dnd-allow-close-friends"
      onchange={(event) => setDndAllowCloseFriends((event.currentTarget as HTMLInputElement).checked)}
    />
  </label>

  <p class="group-title">
    <Icon name="star" size={12} />
    Amis proches — <span data-testid="close-friends-count">{close.length}</span> / {CLOSE_FRIENDS_MAX}
  </p>
  <ul class="people" data-testid="close-friends-list">
    {#each close as entry (entry.user.id)}
      <li data-testid="close-friend-row" data-user-id={entry.user.id}>
        {@render person(entry)}
        <button
          type="button"
          class="button-quiet ui-compact"
          disabled={busy !== null}
          aria-label={`Retirer ${displayName(entry.user)} des amis proches`}
          data-testid="close-friend-remove"
          onclick={() => void change(entry, false)}
        >
          <Icon name="close" size={14} />
          Retirer
        </button>
      </li>
    {:else}
      <li class="empty">Aucun ami proche pour l'instant.</li>
    {/each}
  </ul>

  <label class="filter">
    <span class="group-title">Ajouter un ami</span>
    <input
      type="search"
      placeholder="Filtrer vos amis"
      autocomplete="off"
      bind:value={filter}
      data-testid="close-friend-filter"
    />
  </label>
  <ul class="people candidates" data-testid="close-friend-candidates">
    {#each candidates as entry (entry.user.id)}
      <li data-testid="close-friend-candidate" data-user-id={entry.user.id}>
        {@render person(entry)}
        <button
          type="button"
          class="button-quiet ui-compact"
          disabled={busy !== null || full}
          aria-label={`Ajouter ${displayName(entry.user)} aux amis proches`}
          data-testid="close-friend-add"
          onclick={() => void change(entry, true)}
        >
          <Icon name="star" size={14} />
          Ajouter
        </button>
      </li>
    {:else}
      <li class="empty">
        {friends.length === 0 ? "Ajoutez d'abord des amis." : "Aucun autre ami ne correspond."}
      </li>
    {/each}
  </ul>
</fieldset>

<style>
  .close-friends {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .switch {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    cursor: pointer;
  }
  .switch > span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .help {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .switch input {
    position: relative;
    flex: none;
    width: 2.5rem;
    height: 1.375rem;
    margin: 0;
    border-radius: var(--radius-pill);
    background-color: var(--bg-selected-strong);
    appearance: none;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .switch input::after {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 1rem;
    height: 1rem;
    border-radius: 50%;
    background-color: var(--text-strong);
    content: "";
    transition: transform var(--transition);
  }
  .switch input:checked {
    background-color: var(--emerald);
  }
  .switch input:checked::after {
    transform: translateX(1.125rem);
  }
  .group-title {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .people {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .people li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .people li.empty {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .avatar {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    overflow: hidden;
    border-radius: 50%;
    color: #fff;
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .name {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .name strong {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .people button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  .filter {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .filter input {
    width: 100%;
  }
</style>
