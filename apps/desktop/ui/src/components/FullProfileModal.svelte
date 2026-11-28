<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { animatedAvatarUrl, idSegment, isId, request } from "../lib/api";
  import type { Id, User } from "../lib/api";
  import { motion, animates } from "../lib/avatarMotion";
  import { uiIntent } from "../lib/contextMenu";
  import { ECHO_AVATAR, OFFICIAL_AVATAR, accentColor, avatarSource, displayName, initials, localeTag } from "../lib/format";
  import { loadProfileExtras, saveNote } from "../lib/profileExtras";
  import type { Mutuals } from "../lib/profileExtras";
  import { openFullProfile } from "../lib/profileModal";
  import type { FullProfileTarget } from "../lib/profileModal";
  import {
    BADGE_LABELS,
    NICKNAME_MAX,
    NOTE_SAVE_DELAY_MS,
    RECENT_LABELS,
    bioSegments,
    durationLabel,
    hexColor,
    providerInfo,
    readDetails,
    readableText,
    sinceLabel,
    themeGradient,
  } from "../lib/profileView";
  import type { ProfileBadge, ProfileDetails } from "../lib/profileView";
  import { activeStatus } from "../lib/richPresence";
  import { NOTE_MAX, mutualTabLabel } from "../lib/socialView";
  import {
    acceptFriendRequest,
    app,
    befriend,
    blockFriend,
    closeProfile,
    findUser,
    openDirectMessage,
    removeFriend,
    richOf,
    selectGuild,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import { joinCall } from "../lib/voiceDock";
  import ActivityCard from "./ActivityCard.svelte";
  import Icon from "./Icon.svelte";
  import type { IconName } from "../lib/icons";

  type Props = { target: FullProfileTarget; onclose: () => void };
  type Tab = "about" | "activity" | "guilds" | "friends";

  const ECHO_ID = "echo";
  const PRESENCE_LABELS: Record<PresenceStatus, string> = {
    online: "En ligne",
    idle: "Absent",
    dnd: "Ne pas déranger",
    offline: "Hors ligne",
  };
  const BADGE_ICONS: Record<ProfileBadge, IconName> = {
    system: "shield-check",
    companion: "sparkle",
    bot: "server",
    active_developer: "keyboard",
    long_time_member: "clock",
  };
  const ECHO_USER: User = {
    id: "0",
    username: "echo",
    display_name: "Echo",
    avatar_url: null,
    banner_url: null,
    bio: "Compagnon intégré à rcord : il répond aux commandes **/poll**, **/timer**, **/calc**, **/convert**, **/afk**, **/recap** et **/stats** directement dans votre appareil. Ses messages ne quittent jamais ce poste.",
    custom_status: null,
  };

  let { target, onclose }: Props = $props();

  const userId = untrack(() => target.userId);
  const guildId = untrack(() => target.guildId);
  const wantsNickname = untrack(() => target.focus === "nickname");
  const wantsNote = untrack(() => target.focus === "note");
  const echo = userId === ECHO_ID;
  let closed = false;

  let loaded = $state<User | null>(null);
  let details = $state<ProfileDetails | null>(null);
  let failure = $state<string | null>(null);
  let tab = $state<Tab>("about");
  let note = $state("");
  let savedNote = $state("");
  let noteState = $state<"idle" | "saving" | "saved" | "failed">("idle");
  let mutuals = $state<Mutuals>({ guilds: [], friends: [] });
  let busy = $state(false);
  let nicknameDraft = $state("");
  let nicknameOpen = $state(false);
  let nicknameError = $state<string | null>(null);
  let nicknameInput = $state<HTMLInputElement | null>(null);
  let noteInput = $state<HTMLTextAreaElement | null>(null);
  let noteTimer: ReturnType<typeof setTimeout> | null = null;
  let now = $state(Date.now() / 1000);
  const ticker = setInterval(() => (now = Date.now() / 1000), 30_000);

  const user = $derived(echo ? ECHO_USER : (findUser($app, userId) ?? loaded));
  const self = $derived(!echo && $app.user?.id === userId);
  const official = $derived(user?.system === true);
  const relation = $derived($app.relationships.find((entry) => entry.user.id === userId) ?? null);
  const kind = $derived(relation?.kind ?? null);
  const guildProfile = $derived(guildId === null ? null : ($app.memberProfiles[userId] ?? null));
  const name = $derived(guildProfile?.nick ?? displayName(user, userId));
  const nickname = $derived(relation?.nickname ?? details?.friend_nickname ?? null);
  const presence = $derived<PresenceStatus>(echo ? "online" : ($app.presences[userId] ?? "offline"));
  const rich = $derived(richOf($app, userId));
  const customStatus = $derived(activeStatus(rich.customStatus, now));
  const voiceState = $derived(echo ? null : ($app.voiceStates[userId] ?? null));
  const moving = $derived(animates($motion, true));
  const stillAvatar = $derived(
    echo ? ECHO_AVATAR : official ? OFFICIAL_AVATAR : avatarSource(guildProfile?.avatar_url ?? user?.avatar_url),
  );
  const avatar = $derived(moving ? (animatedAvatarUrl(stillAvatar) ?? stillAvatar) : stillAvatar);
  const stillBanner = $derived(avatarSource(user?.banner_url));
  const banner = $derived(moving ? (animatedAvatarUrl(stillBanner) ?? stillBanner) : stillBanner);
  const theme = $derived(details?.theme ?? null);
  const primary = $derived(theme === null ? accentColor(echo ? "7" : userId) : hexColor(theme.primary));
  const textColor = $derived(theme === null ? null : readableText(theme.primary));
  const badges = $derived<ProfileBadge[]>(echo ? ["companion"] : (details?.badges ?? []));
  const guildName = $derived(
    guildId === null ? null : ($app.guilds.find((guild) => guild.id === guildId)?.name ?? null),
  );

  function day(seconds: number | null | undefined): string {
    if (typeof seconds !== "number" || seconds <= 0) {
      return "";
    }
    return new Date(seconds * 1000).toLocaleDateString(localeTag(), {
      day: "numeric",
      month: "long",
      year: "numeric",
    });
  }

  async function load(): Promise<void> {
    if (echo || !isId(userId)) {
      return;
    }
    const query = guildId !== null && isId(guildId) ? `?guild_id=${guildId}` : "";
    try {
      const raw = await request<Record<string, unknown>>("GET", `/users/${idSegment(userId)}${query}`);
      loaded = raw as unknown as User;
      details = readDetails(raw.details);
      note = typeof raw.note === "string" ? raw.note : "";
      savedNote = note;
    } catch {
      failure = "Ce profil n'est pas visible pour vous.";
    }
    if (!self && !closed) {
      const extras = await loadProfileExtras(userId);
      mutuals = extras.mutuals;
    }
  }

  void load().then(async () => {
    if (!closed && wantsNickname && kind === "friend") {
      openNickname();
      await tick();
      nicknameInput?.focus();
    }
    if (!closed && wantsNote) {
      await tick();
      noteInput?.focus();
    }
  });

  onDestroy(() => {
    closed = true;
    clearInterval(ticker);
    if (noteTimer !== null) {
      clearTimeout(noteTimer);
      void keepNote();
    }
  });

  function scheduleNote(): void {
    noteState = "idle";
    if (noteTimer !== null) {
      clearTimeout(noteTimer);
    }
    noteTimer = setTimeout(() => {
      noteTimer = null;
      void keepNote();
    }, NOTE_SAVE_DELAY_MS);
  }

  async function keepNote(): Promise<void> {
    const wanted = note.trim();
    if (wanted === savedNote || echo || self) {
      return;
    }
    noteState = "saving";
    const saved = await saveNote(userId, wanted);
    if (saved === null) {
      noteState = "failed";
      return;
    }
    savedNote = saved;
    noteState = "saved";
  }

  function flushNote(): void {
    if (noteTimer !== null) {
      clearTimeout(noteTimer);
      noteTimer = null;
    }
    void keepNote();
  }

  function openNickname(): void {
    nicknameDraft = nickname ?? "";
    nicknameError = null;
    nicknameOpen = true;
  }

  async function saveNickname(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const wanted = nicknameDraft.trim();
    try {
      const saved = await request<{ nickname: string | null }>(
        "PUT",
        `/users/@me/relationships/${idSegment(userId)}/nickname`,
        { nickname: wanted === "" ? null : wanted },
      );
      app.update((state) => ({
        ...state,
        relationships: state.relationships.map((entry) =>
          entry.user.id === userId ? { ...entry, nickname: saved.nickname ?? null } : entry,
        ),
      }));
      if (details !== null) {
        details = { ...details, friend_nickname: saved.nickname ?? null };
      }
      nicknameOpen = false;
    } catch {
      nicknameError = "Le surnom n'a pas pu être enregistré.";
    }
  }

  async function act(task: () => Promise<unknown>): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    await task();
    busy = false;
  }

  async function message(): Promise<void> {
    await act(async () => {
      if (await openDirectMessage(userId)) {
        onclose();
      }
    });
  }

  async function call(): Promise<void> {
    await act(async () => {
      if (await openDirectMessage(userId)) {
        const dmId = $app.activeDmId;
        onclose();
        if (dmId !== null) {
          await joinCall(dmId, false);
        }
      }
    });
  }

  function editProfile(): void {
    onclose();
    uiIntent.set({ kind: "account", section: "profiles" });
  }

  function visitGuild(guildId: Id): void {
    onclose();
    void selectGuild(guildId);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !nicknameOpen) {
      onclose();
    }
  }

  closeProfile();
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay profile-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer le profil" onclick={onclose}></button>
  <div
    class="profile"
    class:themed={theme !== null}
    role="dialog"
    aria-modal="true"
    aria-labelledby="full-profile-name"
    data-testid="full-profile"
    data-user-id={userId}
    style:--profile-primary={primary}
    style:--profile-accent={theme === null ? primary : hexColor(theme.accent)}
    style:--profile-text={textColor ?? undefined}
    style:background-image={themeGradient(theme) ?? undefined}
    use:focusTrap
  >
    <div
      class="banner"
      data-testid="full-profile-banner"
      data-animated={banner !== stillBanner}
      style:background-color={primary}
      style:background-image={banner === null ? undefined : `url("${banner}")`}
    >
      <button type="button" class="close" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </div>

    <div class="head">
      <div
        class="avatar-wrap"
        class:decorated={details?.avatar_decoration != null}
        class:spin={moving}
        data-decoration={details?.avatar_decoration ?? undefined}
        data-testid="full-profile-avatar"
      >
        <span class="avatar" style:background={avatar === null ? primary : undefined}>
          {#if avatar}
            <img src={avatar} alt="" referrerpolicy="no-referrer" data-animated={avatar !== stillAvatar} />
          {:else}
            {initials(name)}
          {/if}
        </span>
        <span class="dot {presence}" title={PRESENCE_LABELS[presence]}></span>
      </div>
      {#if !echo}
        <div class="actions">
          {#if self}
            <button type="button" class="button-primary" data-testid="full-profile-edit" onclick={editProfile}>
              <Icon name="pencil" size={16} />
              Modifier le profil
            </button>
          {:else if !official}
            <button
              type="button"
              class="button-primary"
              disabled={busy || kind === "blocked"}
              data-testid="full-profile-message"
              onclick={() => void message()}
            >
              <Icon name="message" size={16} />
              Envoyer un message
            </button>
            <button
              type="button"
              class="icon-button action"
              title="Appeler"
              aria-label={`Appeler ${name}`}
              disabled={busy || kind === "blocked"}
              data-testid="full-profile-call"
              onclick={() => void call()}
            >
              <Icon name="phone" size={18} />
            </button>
            {#if kind === null}
              <button
                type="button"
                class="icon-button action"
                title="Ajouter en ami"
                aria-label={`Ajouter ${name} en ami`}
                disabled={busy}
                data-testid="full-profile-befriend"
                onclick={() => void act(() => befriend(userId))}
              >
                <Icon name="user-plus" size={18} />
              </button>
            {:else if kind === "pending_in"}
              <button
                type="button"
                class="button-secondary"
                disabled={busy}
                onclick={() => void act(() => acceptFriendRequest(userId))}
              >
                Accepter la demande
              </button>
            {:else if kind === "pending_out"}
              <button type="button" class="button-secondary" disabled>Demande envoyée</button>
            {:else if kind === "friend"}
              <button
                type="button"
                class="button-secondary"
                disabled={busy}
                data-testid="full-profile-unfriend"
                onclick={() => void act(() => removeFriend(userId))}
              >
                Retirer l'ami
              </button>
            {/if}
            {#if kind === "blocked"}
              <button
                type="button"
                class="button-secondary"
                disabled={busy}
                onclick={() => void act(() => removeFriend(userId))}
              >
                Débloquer
              </button>
            {:else}
              <button
                type="button"
                class="icon-button action danger"
                title="Bloquer"
                aria-label={`Bloquer ${name}`}
                disabled={busy}
                data-testid="full-profile-block"
                onclick={() => void act(() => blockFriend(userId))}
              >
                <Icon name="ban" size={18} />
              </button>
            {/if}
          {/if}
        </div>
      {/if}
    </div>

    <div class="card">
      <div class="identity">
        <h2 id="full-profile-name" data-testid="full-profile-name">{name}</h2>
        {#if badges.length > 0}
          <ul class="badges" aria-label="Badges">
            {#each badges as badge (badge)}
              <li class="badge {badge}" title={BADGE_LABELS[badge]} data-testid="full-profile-badge" data-badge={badge}>
                <Icon name={BADGE_ICONS[badge]} size={14} />
                <span>{BADGE_LABELS[badge]}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
      <p class="handle">
        <span>@{user?.username ?? userId}</span>
        {#if details?.pronouns}
          <span class="pronouns" data-testid="full-profile-pronouns">{details.pronouns}</span>
        {/if}
        {#if guildProfile?.nick}
          <span class="muted">{displayName(user, userId)}</span>
        {/if}
      </p>
      {#if kind === "friend"}
        <div class="nickname" data-testid="full-profile-nickname">
          {#if nicknameOpen}
            <form onsubmit={saveNickname}>
              <input
                class="ui-field"
                type="text"
                maxlength={NICKNAME_MAX}
                placeholder="Surnom visible de vous seul"
                bind:value={nicknameDraft}
                bind:this={nicknameInput}
                data-testid="full-profile-nickname-input"
                aria-label="Surnom d'ami"
                onkeydown={(event) => {
                  if (event.key === "Escape") {
                    event.stopPropagation();
                    nicknameOpen = false;
                  }
                }}
              />
              <button type="submit" class="button-primary ui-compact" data-testid="full-profile-nickname-save">Enregistrer</button>
            </form>
            {#if nicknameError}
              <p class="ui-alert danger" role="alert">{nicknameError}</p>
            {/if}
          {:else}
            <span>
              {#if nickname}
                Votre surnom : <strong data-testid="full-profile-nickname-value">{nickname}</strong>
              {:else}
                Aucun surnom d'ami
              {/if}
            </span>
            <button type="button" class="ui-link" data-testid="full-profile-nickname-edit" onclick={openNickname}>
              {nickname ? "Modifier" : "Ajouter un surnom"}
            </button>
          {/if}
        </div>
      {/if}
      {#if customStatus}
        <p class="status">
          {#if customStatus.emoji}<span aria-hidden="true">{customStatus.emoji}</span>{/if}
          <span>{customStatus.text ?? ""}</span>
        </p>
      {/if}

      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {/if}

      <div class="ui-tabs tabs" role="tablist" aria-label="Sections du profil">
        <button type="button" class="ui-tab" role="tab" aria-selected={tab === "about"} data-testid="full-profile-tab-about" onclick={() => (tab = "about")}>
          À propos
        </button>
        <button type="button" class="ui-tab" role="tab" aria-selected={tab === "activity"} data-testid="full-profile-tab-activity" onclick={() => (tab = "activity")}>
          Activité
        </button>
        {#if !self && !echo}
          <button type="button" class="ui-tab" role="tab" aria-selected={tab === "guilds"} data-testid="full-profile-tab-guilds" onclick={() => (tab = "guilds")}>
            {mutualTabLabel("guilds", mutuals.guilds.length)}
          </button>
          <button type="button" class="ui-tab" role="tab" aria-selected={tab === "friends"} data-testid="full-profile-tab-friends" onclick={() => (tab = "friends")}>
            {mutualTabLabel("friends", mutuals.friends.length)}
          </button>
        {/if}
      </div>

      <div class="panel" role="tabpanel" data-testid={`full-profile-panel-${tab}`}>
        {#if tab === "about"}
          {#if guildProfile?.bio}
            <section>
              <h3>Sur {guildName ?? "ce serveur"}</h3>
              <p class="bio">{guildProfile.bio}</p>
            </section>
          {/if}
          <section>
            <h3>À propos de moi</h3>
            {#if user?.bio}
              <p class="bio" data-testid="full-profile-bio">
                {#each bioSegments(user.bio) as segment, index (index)}
                  {#if segment.kind === "break"}
                    <br />
                  {:else if segment.kind === "bold"}
                    <strong>{segment.text}</strong>
                  {:else if segment.kind === "italic"}
                    <em>{segment.text}</em>
                  {:else if segment.kind === "strike"}
                    <s>{segment.text}</s>
                  {:else if segment.kind === "code"}
                    <code>{segment.text}</code>
                  {:else if segment.kind === "link"}
                    <a href={segment.href} target="_blank" rel="noopener noreferrer">{segment.text}</a>
                  {:else}
                    {segment.text}
                  {/if}
                {/each}
              </p>
            {:else}
              <p class="ui-empty">Aucune bio renseignée.</p>
            {/if}
          </section>
          {#if details !== null}
            <section class="dates">
              <div>
                <h3>Membre de rcord depuis</h3>
                <p data-testid="full-profile-created">{day(details.created_at)}</p>
              </div>
              {#if details.guild_joined_at !== null}
                <div>
                  <h3>Membre de {guildName ?? "ce serveur"} depuis</h3>
                  <p data-testid="full-profile-joined">{day(details.guild_joined_at)}</p>
                </div>
              {/if}
            </section>
          {/if}
          {#if (details?.showcase_games.length ?? 0) > 0}
            <section>
              <h3>Jeux préférés</h3>
              <ul class="games">
                {#each details?.showcase_games ?? [] as game (game)}
                  <li class="game" data-testid="full-profile-game">
                    <span class="game-mark" aria-hidden="true"><Icon name="gamepad" size={18} /></span>
                    <span>{game}</span>
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
          {#if (details?.connections.length ?? 0) > 0}
            <section>
              <h3>Comptes liés</h3>
              <ul class="connections">
                {#each details?.connections ?? [] as account (account.provider)}
                  {@const info = providerInfo(account.provider)}
                  <li class="connection" data-testid="full-profile-connection" data-provider={account.provider}>
                    <span class="provider" style:background-color={info.color} aria-hidden="true">
                      <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                        <path d={info.glyph} />
                      </svg>
                    </span>
                    <span class="connection-text">
                      <strong>{account.display_name}</strong>
                      <span class="muted">{info.label}{account.visible ? "" : " · masqué"}</span>
                    </span>
                    {#if account.url}
                      <a
                        class="icon-button"
                        href={account.url}
                        target="_blank"
                        rel="noopener noreferrer"
                        title={`Ouvrir ${info.label}`}
                        aria-label={`Ouvrir le compte ${info.label} de ${name}`}
                        data-testid="full-profile-connection-link"
                      >
                        <Icon name="external" size={16} />
                      </a>
                    {/if}
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
          {#if !self && !echo && !official}
            <section>
              <label class="note">
                <span class="note-head">
                  <h3>Note</h3>
                  <span class="counter">{Array.from(note).length} / {NOTE_MAX}</span>
                </span>
                <textarea
                  class="ui-field"
                  rows="2"
                  maxlength={NOTE_MAX}
                  placeholder="Ajouter une note…"
                  data-testid="full-profile-note"
                  bind:this={noteInput}
                  bind:value={note}
                  oninput={scheduleNote}
                  onblur={flushNote}
                ></textarea>
              </label>
              <p class="hint" role="status" data-testid="full-profile-note-status">
                {#if noteState === "saving"}
                  Enregistrement…
                {:else if noteState === "saved"}
                  Note enregistrée, visible de vous seul.
                {:else if noteState === "failed"}
                  La note n'a pas pu être enregistrée.
                {:else}
                  Visible de vous seul, enregistrée automatiquement.
                {/if}
              </p>
            </section>
          {/if}
        {:else if tab === "activity"}
          <section>
            <h3>Activité en cours</h3>
            {#if voiceState !== null}
              <p class="voice-now" data-testid="full-profile-voice">
                <Icon name="volume" size={16} />
                {voiceState.guildId === null ? "En appel privé" : "Dans un salon vocal"}
              </p>
            {/if}
            {#each rich.activities as activity (`${activity.kind}:${activity.name}`)}
              <ActivityCard {activity} />
            {:else}
              {#if voiceState === null}
                <p class="ui-empty">Aucune activité en ce moment.</p>
              {/if}
            {/each}
          </section>
          <section>
            <h3>Activité récente</h3>
            {#if (details?.recent_activities.length ?? 0) === 0}
              <p class="ui-empty">Aucune activité récente partagée.</p>
            {:else}
              <ul class="recent">
                {#each details?.recent_activities ?? [] as entry, index (index)}
                  <li data-testid="full-profile-recent">
                    <span class="game-mark" aria-hidden="true">
                      <Icon name={entry.kind === "listening" ? "music" : "gamepad"} size={16} />
                    </span>
                    <span class="recent-text">
                      <span class="muted">{RECENT_LABELS[entry.kind]}</span>
                      <strong>{entry.name}</strong>
                      {#if entry.details}<span class="muted">{entry.details}</span>{/if}
                    </span>
                    <span class="recent-time">
                      <span data-testid="full-profile-recent-duration">{durationLabel(entry.ended_at - entry.started_at)}</span>
                      <span class="muted">{sinceLabel(entry.ended_at, now)}</span>
                    </span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        {:else if tab === "guilds"}
          <ul class="mutuals" data-testid="full-profile-mutual-guilds">
            {#each mutuals.guilds as guild (guild.id)}
              {@const picture = avatarSource(guild.icon_url)}
              <li>
                <button type="button" class="mutual" onclick={() => visitGuild(guild.id)}>
                  <span class="mutual-mark" style:background={picture === null ? accentColor(guild.id) : undefined}>
                    {#if picture}<img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />{:else}{initials(guild.name)}{/if}
                  </span>
                  <span>{guild.name}</span>
                </button>
              </li>
            {:else}
              <li class="ui-empty">Aucun serveur en commun.</li>
            {/each}
          </ul>
        {:else}
          <ul class="mutuals" data-testid="full-profile-mutual-friends">
            {#each mutuals.friends as friend (friend.id)}
              {@const picture = avatarSource(friend.avatar_url)}
              <li>
                <button type="button" class="mutual" onclick={() => openFullProfile(friend.id, guildId)}>
                  <span class="mutual-mark round" style:background={picture === null ? accentColor(friend.id) : undefined}>
                    {#if picture}<img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />{:else}{initials(displayName(friend))}{/if}
                  </span>
                  <span>{displayName(friend)}</span>
                </button>
              </li>
            {:else}
              <li class="ui-empty">Aucun ami en commun.</li>
            {/each}
          </ul>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .profile-overlay {
    z-index: 40;
  }
  .profile {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(600px, 100%);
    max-height: min(860px, 100%);
    overflow-y: auto;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xl);
    background-color: var(--surface-glass);
    -webkit-backdrop-filter: blur(var(--blur)) saturate(140%);
    backdrop-filter: blur(var(--blur)) saturate(140%);
    color: var(--text-normal);
    box-shadow: var(--shadow-lg);
  }
  .profile.themed {
    padding: 4px;
    color: var(--profile-text);
  }
  .banner {
    position: relative;
    flex: none;
    height: 210px;
    border-radius: calc(var(--radius-xl) - 2px) calc(var(--radius-xl) - 2px) 0 0;
    background-position: center;
    background-size: cover;
  }
  .close {
    position: absolute;
    top: 10px;
    right: 10px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 50%;
    background-color: rgb(0 0 0 / 55%);
    color: #fff;
    cursor: pointer;
  }
  .head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    padding: 0 20px;
    margin-top: -64px;
  }
  .avatar-wrap {
    position: relative;
    flex: none;
    width: 132px;
    height: 132px;
    padding: 6px;
    border-radius: 50%;
    background-color: var(--bg-floating, var(--surface-glass));
  }
  .avatar-wrap.decorated::before {
    position: absolute;
    inset: -2px;
    z-index: 0;
    border-radius: 50%;
    content: "";
  }
  .avatar-wrap.spin.decorated::before {
    animation: decoration-turn 6s linear infinite;
  }
  .avatar-wrap[data-decoration="aurora"]::before {
    background: conic-gradient(#5eead4, #818cf8, #f0abfc, #5eead4);
  }
  .avatar-wrap[data-decoration="ember"]::before {
    background: conic-gradient(#f97316, #ef4444, #facc15, #f97316);
  }
  .avatar-wrap[data-decoration="frost"]::before {
    background: conic-gradient(#e0f2fe, #7dd3fc, #c4b5fd, #e0f2fe);
  }
  .avatar-wrap[data-decoration="neon"]::before {
    background: conic-gradient(#22d3ee, #a3e635, #f472b6, #22d3ee);
    filter: drop-shadow(0 0 8px #22d3ee);
  }
  .avatar-wrap[data-decoration="sakura"]::before {
    background: conic-gradient(#fbcfe8, #f9a8d4, #fde68a, #fbcfe8);
  }
  .avatar-wrap[data-decoration="gold"]::before {
    background: conic-gradient(#fde68a, #b45309, #fcd34d, #fde68a);
  }
  @keyframes decoration-turn {
    to {
      transform: rotate(1turn);
    }
  }
  .avatar {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border: 4px solid var(--bg-floating, #1e1f22);
    border-radius: 50%;
    box-sizing: border-box;
    color: #fff;
    font-size: 2.5rem;
    font-weight: 800;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .dot {
    position: absolute;
    right: 10px;
    bottom: 10px;
    z-index: 2;
    width: 26px;
    height: 26px;
    border: 5px solid var(--bg-floating, #1e1f22);
    border-radius: 50%;
    box-sizing: border-box;
    background-color: var(--status-offline, #80848e);
  }
  .dot.online {
    background-color: var(--status-online, #23a55a);
  }
  .dot.idle {
    background-color: var(--status-idle, #f0b232);
  }
  .dot.dnd {
    background-color: var(--status-dnd, #f23f43);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding-bottom: 12px;
  }
  .action {
    width: 38px;
    height: 38px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary, rgb(0 0 0 / 25%));
  }
  .action.danger {
    color: var(--text-danger);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 12px 16px 16px;
    padding: 16px;
    border-radius: var(--radius-lg);
    background-color: var(--bg-floating, rgb(17 18 20 / 92%));
    color: var(--text-normal);
  }
  .identity {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  h2 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.5rem;
    font-weight: 800;
    overflow-wrap: anywhere;
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 4px 6px;
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary, rgb(0 0 0 / 30%));
    list-style: none;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px;
    border-radius: var(--radius-pill, 999px);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .badge.system {
    background-color: #4f46e5;
    color: #fff;
  }
  .badge.companion {
    background-color: #0e7490;
    color: #fff;
  }
  .badge.bot {
    background-color: #5865f2;
    color: #fff;
  }
  .badge.active_developer {
    background-color: #166534;
    color: #fff;
  }
  .badge.long_time_member {
    background-color: #92400e;
    color: #fff;
  }
  .handle {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    color: var(--text-muted);
  }
  .pronouns {
    padding-left: 8px;
    border-left: 1px solid var(--border-muted);
  }
  .nickname,
  .nickname form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 0.875rem;
  }
  .nickname input {
    flex: 1;
    min-width: 160px;
  }
  .status,
  .voice-now {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
  .tabs {
    margin-top: 4px;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-height: 140px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 0.75rem;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .bio {
    margin: 0;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .bio code {
    padding: 0 4px;
    border-radius: 4px;
    background-color: var(--bg-secondary, rgb(0 0 0 / 30%));
  }
  .bio a {
    color: var(--text-link, var(--text-accent));
  }
  .dates {
    flex-direction: row;
    flex-wrap: wrap;
    gap: 24px;
  }
  .dates p {
    margin: 4px 0 0;
  }
  .games,
  .connections,
  .recent,
  .mutuals {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .games,
  .connections {
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  }
  .game,
  .connection,
  .recent li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary, rgb(0 0 0 / 22%));
  }
  .game-mark,
  .provider {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-md);
    background-color: color-mix(in srgb, var(--profile-accent) 35%, transparent);
    color: #fff;
  }
  .connection-text,
  .recent-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .connection-text strong,
  .recent-text strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .recent-time {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 0.8125rem;
    white-space: nowrap;
  }
  .muted {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .note {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .note-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .counter,
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .mutual {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .mutual:hover {
    background-color: var(--bg-hover);
  }
  .mutual-mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    overflow: hidden;
    border-radius: var(--radius-md);
    color: #fff;
    font-weight: 700;
  }
  .mutual-mark.round {
    border-radius: 50%;
  }
  .mutual-mark img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  @media (max-width: 640px) {
    .head {
      flex-direction: column;
      align-items: flex-start;
    }
    .actions {
      justify-content: flex-start;
    }
    .banner {
      height: 150px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .avatar-wrap.spin.decorated::before {
      animation: none;
    }
  }
</style>
