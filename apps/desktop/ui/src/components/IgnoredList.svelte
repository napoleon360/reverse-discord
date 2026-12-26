<script lang="ts">
  import { motion } from "../lib/avatarMotion";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { listIgnored } from "../lib/ignores";
  import type { IgnoredUser } from "../lib/ignores";
  import { openFullProfile } from "../lib/profileModal";
  import { setIgnored } from "../lib/sharedActions";
  import { app } from "../lib/store";

  let listed = $state<IgnoredUser[] | null>(null);
  let failed = $state(false);
  let busy = $state(false);

  const shown = $derived((listed ?? []).filter((entry) => $app.ignoredUsers.includes(entry.user.id)));
  const wanted = $derived($app.ignoredUsers.join(","));

  async function load(): Promise<void> {
    failed = false;
    try {
      listed = await listIgnored();
    } catch {
      failed = true;
    }
  }

  $effect(() => {
    if (wanted !== null) {
      void load();
    }
  });

  async function release(entry: IgnoredUser): Promise<void> {
    busy = true;
    await setIgnored(entry.user.id, false);
    busy = false;
  }
</script>

<h3>Ignorés — {$app.ignoredUsers.length}</h3>
<p class="ui-hint">
  Une personne ignorée peut toujours vous écrire et n'est pas avertie : vous ne voyez simplement plus ses messages, ses
  mentions ni ses alertes.
</p>
{#if failed}
  <p role="alert">
    Impossible de charger la liste.
    <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
  </p>
{:else if listed === null}
  <p class="ui-empty" role="status">Chargement…</p>
{:else if shown.length === 0}
  <p class="ui-empty">Vous n'ignorez personne.</p>
{:else}
  <ul data-testid="ignored-list">
    {#each shown as entry (entry.user.id)}
      {@const picture = avatarPicture(entry.user.avatar_url, { motion: $motion, hovering: false })}
      <li data-testid="ignored-row" data-user-id={entry.user.id}>
        <span class="avatar" aria-hidden="true" style:background={picture === null ? accentColor(entry.user.id) : undefined}>
          {#if picture === null}
            {initials(displayName(entry.user))}
          {:else}
            <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
          {/if}
        </span>
        <button type="button" class="name" onclick={() => openFullProfile(entry.user.id)}>
          <strong>{displayName(entry.user)}</strong>
          <span>@{entry.user.username}</span>
        </button>
        <button
          type="button"
          class="button-quiet"
          disabled={busy}
          aria-label={`Ne plus ignorer ${displayName(entry.user)}`}
          data-testid="ignored-release"
          onclick={() => void release(entry)}
        >
          Ne plus ignorer
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  h3 {
    margin: 16px 0 4px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    text-transform: uppercase;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px;
    border-radius: var(--radius-md);
  }
  li:hover {
    background-color: var(--bg-hover);
  }
  .avatar {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    overflow: hidden;
    color: var(--text-on-accent);
    font-size: 0.8125rem;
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
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-strong);
    text-align: left;
    cursor: pointer;
  }
  .name span {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  @media (max-width: 767px) {
    li button {
      min-height: 44px;
    }
  }
</style>
