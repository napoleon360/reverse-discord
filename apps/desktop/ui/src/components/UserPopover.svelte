<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id, ProfilePatch } from "../lib/api";
  import { accentColor, avatarSource, displayName, formatDate, initials } from "../lib/format";
  import { safeHttpUrl } from "../lib/markdown";
  import { roleColor } from "../lib/permissions";
  import {
    VOLUME_PERCENT_MAX,
    acceptFriendRequest,
    app,
    banMember,
    befriend,
    findUser,
    kickMember,
    memberModerationRights,
    openDirectMessage,
    openReport,
    removeFriend,
    rolesOf,
    saveProfile,
    setUserVolume,
    timeoutEnd,
    timeoutMember,
  } from "../lib/store";
  import type { Attempt, PresenceStatus } from "../lib/store";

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

  type ModAction = "kick" | "ban" | "timeout" | "untimeout";

  type Choice = { label: string; seconds: number };

  const ACTION_TITLES: Record<ModAction, string> = {
    kick: "Expulser du serveur",
    ban: "Bannir du serveur",
    timeout: "Exclure temporairement",
    untimeout: "Lever l'exclusion temporaire",
  };
  const TIMEOUT_CHOICES: readonly Choice[] = [
    { label: "60 secondes", seconds: 60 },
    { label: "5 minutes", seconds: 300 },
    { label: "10 minutes", seconds: 600 },
    { label: "1 heure", seconds: 3_600 },
    { label: "1 jour", seconds: 86_400 },
    { label: "1 semaine", seconds: 604_800 },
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

  let { userId, x, y, onclose }: Props = $props();

  let editing = $state(false);
  let busy = $state(false);
  let form = $state({ displayName: "", customStatus: "", bio: "", avatarUrl: "", bannerUrl: "" });
  let initialAvatar = "";
  let action = $state<ModAction | null>(null);
  let reason = $state("");
  let duration = $state(600);
  let purge = $state(0);
  let modError = $state<string | null>(null);
  let modDone = $state<string | null>(null);

  const user = $derived(findUser($app, userId));
  const self = $derived($app.user?.id === userId);
  const name = $derived(displayName(user, userId));
  const presence = $derived<PresenceStatus>($app.presences[userId] ?? "offline");
  const roles = $derived($app.mode === "guild" ? rolesOf($app, userId) : []);
  const accent = $derived(
    roles.map((role) => roleColor(role.color)).find((color) => color !== null) ??
      accentColor(userId),
  );
  const avatar = $derived(avatarSource(user?.avatar_url));
  const banner = $derived(safeHttpUrl(user?.banner_url));
  const inGuild = $derived($app.mode === "guild" && $app.activeGuildId !== null);
  const rights = $derived(memberModerationRights($app, userId));
  const silencedUntil = $derived(inGuild ? timeoutEnd($app, userId) : null);
  const canReport = $derived(inGuild && !self);
  const moderates = $derived(
    rights.kick || rights.ban || rights.timeout || (rights.untimeout && silencedUntil !== null),
  );
  const relation = $derived(
    $app.relationships.find((entry) => entry.user.id === userId)?.kind ?? null,
  );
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
    initialAvatar = safeHttpUrl(user?.avatar_url) === null ? "" : (user?.avatar_url ?? "");
    form = {
      displayName: user?.display_name ?? "",
      customStatus: user?.custom_status ?? "",
      bio: user?.bio ?? "",
      avatarUrl: initialAvatar,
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
      banner_url: optional(form.bannerUrl),
    };
    if (form.avatarUrl.trim() !== initialAvatar.trim()) {
      patch.avatar_url = optional(form.avatarUrl);
    }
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
    <div class="avatar" style:background={avatar === null ? accent : undefined}>
      {#if avatar}
        <img src={avatar} alt="" referrerpolicy="no-referrer" />
      {:else}
        {initials(name)}
      {/if}
      <span class="dot {presence}" title={PRESENCE_LABELS[presence]}></span>
    </div>
    <div class="names">
      <strong id="user-popover-name">{name}</strong>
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

      {#if silencedUntil !== null}
        <p class="silenced" role="status">
          Exclu temporairement jusqu'au {formatDate(silencedUntil)}
        </p>
      {/if}

      {#if moderates || canReport}
        <h4>Modération</h4>
        <div class="actions">
          {#if rights.timeout}
            <button
              type="button"
              class="secondary"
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
              class="secondary"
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
              class="danger"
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
              class="danger"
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
              class="secondary"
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
              <label>
                Durée
                <select data-testid="timeout-duration" bind:value={duration}>
                  {#each TIMEOUT_CHOICES as choice (choice.seconds)}
                    <option value={choice.seconds}>{choice.label}</option>
                  {/each}
                </select>
              </label>
            {:else if action === "ban"}
              <label>
                Supprimer ses messages envoyés
                <select data-testid="ban-purge" bind:value={purge}>
                  {#each PURGE_CHOICES as choice (choice.seconds)}
                    <option value={choice.seconds}>{choice.label}</option>
                  {/each}
                </select>
              </label>
            {/if}
            <label>
              Raison (facultative)
              <input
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
            <div class="actions">
              <button type="submit" class="danger" data-testid="mod-confirm" disabled={busy}>
                {busy ? "Envoi…" : "Confirmer"}
              </button>
              <button type="button" class="secondary" disabled={busy} onclick={cancelAction}>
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
    background: var(--bg-secondary-alt);
    box-shadow: 0 12px 32px var(--shadow-popover);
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
    border: 4px solid var(--bg-secondary-alt);
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 1.375rem;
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
    border: 3px solid var(--bg-secondary-alt);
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
  .username,
  .presence {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .details,
  .profile-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 12px;
    padding: 12px;
    border-radius: 8px;
    background: var(--bg-floating);
  }
  h4 {
    margin: 4px 0 0;
    color: var(--text-muted);
    font-size: 0.6875rem;
    text-transform: uppercase;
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
  .roles li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 4px;
    background: var(--bg-secondary);
    font-size: 0.75rem;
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
    background: var(--accent);
    color: var(--text-on-accent);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  button.secondary {
    background: var(--button-secondary-bg);
  }
  button.danger {
    background: var(--danger);
  }
  button[aria-pressed="true"] {
    box-shadow: inset 0 0 0 2px var(--text-strong);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .silenced {
    margin: 0;
    padding: 6px 8px;
    border-radius: 6px;
    background: var(--bg-danger-soft);
    font-size: 0.75rem;
  }
  .mod-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border: 1px solid var(--border-faint);
    border-radius: 6px;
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
  .mod-form input,
  .mod-form select {
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-strong);
    font: inherit;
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
  .profile-form input,
  .profile-form textarea {
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-strong);
    font: inherit;
  }
  .counter {
    float: right;
    color: var(--text-faint);
  }
</style>
