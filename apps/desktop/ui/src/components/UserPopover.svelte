<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { animatedAvatarUrl } from "../lib/avatarPick";
  import { animates, motion } from "../lib/avatarMotion";
  import { openFullProfile } from "../lib/profileModal";
  import type { Id, ProfilePatch } from "../lib/api";
  import { hexOf } from "../lib/accent";
  import { OFFICIAL_AVATAR, accentColor, avatarSource, displayName, formatDate, initials } from "../lib/format";
  import { roleColor } from "../lib/permissions";
  import { loadOwnProfile, loadProfileExtras, saveNote } from "../lib/profileExtras";
  import { readDetails, shownBadges } from "../lib/profileView";
  import { openContextMenu, uiIntent } from "../lib/contextMenu";
  import type { Mutuals } from "../lib/profileExtras";
  import { NOTE_MAX, mutualTabLabel } from "../lib/socialView";
  import { activeStatus } from "../lib/richPresence";
  import ActivityCard from "./ActivityCard.svelte";
  import RcordBadge from "./RcordBadge.svelte";
  import {
    VOLUME_PERCENT_MAX,
    acceptFriendRequest,
    app,
    befriend,
    changeAvatar,
    changeBanner,
    findUser,
    isCloseFriend,
    memberModerationRights,
    openDirectMessage,
    openProfile,
    openReport,
    removeFriend,
    richOf,
    rolesOf,
    saveProfile,
    selectGuild,
    setUserVolume,
    timeoutEnd,
    toggleCloseFriend,
  } from "../lib/store";
  import { banMember, kickMember, timeoutMember } from "../lib/moderation";
  import type { Attempt, PresenceStatus } from "../lib/store";
  import Icon from "./Icon.svelte";
  import OfficialBadge from "./OfficialBadge.svelte";
  import ProfileConnections from "./ProfileConnections.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import { CUSTOM_DURATION, DURATION_UNITS, TIMEOUT_PRESETS, customDuration } from "../lib/timeoutDurations";
  import type { DurationUnit } from "../lib/timeoutDurations";

  type Props = {
    userId: Id;
    x: number;
    y: number;
    intent?: "timeout";
    onclose: () => void;
  };

  const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";
  const CARD_WIDTH = 320;
  const CARD_HEIGHT = 480;
  const BIO_MAX = 190;
  const STATUS_MAX = 128;
  const PRESENCE_LABELS: Record<PresenceStatus, string> = {
    online: "En ligne",
    idle: "Absent",
    dnd: "Ne pas déranger",
    offline: "Hors ligne",
  };

  type ModAction = "kick" | "ban" | "timeout" | "untimeout";

  type Tab = "profile" | "guilds" | "friends";

  type Choice = { label: string; seconds: number };

  const ACTION_TITLES: Record<ModAction, string> = {
    kick: "Expulser du serveur",
    ban: "Bannir du serveur",
    timeout: "Exclure temporairement",
    untimeout: "Lever l'exclusion temporaire",
  };
  const TIMEOUT_CHOICES: readonly Choice[] = [
    ...TIMEOUT_PRESETS.map((preset) => ({ label: preset.label, seconds: preset.seconds })),
    { label: "Durée personnalisée…", seconds: CUSTOM_DURATION },
  ];
  const PURGE_CHOICES: readonly Choice[] = [
    { label: "Ne rien supprimer", seconds: 0 },
    { label: "La dernière heure", seconds: 3_600 },
    { label: "Les 6 dernières heures", seconds: 21_600 },
    { label: "Les 12 dernières heures", seconds: 43_200 },
    { label: "Les dernières 24 heures", seconds: 86_400 },
    { label: "Les 3 derniers jours", seconds: 259_200 },
    { label: "Les 7 derniers jours", seconds: 604_800 },
  ];
  const REASON_MAX = 512;

  let { userId, x, y, intent, onclose }: Props = $props();

  let editing = $state(false);
  let busy = $state(false);
  let form = $state({ displayName: "", customStatus: "", bio: "" });
  let imageError = $state<string | null>(null);
  let action = $state<ModAction | null>(null);
  let reason = $state("");
  let duration = $state(600);
  let primed = false;
  let customAmount = $state("");
  let customUnit = $state<DurationUnit>("minutes");
  let purge = $state(0);
  let modError = $state<string | null>(null);
  let modDone = $state<string | null>(null);
  let tab = $state<Tab>("profile");
  let note = $state("");
  let savedNote = $state("");
  let noteState = $state<"idle" | "saved" | "failed">("idle");
  let mutuals = $state<Mutuals>({ guilds: [], friends: [] });
  let loadedPronouns = $state<string | null>(null);
  let connectionsRaw = $state<unknown[]>([]);
  let detailsRaw = $state<unknown>(null);

  const user = $derived(findUser($app, userId));
  const self = $derived($app.user?.id === userId);
  const official = $derived(user?.system === true);
  const inGuild = $derived($app.mode === "guild" && $app.activeGuildId !== null);
  const profile = $derived(inGuild ? ($app.memberProfiles[userId] ?? null) : null);
  const globalName = $derived(displayName(user, userId));
  const name = $derived(profile?.nick ?? globalName);
  const presence = $derived<PresenceStatus>($app.presences[userId] ?? "offline");
  const rich = $derived(richOf($app, userId));
  const customStatus = $derived(activeStatus(rich.customStatus, Date.now() / 1000));
  const roles = $derived($app.mode === "guild" ? rolesOf($app, userId) : []);
  const accent = $derived(
    (profile?.accent_color == null ? null : hexOf(profile.accent_color)) ??
      roles.map((role) => roleColor(role.color)).find((color) => color !== null) ??
      accentColor(userId),
  );
  const stillAvatar = $derived(
    user?.system === true ? OFFICIAL_AVATAR : avatarSource(profile?.avatar_url ?? user?.avatar_url),
  );
  const avatar = $derived(animates($motion, true) ? (animatedAvatarUrl(stillAvatar) ?? stillAvatar) : stillAvatar);
  const stillBanner = $derived(avatarSource(user?.banner_url));
  const banner = $derived(animates($motion, true) ? (animatedAvatarUrl(stillBanner) ?? stillBanner) : stillBanner);
  const pronouns = $derived(loadedPronouns);
  const loadedDetails = $derived(readDetails(detailsRaw));
  const medals = $derived(shownBadges(loadedDetails?.badges ?? [], loadedDetails?.ranked_badges ?? []));
  const rankedMedals = $derived(loadedDetails?.ranked_badges ?? []);
  const rights = $derived(memberModerationRights($app, userId));
  const silencedUntil = $derived(inGuild ? timeoutEnd($app, userId) : null);
  const canReport = $derived(inGuild && !self);
  const moderates = $derived(
    rights.kick || rights.ban || rights.timeout || (rights.untimeout && silencedUntil !== null),
  );
  const relation = $derived(
    $app.relationships.find((entry) => entry.user.id === userId)?.kind ?? null,
  );
  const closeFriend = $derived(relation === "friend" && isCloseFriend($app, userId));
  const volume = $derived($app.userVolumes[userId] ?? 100);
  let cardHeight = $state(CARD_HEIGHT);

  const left = $derived(Math.max(8, Math.min(x, window.innerWidth - CARD_WIDTH - 8)));
  const top = $derived(
    Math.max(
      8,
      Math.min(y, window.innerHeight - Math.min(cardHeight, window.innerHeight - 16) - 8),
    ),
  );
  const maxHeight = $derived(Math.max(window.innerHeight - top - 8, 120));

  const viewerId = $derived($app.user?.id ?? null);

  $effect(() => {
    if (intent === "timeout" && !primed) {
      primed = true;
      action = "timeout";
      duration = CUSTOM_DURATION;
    }
  });

  $effect(() => {
    if (viewerId === null) {
      return;
    }
    let stale = false;
    const context = untrack(() => (inGuild ? $app.activeGuildId : null));
    if (viewerId === userId) {
      void loadOwnProfile(userId, context).then((own) => {
        if (!stale) {
          connectionsRaw = own.connections;
          detailsRaw = own.details;
        }
      });
    } else {
      void loadProfileExtras(userId, context).then((extras) => {
        if (!stale) {
          note = extras.note;
          savedNote = extras.note;
          mutuals = extras.mutuals;
          loadedPronouns = extras.pronouns;
          connectionsRaw = extras.connections;
          detailsRaw = extras.details;
        }
      });
    }
    return () => {
      stale = true;
    };
  });

  function addConnection(): void {
    onclose();
    uiIntent.set({ kind: "account", section: "connections" });
  }

  async function keepNote(): Promise<void> {
    const wanted = note.trim();
    if (wanted === savedNote) {
      return;
    }
    const saved = await saveNote(userId, wanted);
    if (saved === null) {
      noteState = "failed";
      return;
    }
    savedNote = saved;
    note = saved;
    noteState = "saved";
  }

  function visitGuild(guildId: Id): void {
    onclose();
    void selectGuild(guildId);
  }

  function visitFriend(friendId: Id): void {
    openProfile(friendId, x, y);
  }

  function showFull(): void {
    const target = userId;
    const guildId = inGuild ? $app.activeGuildId : null;
    openFullProfile(target, guildId);
    onclose();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  function focusCard(node: HTMLElement): void {
    node.focus();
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

  function startEdit(): void {
    form = {
      displayName: user?.display_name ?? "",
      customStatus: user?.custom_status ?? "",
      bio: user?.bio ?? "",
    };
    imageError = null;
    editing = true;
  }

  async function pickImage(event: Event, kind: "avatar" | "banner"): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null) {
      return;
    }
    await act(async () => {
      const outcome = kind === "avatar" ? await changeAvatar(file) : await changeBanner(file);
      imageError = outcome.ok ? null : outcome.error;
    });
  }

  async function dropBanner(): Promise<void> {
    await act(async () => {
      const outcome = await changeBanner(null);
      imageError = outcome.ok ? null : outcome.error;
    });
  }

  function optional(value: string): string | null {
    const trimmed = value.trim();
    return trimmed === "" ? null : trimmed;
  }

  async function submitProfile(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const patch: ProfilePatch = {
      display_name: optional(form.displayName),
      custom_status: optional(form.customStatus),
      bio: optional(form.bio),
    };
    await act(async () => {
      if (await saveProfile(patch)) {
        editing = false;
      }
    });
  }

  function chooseAction(next: ModAction): void {
    action = action === next ? null : next;
    reason = "";
    modError = null;
    modDone = null;
  }

  function cancelAction(): void {
    action = null;
    reason = "";
    modError = null;
  }

  function doneMessage(done: ModAction, target: string): string {
    if (done === "kick") {
      return `${target} a été expulsé du serveur.`;
    }
    if (done === "ban") {
      return `${target} a été banni du serveur.`;
    }
    if (done === "untimeout") {
      return `L'exclusion de ${target} est levée.`;
    }
    const until = timeoutEnd($app, userId);
    return until === null
      ? `${target} est exclu temporairement.`
      : `${target} est exclu jusqu'au ${formatDate(until)}.`;
  }

  async function confirmAction(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const chosen = action;
    const target = name;
    if (busy || chosen === null) {
      return;
    }
    busy = true;
    modError = null;
    let outcome: Attempt<void>;
    if (chosen === "kick") {
      outcome = await kickMember(userId, reason);
    } else if (chosen === "ban") {
      outcome = await banMember(userId, reason, purge);
    } else if (chosen === "timeout" && duration === CUSTOM_DURATION) {
      const custom = customDuration(customAmount, customUnit);
      outcome = custom.ok
        ? await timeoutMember(userId, custom.seconds, reason)
        : { ok: false, error: custom.error };
    } else {
      outcome = await timeoutMember(userId, chosen === "timeout" ? duration : null, reason);
    }
    busy = false;
    if (outcome.ok) {
      action = null;
      reason = "";
      modDone = doneMessage(chosen, target);
    } else {
      modError = outcome.error;
    }
  }

  function reportUser(): void {
    const guildId = $app.activeGuildId;
    if (guildId !== null) {
      openReport({ kind: "user", guildId, userId });
    }
  }

  function onVolume(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    setUserVolume(userId, Number(input.value));
  }
</script>

<svelte:window onkeydown={onKey} />

<button type="button" class="backdrop" aria-label="Fermer la carte de profil" onclick={onclose}
></button>

<div
  class="card"
  role="dialog"
  aria-modal="true"
  aria-labelledby="user-popover-name"
  tabindex="-1"
  data-testid="user-popover"
  oncontextmenu={(event) => openContextMenu(event, { kind: "member", userId })}
  style:left={`${left}px`}
  style:top={`${top}px`}
  style:max-height={`${maxHeight}px`}
  bind:clientHeight={cardHeight}
  use:focusTrap
  use:focusCard
>
  <div
    class="banner"
    style:background-color={accent}
    style:background-image={banner === null ? undefined : `url("${banner}")`}
  ></div>
  <div class="identity">
    <button
      type="button"
      class="avatar"
      style:background={avatar === null ? accent : undefined}
      title="Voir le profil complet"
      aria-label={`Voir le profil complet de ${name}`}
      onclick={showFull}
    >
      {#if avatar}
        <img src={avatar} alt="" referrerpolicy="no-referrer" />
      {:else}
        {initials(name)}
      {/if}
      <span class="dot rcord-presence {presence}" title={PRESENCE_LABELS[presence]}></span>
    </button>
    <div class="names">
      <strong id="user-popover-name" data-testid="user-popover-name">{name}</strong>
      {#if official}
        <OfficialBadge />
      {:else if user?.bot === true}
        {#if user.official === true}
          <OfficialBadge kind="bot" />
        {/if}
        <span class="ui-badge" data-testid="user-popover-bot">APP</span>
      {/if}
      {#if closeFriend}
        <span class="close-badge" data-testid="user-popover-close-badge">
          <Icon name="star" size={12} />
          Ami proche
        </span>
      {/if}
      {#if profile?.nick}
        <span class="username">{globalName}</span>
      {/if}
      <span class="username">@{user?.username ?? userId}{#if pronouns} · <span data-testid="user-popover-pronouns">{pronouns}</span>{/if}</span>
      {#if medals.length + rankedMedals.length > 0}
        <ul class="medals" aria-label="Badges" data-testid="user-popover-badges">
          {#each medals as badge (badge)}
            <li><RcordBadge item={badge} size={18} /></li>
          {/each}
          {#each rankedMedals as entry (entry.kind)}
            <li><RcordBadge item={entry} size={18} /></li>
          {/each}
        </ul>
      {/if}
      <span class="presence">{PRESENCE_LABELS[presence]}</span>
      <button type="button" class="ui-link full-link" data-testid="user-popover-full-profile" onclick={showFull}>
        Voir le profil
      </button>
    </div>
  </div>

  {#if editing}
    <form class="profile-form" onsubmit={submitProfile}>
      <label class="ui-form-label">
        Nom affiché
        <input class="ui-field" type="text" bind:value={form.displayName} maxlength="32" />
      </label>
      <label class="ui-form-label">
        Statut personnalisé
        <input class="ui-field" type="text" bind:value={form.customStatus} maxlength={STATUS_MAX} />
      </label>
      <label class="ui-form-label">
        Bio <span class="counter">{Array.from(form.bio).length} / {BIO_MAX}</span>
        <textarea class="ui-field" bind:value={form.bio} maxlength={BIO_MAX} rows="3"></textarea>
      </label>
      <div class="ui-actions images">
        <label class="button-quiet file">
          <Icon name="upload" size={14} />
          Avatar
          <input type="file" accept={IMAGE_TYPES} onchange={(event) => void pickImage(event, "avatar")} />
        </label>
        <label class="button-quiet file">
          <Icon name="image" size={14} />
          Bannière
          <input
            type="file"
            accept={IMAGE_TYPES}
            data-testid="banner-input"
            onchange={(event) => void pickImage(event, "banner")}
          />
        </label>
        {#if user?.banner_url}
          <button type="button" class="button-quiet" disabled={busy} onclick={() => void dropBanner()}>
            Retirer la bannière
          </button>
        {/if}
      </div>
      <p class="hint">GIF animés acceptés : avatar 256 × 256, bannière 960 × 540 au plus (10 Mio).</p>
      {#if imageError}
        <p class="ui-alert danger" role="alert">{imageError}</p>
      {/if}
      <div class="ui-actions">
        <button class="button-primary" type="submit" disabled={busy}>Enregistrer</button>
        <button type="button" class="button-quiet" onclick={() => (editing = false)}>Annuler</button>
      </div>
    </form>
  {:else}
    {#if !self}
      <div class="ui-tabs tabs" role="tablist" aria-label="Sections du profil">
        <button
          type="button"
          class="ui-tab"
          role="tab"
          aria-selected={tab === "profile"}
          data-testid="profile-tab-profile"
          onclick={() => (tab = "profile")}
        >
          Profil
        </button>
        <button
          type="button"
          class="ui-tab"
          role="tab"
          aria-selected={tab === "guilds"}
          data-testid="profile-tab-guilds"
          onclick={() => (tab = "guilds")}
        >
          {mutualTabLabel("guilds", mutuals.guilds.length)}
        </button>
        <button
          type="button"
          class="ui-tab"
          role="tab"
          aria-selected={tab === "friends"}
          data-testid="profile-tab-friends"
          onclick={() => (tab = "friends")}
        >
          {mutualTabLabel("friends", mutuals.friends.length)}
        </button>
      </div>
    {/if}
    {#if tab === "guilds"}
      <ul class="mutuals" data-testid="mutual-guilds">
        {#each mutuals.guilds as guild (guild.id)}
          {@const picture = avatarSource(guild.icon_url)}
          <li>
            <button type="button" class="mutual" data-testid="mutual-guild" onclick={() => visitGuild(guild.id)}>
              <span class="mutual-mark" style:background={picture === null ? accentColor(guild.id) : undefined}>
                {#if picture}
                  <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else}
                  {initials(guild.name)}
                {/if}
              </span>
              <span class="mutual-name">{guild.name}</span>
            </button>
          </li>
        {:else}
          <li class="empty">Aucun serveur en commun.</li>
        {/each}
      </ul>
    {:else if tab === "friends"}
      <ul class="mutuals" data-testid="mutual-friends">
        {#each mutuals.friends as friend (friend.id)}
          {@const picture = avatarSource(friend.avatar_url)}
          <li>
            <button type="button" class="mutual" data-testid="mutual-friend" onclick={() => visitFriend(friend.id)}>
              <span class="mutual-mark round" style:background={picture === null ? accentColor(friend.id) : undefined}>
                {#if picture}
                  <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else}
                  {initials(displayName(friend))}
                {/if}
              </span>
              <span class="mutual-name">{displayName(friend)}</span>
            </button>
          </li>
        {:else}
          <li class="empty">Aucun ami en commun.</li>
        {/each}
      </ul>
    {:else}
    <div class="details">
      {#if customStatus}
        <p class="status" data-testid="user-popover-status">
          {#if customStatus.emoji}
            <span class="status-emoji" aria-hidden="true">{customStatus.emoji}</span>
          {:else}
            <Icon name="message" size={14} />
          {/if}
          <span>{customStatus.text ?? ""}</span>
        </p>
      {/if}
      {#each rich.activities as activity (`${activity.kind}:${activity.name}`)}
        <ActivityCard {activity} />
      {/each}
      {#if profile?.bio}
        <h4>Sur ce serveur</h4>
        <p class="bio" data-testid="user-popover-guild-bio">{profile.bio}</p>
      {/if}
      <h4>À propos</h4>
      {#if user?.bio}
        <p class="bio">{user.bio}</p>
      {:else}
        <p class="empty">Aucune bio renseignée.</p>
      {/if}

      {#if roles.length > 0}
        <h4>Rôles</h4>
        <ul class="roles">
          {#each roles as role (role.id)}
            <li>
              <span class="swatch" style:background={roleColor(role.color) ?? "#949ba4"}></span>
              {role.name}
            </li>
          {/each}
        </ul>
      {/if}

      <ProfileConnections
        raw={connectionsRaw}
        {self}
        onadd={self ? addConnection : undefined}
        testid="user-popover-connections"
      />

      {#if self}
        <div class="ui-actions">
          <button class="button-quiet" type="button" onclick={startEdit}>Modifier mon profil</button>
        </div>
      {:else}
        <label class="ui-form-label note">
          Note <span class="counter">{Array.from(note).length} / {NOTE_MAX}</span>
          <textarea
            class="ui-field"
            rows="2"
            maxlength={NOTE_MAX}
            placeholder="Cliquez pour ajouter une note visible de vous seul"
            data-testid="user-note"
            bind:value={note}
            oninput={() => (noteState = "idle")}
            onblur={() => void keepNote()}
          ></textarea>
        </label>
        {#if noteState === "saved"}
          <p class="hint" role="status" data-testid="user-note-saved">Note enregistrée.</p>
        {:else if noteState === "failed"}
          <p class="hint" role="alert" data-testid="user-note-failed">
            La note n'a pas pu être enregistrée.
          </p>
        {/if}
        <label class="volume">
          <span>Volume de l'utilisateur : <strong>{volume} %</strong></span>
          <input
            type="range"
            min="0"
            max={VOLUME_PERCENT_MAX}
            step="5"
            value={volume}
            aria-valuetext={`${volume} %`}
            oninput={onVolume}
          />
          <span class="scale"><span>0 %</span><span>100 %</span><span>200 %</span></span>
        </label>
        {#if official}
          <p class="hint" data-testid="user-popover-official">
            Compte officiel de l'instance : il publie les alertes de sécurité et les annonces, et ne reçoit aucun message.
          </p>
        {:else}
        <div class="ui-actions">
          <button class="button-quiet" type="button" disabled={busy || relation === "blocked"} onclick={() => void message()}>
            Envoyer un message
          </button>
          {#if relation === null}
            <button
              type="button"
              class="button-quiet"
              disabled={busy}
              onclick={() => void act(() => befriend(userId))}
            >
              Ajouter en ami
            </button>
          {:else if relation === "pending_in"}
            <button
              type="button"
              class="button-quiet"
              disabled={busy}
              onclick={() => void act(() => acceptFriendRequest(userId))}
            >
              Accepter la demande
            </button>
          {:else if relation === "pending_out"}
            <button type="button" class="button-quiet" disabled>Demande envoyée</button>
          {:else if relation === "friend"}
            <button
              type="button"
              class="button-quiet"
              disabled={busy}
              aria-pressed={closeFriend}
              title="Ami proche (contourne NPD)"
              data-testid="user-popover-close-friend"
              onclick={() => void act(() => toggleCloseFriend(userId))}
            >
              <Icon name="star" size={14} />
              {closeFriend ? "Retirer des amis proches" : "Ami proche (contourne NPD)"}
            </button>
            <button
              type="button"
              class="button-quiet"
              disabled={busy}
              onclick={() => void act(() => removeFriend(userId))}
            >
              Retirer des amis
            </button>
          {:else}
            <button
              type="button"
              class="button-quiet"
              disabled={busy}
              onclick={() => void act(() => removeFriend(userId))}
            >
              Débloquer
            </button>
          {/if}
        </div>
        {/if}
      {/if}

      {#if silencedUntil !== null}
        <p class="silenced" role="status">
          Exclu temporairement jusqu'au {formatDate(silencedUntil)}
        </p>
      {/if}

      {#if moderates || canReport}
        <h4>Modération</h4>
        <div class="ui-actions">
          {#if rights.timeout}
            <button
              type="button"
              class="button-quiet"
              data-testid="mod-timeout"
              aria-pressed={action === "timeout"}
              disabled={busy}
              onclick={() => chooseAction("timeout")}
            >
              Exclure temporairement
            </button>
          {/if}
          {#if rights.untimeout && silencedUntil !== null}
            <button
              type="button"
              class="button-quiet"
              data-testid="mod-untimeout"
              aria-pressed={action === "untimeout"}
              disabled={busy}
              onclick={() => chooseAction("untimeout")}
            >
              Lever l'exclusion
            </button>
          {/if}
          {#if rights.kick}
            <button
              type="button"
              class="button-danger"
              data-testid="mod-kick"
              aria-pressed={action === "kick"}
              disabled={busy}
              onclick={() => chooseAction("kick")}
            >
              Expulser
            </button>
          {/if}
          {#if rights.ban}
            <button
              type="button"
              class="button-danger"
              data-testid="mod-ban"
              aria-pressed={action === "ban"}
              disabled={busy}
              onclick={() => chooseAction("ban")}
            >
              Bannir
            </button>
          {/if}
          {#if canReport}
            <button
              type="button"
              class="button-quiet"
              data-testid="report-user"
              disabled={busy}
              onclick={reportUser}
            >
              Signaler
            </button>
          {/if}
        </div>

        {#if action !== null}
          <form class="mod-form" onsubmit={confirmAction}>
            <p class="mod-title">{ACTION_TITLES[action]}</p>
            {#if action === "timeout"}
              <label class="ui-form-label">
                Durée
                <RcordSelect
                  testid="timeout-duration"
                  bind:value={duration}
                  options={TIMEOUT_CHOICES.map((choice) => ({ value: choice.seconds, label: choice.label }))}
                />
              </label>
              {#if duration === CUSTOM_DURATION}
                <div class="custom-duration" data-testid="timeout-custom">
                  <label class="ui-form-label">
                    Valeur
                    <input
                      class="ui-field"
                      type="text"
                      inputmode="numeric"
                      autocomplete="off"
                      maxlength="7"
                      data-testid="timeout-amount"
                      bind:value={customAmount}
                    />
                  </label>
                  <label class="ui-form-label">
                    Unité
                    <RcordSelect
                      testid="timeout-unit"
                      bind:value={customUnit}
                      options={DURATION_UNITS.map((unit) => ({ value: unit.value, label: unit.label }))}
                    />
                  </label>
                </div>
                <p class="custom-hint">De 10 secondes à 28 jours.</p>
              {/if}
            {:else if action === "ban"}
              <label class="ui-form-label">
                Supprimer ses messages envoyés
                <RcordSelect
                  testid="ban-purge"
                  bind:value={purge}
                  options={PURGE_CHOICES.map((choice) => ({ value: choice.seconds, label: choice.label }))}
                />
              </label>
            {/if}
            <label class="ui-form-label">
              Raison (facultative)
              <input
                class="ui-field"
                type="text"
                data-testid="mod-reason"
                bind:value={reason}
                maxlength={REASON_MAX}
                autocomplete="off"
              />
            </label>
            {#if modError}
              <p class="mod-error" role="alert" data-testid="mod-error">{modError}</p>
            {/if}
            <div class="ui-actions">
              <button type="submit" class="button-danger" data-testid="mod-confirm" disabled={busy}>
                {busy ? "Envoi…" : "Confirmer"}
              </button>
              <button type="button" class="button-quiet" disabled={busy} onclick={cancelAction}>
                Annuler
              </button>
            </div>
          </form>
        {/if}
      {/if}

      {#if modDone}
        <p class="mod-done" role="status" data-testid="mod-done">{modDone}</p>
      {/if}
    </div>
    {/if}
  {/if}
</div>

<style>
  .images {
    flex-wrap: wrap;
  }
  .file {
    position: relative;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .tabs {
    padding: 6px 10px;
  }
  .tabs .ui-tab {
    padding: 5px 8px;
    font-size: 0.75rem;
  }
  .note textarea {
    resize: none;
    font: inherit;
  }
  .mutuals {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 10px;
    list-style: none;
  }
  .mutuals .empty {
    padding: 12px 6px;
  }
  .mutual {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-strong);
    font-size: 0.875rem;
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
    width: 2rem;
    height: 2rem;
    overflow: hidden;
    border-radius: var(--radius-md);
    color: #fff;
    font-size: 0.75rem;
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
  .mutual-name {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .banner {
    height: 72px;
    border-radius: 10px 10px 0 0;
    background-position: center;
    background-size: cover;
  }
  .identity {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    margin-top: -28px;
    padding: 0 16px;
  }
  .avatar {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 64px;
    height: 64px;
    border: 4px solid var(--bg-secondary-alt);
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 1.375rem;
    font-weight: 600;
  }
  button.avatar {
    padding: 0;
    background-color: transparent;
    font-family: inherit;
    cursor: pointer;
  }
  .full-link {
    align-self: flex-start;
    font-size: 0.8125rem;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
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
  .names {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding-bottom: 4px;
  }
  .names strong {
    overflow: hidden;
    font-size: 1.0625rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--warning);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .medals {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
  }
  .username,
  .presence {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .status,
  .bio,
  .empty {
    margin: 0;
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  .bio {
    white-space: pre-wrap;
  }
  .empty {
    color: var(--text-faint);
  }
  .roles {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .volume {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 4px;
    font-size: 0.75rem;
  }
  .volume input {
    width: 100%;
    accent-color: var(--accent);
  }
  .scale {
    display: flex;
    justify-content: space-between;
    color: var(--text-faint);
    font-size: 0.625rem;
  }
  .silenced {
    margin: 0;
    padding: 6px 8px;
    border-radius: 6px;
    background: var(--bg-danger-soft);
    font-size: 0.75rem;
  }
  .mod-title {
    margin: 0;
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .mod-form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .custom-duration {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 8px;
  }
  .custom-hint {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .mod-error,
  .mod-done {
    margin: 0;
    font-size: 0.75rem;
  }
  .mod-error {
    color: var(--text-danger);
  }
  .mod-done {
    color: var(--text-success);
  }
  .profile-form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .counter {
    float: right;
    color: var(--text-faint);
  }
  .card {
    position: fixed;
    z-index: calc(var(--z-popover) + 1);
    width: 320px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xl);
    background-color: var(--surface-glass);
    -webkit-backdrop-filter: blur(var(--blur)) saturate(140%);
    backdrop-filter: blur(var(--blur)) saturate(140%);
    color: var(--text-normal);
    box-shadow: var(--shadow-lg);
  }
  .banner {
    border-radius: 15px 15px 0 0;
  }
  .avatar {
    box-shadow: 0 0 0 4px var(--surface-raised);
  }
  .dot {
    position: absolute;
    right: -2px;
    bottom: -2px;
    width: 14px;
    height: 14px;
    border: 3px solid var(--presence-cutout);
    border-radius: 50%;
    background-color: var(--status-offline);
    --presence-cutout: var(--surface-raised);
  }
  .names strong {
    color: var(--text-strong);
    font-weight: 700;
  }
  .details,
  .profile-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 12px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
  }
  .status-emoji {
    font-size: 1rem;
  }
  h4 {
    margin: 4px 0 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .roles li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 9px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .mod-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-raised);
  }
  .ui-actions > button {
    flex: 1 1 auto;
    padding: 0.4375rem 0.75rem;
    font-size: 0.8125rem;
  }
  .identity {
    align-items: flex-start;
  }
  .names {
    padding-top: 32px;
  }
  .button-quiet[aria-pressed="true"] {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-popover);
    border: 0;
    background-color: transparent;
    cursor: default;
  }
</style>
