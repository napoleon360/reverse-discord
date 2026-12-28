<script lang="ts">
  import { animatedAvatarUrl } from "../lib/avatarPick";
  import type { Role, User } from "../lib/api";
  import { accentColor, avatarSource, displayName, formatDate, initials } from "../lib/format";
  import { nameInk } from "../lib/nameInk";
  import { rolePaint } from "../lib/permissions";
  import { openContextMenu } from "../lib/contextMenu";
  import { activeStatus, activityLabel } from "../lib/richPresence";
  import { animates, motion } from "../lib/avatarMotion";
  import { appearance } from "../lib/appearance";
  import { decorationOf, memberCosmetics, nameLook, nameplateUrl, plateVeilFor, profileLook, shownCosmetics } from "../lib/cosmeticIds";
  import type { NameLook, WornTag } from "../lib/cosmeticIds";
  import { profileFrozen } from "../lib/profileMotion";
  import { app, hearsSpeech, isEveryoneRole, memberColor, openProfile, rolesOf, timeoutEnd } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import Icon from "./StartIcon.svelte";
  import OfficialBadge from "./OfficialBadge.svelte";
  import TagPill from "./TagPill.svelte";

  type Group = { key: string; title: string; color: string | null; members: User[] };

  type Activity = { channel: string; streaming: boolean; video: boolean; speaking: boolean };

  const labels: Record<PresenceStatus, string> = {
    online: "en ligne",
    idle: "absent",
    dnd: "ne pas déranger",
    offline: "hors ligne",
  };

  let hovered = $state<string | null>(null);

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
      color: rolePaint(role),
      members: byRole.get(role.id) ?? [],
    }));
    listed.push({ key: "online", title: "En ligne", color: null, members: online });
    listed.push({ key: "offline", title: "Hors ligne", color: null, members: offline });
    return listed.filter((group) => group.members.length > 0);
  });

  function presence(member: User): PresenceStatus {
    return $app.presences[member.id] ?? "offline";
  }

  function topRole(member: User): Role | null {
    return rolesOf($app, member.id).find((role) => !isEveryoneRole(role)) ?? null;
  }

  function activity(member: User): Activity | null {
    const state = $app.voiceStates[member.id];
    if (state === undefined || state.guildId !== $app.activeGuildId) {
      return null;
    }
    return {
      channel: $app.channels.find((entry) => entry.id === state.channelId)?.name ?? "salon vocal",
      streaming: state.streaming,
      video: state.video,
      speaking: hearsSpeech($app, member.id) && !state.muted && !state.serverMuted,
    };
  }

  function looks(member: User): {
    decoration: string | null;
    plate: string | null;
    veil: number;
    name: NameLook | null;
    tag: WornTag | null;
  } {
    const worn = memberCosmetics(member.cosmetics, $app.memberProfiles[member.id]);
    const shown = shownCosmetics(worn, $profileLook, member.id === $app.user?.id);
    const still = $profileFrozen || hovered !== member.id;
    const plate = presence(member) === "offline" ? null : (shown?.nameplate ?? null);
    const tinted = plate !== null || memberColor($app, member.id) !== null;
    return {
      decoration: decorationOf(shown, still),
      plate: plate === null ? null : nameplateUrl(plate),
      veil: plate === null ? 0 : plateVeilFor($appearance.theme, plate),
      name: nameLook(shown, $appearance.theme, tinted),
      tag: shown?.tag ?? null,
    };
  }
</script>

<section class="members" aria-label="Membres du serveur">
  <h2 class="ui-label">Membres — {$app.members.length}</h2>
  {#each groups as group (group.key)}
    <h3 class="ui-label">
      <span
        style:color={$nameInk(group.color, "list") ?? undefined}
        style:--rcord-paint={$nameInk(group.color, "list", true) ?? undefined}
      >{group.title} — {group.members.length}</span>
    </h3>
    <ul>
      {#each group.members as member (member.id)}
        {@const status = presence(member)}
        {@const profile = $app.memberProfiles[member.id]}
        {@const picture = avatarSource(profile?.avatar_url ?? member.avatar_url)}
        {@const moving = animatedAvatarUrl(picture)}
        {@const silencedUntil = timeoutEnd($app, member.id)}
        {@const role = topRole(member)}
        {@const doing = activity(member)}
        {@const look = looks(member)}
        <li oncontextmenu={(event) => openContextMenu(event, { kind: "member", userId: member.id })}>
          <button
            type="button"
            class="member"
            class:offline={status === "offline"}
            class:plated={look.plate !== null}
            style:--plate-veil={look.plate === null ? undefined : look.veil}
            data-testid={`member-${member.id}`}
            aria-haspopup="dialog"
            onclick={(event) => openProfile(member.id, event.clientX, event.clientY, undefined, event.currentTarget)}
            onmouseenter={() => (hovered = member.id)}
            onmouseleave={() => (hovered = null)}
          >
            {#if look.plate !== null}
              <img class="plate" src={look.plate} alt="" aria-hidden="true" data-testid={`member-nameplate-${member.id}`} />
            {/if}
            <span
              class="avatar"
              class:speaking={doing?.speaking === true}
              style:background={picture === null ? accentColor(member.id) : undefined}
            >
              {#if picture}
                <img
                  src={moving !== null && animates($motion, hovered === member.id || doing?.speaking === true) ? moving : picture}
                  alt=""
                  loading="lazy"
                  referrerpolicy="no-referrer"
                />
              {:else}
                {initials(profile?.nick ?? displayName(member))}
              {/if}
              {#if look.decoration !== null}
                <img
                  class="rcord-decoration"
                  src={look.decoration}
                  alt=""
                  aria-hidden="true"
                  data-testid={`member-decoration-${member.id}`}
                />
              {/if}
              <span class="dot rcord-presence {status}" title={labels[status]}></span>
            </span>
            <span class="text">
              <span class="headline">
                <span
                  class="name rcord-name"
                  data-name-font={look.name?.font}
                  data-gradient={look.name?.gradient ? "" : undefined}
                  style:color={look.plate === null ? ($nameInk(memberColor($app, member.id), "list") ?? look.name?.color ?? undefined) : undefined}
                  style:--rcord-paint={look.plate === null ? ($nameInk(memberColor($app, member.id), "list", true) ?? undefined) : undefined}
                  style:--name-from={look.name?.gradient ? look.name.color : undefined}
                  style:--name-to={look.name?.gradient ?? undefined}
                  data-testid={`member-name-${member.id}`}
                >
                  {profile?.nick ?? displayName(member)}
                </span>
                {#if look.tag !== null}
                  <TagPill tag={look.tag} inert />
                {/if}
                {#if member.system === true}
                  <OfficialBadge compact />
                {:else if member.bot === true && member.official === true}
                  <OfficialBadge compact kind="bot" />
                {:else if member.bot === true}
                  <span class="ui-badge" data-testid={`member-bot-${member.id}`}>APP</span>
                {/if}
                {#if role}
                  <span class="role" style:--role-color={rolePaint(role)?.split(" ")[0]}
                    style:--role-paint={$nameInk(rolePaint(role), "list", true) ?? undefined}
                    title={`Rôle : ${role.name}`}>
                    <span class="role-pip" aria-hidden="true"></span>
                    <span class="role-name">{role.name}</span>
                  </span>
                {/if}
              </span>
              {#if doing}
                <span class="activity live">
                  <Icon name={doing.video ? "camera" : "volume"} size={12} />
                  <span class="activity-text">{doing.channel}</span>
                  {#if doing.streaming}
                    <span class="ui-badge live">LIVE</span>
                  {/if}
                </span>
              {:else if $app.rich[member.id]?.activities[0]}
                {@const playing = $app.rich[member.id].activities[0]}
                <span class="activity" data-testid={`member-activity-${member.id}`}>
                  <Icon name={playing.kind === "playing" ? "gamepad" : playing.kind === "listening" ? "music" : "play"} size={12} />
                  <span class="activity-text">{activityLabel(playing)}</span>
                </span>
              {:else if activeStatus($app.rich[member.id]?.customStatus, Date.now() / 1000)}
                {@const custom = $app.rich[member.id].customStatus}
                <span class="activity" data-testid={`member-status-${member.id}`}>
                  {#if custom?.emoji}<span class="emoji" aria-hidden="true">{custom.emoji}</span>{/if}
                  <span class="activity-text">{custom?.text ?? ""}</span>
                </span>
              {/if}
            </span>
            {#if silencedUntil !== null}
              <span
                class="ui-badge danger"
                data-testid={`timeout-badge-${member.id}`}
                title={`Exclu temporairement jusqu'au ${formatDate(silencedUntil)}`}
              >
                exclu
              </span>
            {/if}
            <span class="sr-only">({labels[status]})</span>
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
    padding: 16px 8px 12px;
  }
  h2 {
    margin: 0 0 4px;
    padding: 0 8px;
  }
  h3 {
    margin: 16px 0 4px;
    padding: 0 8px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .member {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 2.75rem;
    padding: 5px 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-lg);
    background-color: transparent;
    color: var(--text-normal);
    font-size: 0.875rem;
    text-align: left;
    cursor: pointer;
    box-sizing: border-box;
    transition:
      background-color var(--transition),
      border-color var(--transition),
      box-shadow var(--transition),
      transform var(--transition);
  }
  .member:hover,
  .member:focus-visible {
    border-color: var(--border-subtle);
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-md);
    transform: translateX(-2px);
  }
  .member.offline .text {
    color: var(--text-faint);
  }
  .plate {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
    pointer-events: none;
  }
  .member.plated .text,
  .member.plated > .ui-badge {
    position: relative;
  }
  .member.plated .text {
    flex: 0 1 auto;
    padding: 1px 8px 2px;
    margin-inline-start: -4px;
    border-radius: var(--radius-md);
    background-color: color-mix(in srgb, var(--surface-sidebar) calc(var(--plate-veil) * 100%), transparent);
  }
  .member.plated:hover .text,
  .member.plated:focus-visible .text {
    background-color: color-mix(in srgb, var(--surface-raised) calc(var(--plate-veil) * 100%), transparent);
  }
  .member.plated .text,
  .member.plated.offline .text {
    color: var(--text-normal);
  }
  .member.plated .name {
    color: var(--text-strong);
  }
  .member.plated .role,
  .member.plated .activity,
  .member.plated .activity.live {
    color: var(--text-normal);
  }
  .avatar {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
    transition: box-shadow var(--transition);
  }
  .avatar.speaking {
    box-shadow:
      0 0 0 2px var(--surface-sidebar),
      0 0 0 4px var(--emerald);
  }
  .avatar img:not(.rcord-decoration) {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .dot {
    position: absolute;
    right: -3px;
    bottom: -3px;
    z-index: 2;
    width: 0.625rem;
    height: 0.625rem;
    border: 3px solid var(--presence-cutout);
    border-radius: 50%;
    background-color: var(--status-offline);
    transition: border-color var(--transition);
    --presence-cutout: var(--surface-sidebar);
  }
  .member:hover .dot,
  .member:focus-visible .dot {
    --presence-cutout: var(--surface-raised);
  }
  .dot.online {
    background-color: var(--status-online);
  }
  .dot.idle {
    background-color: var(--status-idle);
  }
  .dot.dnd {
    background-color: var(--status-dnd);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .headline {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .role {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    max-width: 5.5rem;
    padding: 0 6px 0 5px;
    border: 1px solid var(--role-color, var(--border-strong));
    border-radius: var(--radius-pill);
    background-color: var(--bg-hover);
    color: var(--text-muted);
    font-size: 0.625rem;
    font-weight: 600;
    line-height: 1.5;
    box-sizing: border-box;
  }
  .role-pip {
    flex: none;
    width: 0.375rem;
    height: 0.375rem;
    border-radius: 50%;
    background: var(--role-paint, var(--role-color, var(--role-default)));
    background-size: 200% 100%;
  }
  .role-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .activity {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
    color: var(--text-faint);
    font-size: 0.6875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .activity.live {
    color: var(--text-success);
  }
  .activity-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    padding: 0 8px;
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
</style>
