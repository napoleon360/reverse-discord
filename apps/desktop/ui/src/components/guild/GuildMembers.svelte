<script lang="ts">
  import { foldText } from "../../lib/settingsCatalog";
  import { accentColor, avatarPicture, displayName, initials } from "../../lib/format";
  import { motion } from "../../lib/avatarMotion";
  import { nameInk } from "../../lib/nameInk";
  import { roleColor, rolePaint } from "../../lib/permissions";
  import { app, isEveryoneRole, openProfile, rolesOf } from "../../lib/store";

  const PAGE = 200;

  let query = $state("");

  const filtered = $derived.by(() => {
    const words = foldText(query).split(/\s+/).filter((word) => word !== "");
    const members = [...$app.members].sort((left, right) => displayName(left).localeCompare(displayName(right), "fr"));
    return words.length === 0
      ? members
      : members.filter((member) => {
          const text = foldText(`${displayName(member)} ${member.username}`);
          return words.every((word) => text.includes(word));
        });
  });

  function open(event: MouseEvent, userId: string): void {
    openProfile(userId, event.clientX, event.clientY, undefined, event.currentTarget as Element | null);
  }
  let hoveredMember = $state<string | null>(null);
</script>

<div class="pane" data-testid="guild-panel-members">
  <div class="head">
    <input
      class="ui-field"
      type="search"
      placeholder="Rechercher un membre"
      aria-label="Rechercher un membre"
      bind:value={query}
      data-testid="guild-members-search"
    />
    <span class="ui-hint" data-testid="guild-members-count">{filtered.length} sur {$app.members.length} membres</span>
  </div>
  <ul class="list">
    {#each filtered.slice(0, PAGE) as member (member.id)}
      {@const picture = avatarPicture(member.avatar_url, { motion: $motion, hovering: hoveredMember === member.id })}
      <li onpointerenter={() => (hoveredMember = member.id)} onpointerleave={() => (hoveredMember = null)}>
        <button type="button" class="ui-row member" data-testid="guild-member" onclick={(event) => open(event, member.id)}>
          <span class="avatar" style:background={picture === null ? accentColor(member.id) : undefined}>
            {#if picture}
              <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
            {:else}
              {initials(displayName(member))}
            {/if}
          </span>
          <span class="grow">
            <strong>{displayName(member)}</strong>
            <span class="ui-hint">@{member.username}</span>
          </span>
          <span class="roles">
            {#each rolesOf($app, member.id).filter((role) => !isEveryoneRole(role)) as role (role.id)}
              <span
                class="ui-badge role"
                style:--role={roleColor(role.color) ?? undefined}
                style:border-image={rolePaint(role) === roleColor(role.color) ? undefined : `${$nameInk(rolePaint(role), "list", true)} 1`}
                >{role.name}</span
              >
            {/each}
          </span>
        </button>
      </li>
    {/each}
  </ul>
  {#if filtered.length > PAGE}
    <p class="ui-hint">Affinez la recherche pour voir les {filtered.length - PAGE} autres membres.</p>
  {/if}
  <p class="ui-hint">Cliquez sur un membre pour ouvrir son profil : rôles, exclusion temporaire, expulsion et bannissement.</p>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .member {
    width: 100%;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .member:hover {
    border-color: var(--rcord-border-strong);
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--rcord-text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    color: var(--rcord-text-strong);
  }
  .roles {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
    max-width: 45%;
  }
  .role {
    border: 1px solid var(--role, var(--rcord-border-muted));
    background-color: transparent;
  }
</style>
