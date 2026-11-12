<script lang="ts">
  import type { User } from "../lib/api";
  import { accentColor, avatarSource, displayName, formatDate, initials } from "../lib/format";
  import { roleColor } from "../lib/permissions";
  import { app, memberColor, openProfile, rolesOf, timeoutEnd } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";

  type Group = { key: string; title: string; color: string | null; members: User[] };

  const labels: Record<PresenceStatus, string> = {
    online: "en ligne",
    idle: "absent",
    dnd: "ne pas déranger",
    offline: "hors ligne",
  };

  const groups = $derived.by((): Group[] => {
    const hoisted = $app.roles.filter((role) => role.hoist);
    const byRole = new Map<string, User[]>(hoisted.map((role) => [role.id, []]));
    const online: User[] = [];
    const offline: User[] = [];
    for (const member of $app.members) {
      if (presence(member) === "offline") {
        offline.push(member);
        continue;
      }
      const separated = rolesOf($app, member.id).find((role) => role.hoist);
      const bucket = separated === undefined ? undefined : byRole.get(separated.id);
      (bucket ?? online).push(member);
    }
    const listed: Group[] = hoisted.map((role) => ({
      key: role.id,
      title: role.name,
      color: roleColor(role.color),
      members: byRole.get(role.id) ?? [],
    }));
    listed.push({ key: "online", title: "En ligne", color: null, members: online });
    listed.push({ key: "offline", title: "Hors ligne", color: null, members: offline });
    return listed.filter((group) => group.members.length > 0);
  });

  function presence(member: User): PresenceStatus {
    return $app.presences[member.id] ?? "offline";
  }
</script>

<section class="members">
  <h3>Membres — {$app.members.length}</h3>
  {#each groups as group (group.key)}
    <h4 style:color={group.color ?? undefined}>{group.title} — {group.members.length}</h4>
    <ul>
      {#each group.members as member (member.id)}
        {@const status = presence(member)}
        {@const picture = avatarSource(member.avatar_url)}
        {@const silencedUntil = timeoutEnd($app, member.id)}
        <li>
          <button
            type="button"
            class="member"
            class:offline={status === "offline"}
            data-testid={`member-${member.id}`}
            onclick={(event) => openProfile(member.id, event.clientX, event.clientY)}
          >
            <span
              class="avatar"
              style:background={picture === null ? accentColor(member.id) : undefined}
            >
              {#if picture}
                <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
              {:else}
                {initials(displayName(member))}
              {/if}
              <span class="dot {status}" title={labels[status]}></span>
            </span>
            <span class="text">
              <span class="name" style:color={memberColor($app, member.id) ?? undefined}>
                {displayName(member)}
              </span>
              {#if member.custom_status}
                <span class="status">{member.custom_status}</span>
              {/if}
            </span>
            {#if silencedUntil !== null}
              <span
                class="timeout"
                data-testid={`timeout-badge-${member.id}`}
                title={`Exclu temporairement jusqu'au ${formatDate(silencedUntil)}`}
              >
                exclu
              </span>
            {/if}
            <span class="visually-hidden">({labels[status]})</span>
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">Aucun membre à afficher</p>
  {/each}
</section>

<style>
  .members {
    padding: 12px;
  }
  h3 {
    margin: 0 0 8px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    text-transform: uppercase;
  }
  h4 {
    margin: 10px 0 4px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 600;
    text-transform: uppercase;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .member {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 6px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: inherit;
    font-size: 0.875rem;
    text-align: left;
    cursor: pointer;
  }
  .member:hover {
    background: var(--bg-hover);
  }
  .member.offline .text {
    color: var(--text-faint);
  }
  .avatar {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 600;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .dot {
    position: absolute;
    right: -2px;
    bottom: -2px;
    width: 9px;
    height: 9px;
    border: 2px solid var(--bg-secondary);
    border-radius: 50%;
    background: var(--status-offline);
  }
  .dot.online {
    background: var(--status-online);
  }
  .dot.idle {
    background: var(--status-idle);
  }
  .dot.dnd {
    background: var(--status-dnd);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .timeout {
    flex: none;
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.625rem;
    font-weight: 600;
  }
  .name,
  .status {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .empty {
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
