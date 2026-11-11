<script lang="ts">
  import type { Id, ProfilePatch } from "../lib/api";
  import { accentColor, displayName, initials } from "../lib/format";
  import { safeHttpUrl } from "../lib/markdown";
  import { roleColor } from "../lib/permissions";
  import {
    VOLUME_PERCENT_MAX,
    acceptFriendRequest,
    app,
    befriend,
    findUser,
    openDirectMessage,
    removeFriend,
    rolesOf,
    saveProfile,
    setUserVolume,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";

  type Props = {
    userId: Id;
    x: number;
    y: number;
    onclose: () => void;
  };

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

  let { userId, x, y, onclose }: Props = $props();

  let editing = $state(false);
  let busy = $state(false);
  let form = $state({ displayName: "", customStatus: "", bio: "", avatarUrl: "", bannerUrl: "" });

  const user = $derived(findUser($app, userId));
  const self = $derived($app.user?.id === userId);
  const name = $derived(displayName(user, userId));
  const presence = $derived<PresenceStatus>($app.presences[userId] ?? "offline");
  const roles = $derived($app.mode === "guild" ? rolesOf($app, userId) : []);
  const accent = $derived(
    roles.map((role) => roleColor(role.color)).find((color) => color !== null) ??
      accentColor(userId),
  );
  const avatar = $derived(safeHttpUrl(user?.avatar_url));
  const banner = $derived(safeHttpUrl(user?.banner_url));
  const relation = $derived(
    $app.relationships.find((entry) => entry.user.id === userId)?.kind ?? null,
  );
  const volume = $derived($app.userVolumes[userId] ?? 100);
  const left = $derived(Math.max(8, Math.min(x, window.innerWidth - CARD_WIDTH - 8)));
  const top = $derived(Math.max(8, Math.min(y, window.innerHeight - CARD_HEIGHT - 8)));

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
      avatarUrl: user?.avatar_url ?? "",
      bannerUrl: user?.banner_url ?? "",
    };
    editing = true;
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
      avatar_url: optional(form.avatarUrl),
      banner_url: optional(form.bannerUrl),
    };
    await act(async () => {
      if (await saveProfile(patch)) {
        editing = false;
      }
    });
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
  aria-label={`Profil de ${name}`}
  tabindex="-1"
  style:left={`${left}px`}
  style:top={`${top}px`}
  use:focusCard
>
  <div
    class="banner"
    style:background-color={accent}
    style:background-image={banner === null ? undefined : `url("${banner}")`}
  ></div>
  <div class="identity">
    <div class="avatar" style:background={avatar === null ? accent : undefined}>
      {#if avatar}
        <img src={avatar} alt="" referrerpolicy="no-referrer" />
      {:else}
        {initials(name)}
      {/if}
      <span class="dot {presence}" title={PRESENCE_LABELS[presence]}></span>
    </div>
    <div class="names">
      <strong>{name}</strong>
      <span class="username">@{user?.username ?? userId}</span>
      <span class="presence">{PRESENCE_LABELS[presence]}</span>
    </div>
  </div>

  {#if editing}
    <form class="profile-form" onsubmit={submitProfile}>
      <label>
        Nom affiché
        <input type="text" bind:value={form.displayName} maxlength="32" />
      </label>
      <label>
        Statut personnalisé
        <input type="text" bind:value={form.customStatus} maxlength={STATUS_MAX} />
      </label>
      <label>
        Bio <span class="counter">{Array.from(form.bio).length} / {BIO_MAX}</span>
        <textarea bind:value={form.bio} maxlength={BIO_MAX} rows="3"></textarea>
      </label>
      <label>
        Adresse de l'avatar
        <input type="url" bind:value={form.avatarUrl} maxlength="512" placeholder="https://…" />
      </label>
      <label>
        Adresse de la bannière
        <input type="url" bind:value={form.bannerUrl} maxlength="512" placeholder="https://…" />
      </label>
      <div class="actions">
        <button type="submit" disabled={busy}>Enregistrer</button>
        <button type="button" class="secondary" onclick={() => (editing = false)}>Annuler</button>
      </div>
    </form>
  {:else}
    <div class="details">
      {#if user?.custom_status}
        <p class="status">💬 {user.custom_status}</p>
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

      {#if self}
        <div class="actions">
          <button type="button" onclick={startEdit}>Modifier mon profil</button>
        </div>
      {:else}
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
        <div class="actions">
          <button type="button" disabled={busy || relation === "blocked"} onclick={() => void message()}>
            Envoyer un message
          </button>
          {#if relation === null}
            <button
              type="button"
              class="secondary"
              disabled={busy}
              onclick={() => void act(() => befriend(userId))}
            >
              Ajouter en ami
            </button>
          {:else if relation === "pending_in"}
            <button
              type="button"
              class="secondary"
              disabled={busy}
              onclick={() => void act(() => acceptFriendRequest(userId))}
            >
              Accepter la demande
            </button>
          {:else if relation === "pending_out"}
            <button type="button" class="secondary" disabled>Demande envoyée</button>
          {:else if relation === "friend"}
            <button
              type="button"
              class="secondary"
              disabled={busy}
              onclick={() => void act(() => removeFriend(userId))}
            >
              Retirer des amis
            </button>
          {:else}
            <button
              type="button"
              class="secondary"
              disabled={busy}
              onclick={() => void act(() => removeFriend(userId))}
            >
              Débloquer
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .card {
    position: fixed;
    z-index: 41;
    width: 320px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    border-radius: 10px;
    background: #232428;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.5);
    outline: none;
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
    border: 4px solid #232428;
    border-radius: 50%;
    color: #fff;
    font-size: 22px;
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
    width: 14px;
    height: 14px;
    border: 3px solid #232428;
    border-radius: 50%;
    background: #80848e;
  }
  .dot.online {
    background: #23a559;
  }
  .dot.idle {
    background: #f0b232;
  }
  .dot.dnd {
    background: #f23f43;
  }
  .names {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding-bottom: 4px;
  }
  .names strong {
    overflow: hidden;
    font-size: 17px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .username,
  .presence {
    color: #b5bac1;
    font-size: 12px;
  }
  .details,
  .profile-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 12px;
    padding: 12px;
    border-radius: 8px;
    background: #111214;
  }
  h4 {
    margin: 4px 0 0;
    color: #b5bac1;
    font-size: 11px;
    text-transform: uppercase;
  }
  .status,
  .bio,
  .empty {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .bio {
    white-space: pre-wrap;
  }
  .empty {
    color: #949ba4;
  }
  .roles {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .roles li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 4px;
    background: #2b2d31;
    font-size: 12px;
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
    font-size: 12px;
  }
  .volume input {
    width: 100%;
    accent-color: #5865f2;
  }
  .scale {
    display: flex;
    justify-content: space-between;
    color: #949ba4;
    font-size: 10px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }
  button:not(.backdrop) {
    flex: 1;
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    font-size: 13px;
    cursor: pointer;
  }
  button.secondary {
    background: #4e5058;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .profile-form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
  }
  .profile-form input,
  .profile-form textarea {
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
    color: #f2f3f5;
    font: inherit;
  }
  .counter {
    float: right;
    color: #949ba4;
  }
</style>
