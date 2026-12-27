<script lang="ts">
  import { channelPermissions, listChannels } from "../lib/api";
  import type { Channel, Id } from "../lib/api";
  import { activeNow, activityLine } from "../lib/activeNow";
  import { animatedAvatarUrl } from "../lib/avatarPick";
  import { animates, motion } from "../lib/avatarMotion";
  import { accentColor, avatarSource, displayName, initials } from "../lib/format";
  import { CONNECT, grants } from "../lib/permissions";
  import { openFullProfile } from "../lib/profileModal";
  import { app, connectVoice, findUser, selectGuild, selectVoiceChannel } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Room = { name: string; joinable: boolean };

  const rooms = new Map<Id, Promise<Room>>();
  let resolved = $state<Record<Id, Room>>({});
  let joining = $state<Id | null>(null);
  let hovered = $state<Id | null>(null);
  let failure = $state<string | null>(null);

  const friendIds = $derived(
    $app.relationships.filter((entry) => entry.kind === "friend").map((entry) => entry.user.id),
  );
  const entries = $derived(
    activeNow({
      friendIds,
      rich: $app.rich,
      voiceStates: $app.voiceStates,
      presences: $app.presences,
    }),
  );
  const guildNames = $derived(Object.fromEntries($app.guilds.map((guild) => [guild.id, guild.name])));

  async function describe(guildId: Id, channelId: Id): Promise<Room> {
    const [channels, rights] = await Promise.all([
      listChannels(guildId).catch((): Channel[] => []),
      channelPermissions(channelId).catch(() => null),
    ]);
    const channel = channels.find((entry) => entry.id === channelId);
    return {
      name: channel?.name ?? "Salon vocal",
      joinable: channel !== undefined && rights !== null && grants(rights.permissions, CONNECT),
    };
  }

  $effect(() => {
    for (const entry of entries) {
      const voice = entry.voice;
      if (voice === null || rooms.has(voice.channelId)) {
        continue;
      }
      const pending = describe(voice.guildId, voice.channelId);
      rooms.set(voice.channelId, pending);
      void pending.then((room) => {
        resolved = { ...resolved, [voice.channelId]: room };
      });
    }
  });

  async function join(guildId: Id, channelId: Id): Promise<void> {
    if (joining !== null) {
      return;
    }
    joining = channelId;
    failure = null;
    await selectGuild(guildId);
    selectVoiceChannel(channelId);
    const joined = await connectVoice();
    joining = null;
    if (joined === false) {
      failure = "Impossible de rejoindre ce salon vocal.";
    }
  }

  function nicknameOf(userId: Id): string | null {
    return $app.relationships.find((entry) => entry.user.id === userId)?.nickname ?? null;
  }
</script>

<section class="active-now" aria-labelledby="active-now-title" data-testid="active-now">
  <h2 id="active-now-title">Activité en cours</h2>
  {#if entries.length === 0}
    <div class="quiet" data-testid="active-now-empty">
      <p class="lead">C'est calme pour l'instant…</p>
      <p class="muted">
        Quand un ami joue, écoute de la musique ou rejoint un salon vocal d'un serveur commun, son activité apparaît ici.
      </p>
    </div>
  {:else}
    <ul class="cards">
      {#each entries as entry (entry.userId)}
        {@const user = findUser($app, entry.userId)}
        {@const still = avatarSource(user?.avatar_url)}
        {@const picture = still !== null && animates($motion, hovered === entry.userId) ? (animatedAvatarUrl(still) ?? still) : still}
        {@const room = entry.voice === null ? null : (resolved[entry.voice.channelId] ?? null)}
        <li
          class="card"
          data-testid="active-now-card"
          data-user-id={entry.userId}
          onmouseenter={() => (hovered = entry.userId)}
          onmouseleave={() => (hovered = null)}
        >
          <button type="button" class="who" onclick={() => openFullProfile(entry.userId, entry.voice?.guildId ?? null)}>
            <span class="avatar" style:background={picture === null ? accentColor(entry.userId) : undefined}>
              {#if picture}
                <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
              {:else}
                {initials(displayName(user, entry.userId))}
              {/if}
            </span>
            <span class="who-text">
              <strong>{nicknameOf(entry.userId) ?? displayName(user, entry.userId)}</strong>
              {#if entry.activities[0]}
                <span class="muted">{activityLine(entry.activities[0])}</span>
              {:else if entry.voice !== null}
                <span class="muted">Dans un salon vocal</span>
              {/if}
            </span>
          </button>
          {#each entry.activities as activity (`${activity.kind}:${activity.name}`)}
            <div class="activity" data-testid="active-now-activity">
              <span class="mark" class:music={activity.kind === "listening"} aria-hidden="true">
                <Icon name={activity.kind === "listening" ? "music" : "gamepad"} size={18} />
              </span>
              <span class="activity-text">
                <strong>{activity.name}</strong>
                {#if activity.details}<span class="muted">{activity.details}</span>{/if}
                {#if activity.state}<span class="muted">{activity.state}</span>{/if}
              </span>
            </div>
          {/each}
          {#if entry.voice !== null}
            {@const voice = entry.voice}
            <div class="voice" data-testid="active-now-voice">
              <span class="mark voice-mark" aria-hidden="true"><Icon name="volume" size={18} /></span>
              <span class="activity-text">
                <strong>{room?.name ?? "Salon vocal"}</strong>
                <span class="muted">{guildNames[voice.guildId] ?? "Serveur commun"}</span>
              </span>
              {#if room?.joinable && $app.voice.channelId !== voice.channelId}
                <button
                  type="button"
                  class="button-primary ui-compact"
                  disabled={joining !== null}
                  data-testid="active-now-join"
                  onclick={() => void join(voice.guildId, voice.channelId)}
                >
                  {joining === voice.channelId ? "Connexion…" : "Rejoindre"}
                </button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
  {/if}
</section>

<style>
  .active-now {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
  }
  h2 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.25rem;
    font-weight: 800;
  }
  .quiet {
    text-align: center;
  }
  .lead {
    margin: 12px 0 4px;
    color: var(--text-strong);
    font-weight: 700;
  }
  .muted {
    margin: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.8125rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .quiet .muted {
    white-space: normal;
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary, rgb(0 0 0 / 20%));
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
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
    color: #fff;
    font-size: 0.75rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .who-text,
  .activity-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .who-text strong,
  .activity-text strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .activity,
  .voice {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--bg-tertiary, rgb(0 0 0 / 22%));
  }
  .mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-md);
    background-color: color-mix(in srgb, var(--text-accent) 30%, transparent);
    color: #fff;
  }
  .mark.music {
    background-color: #1db954;
  }
  .voice-mark {
    background-color: #23a55a;
  }
</style>
