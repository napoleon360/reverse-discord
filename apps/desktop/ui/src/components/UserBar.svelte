<script lang="ts">
  import { dismissable } from "../lib/dismiss";
  import { accentColor, avatarSource, displayName, initials } from "../lib/format";
  import { PRESENCE_LABELS, isPresenceChoice } from "../lib/preferences";
  import {
    app,
    clearError,
    enableNotifications,
    setNotificationPreference,
    setPresenceStatus,
    signOut,
    testNotificationSound,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import AudioDevices from "./AudioDevices.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    audio?: boolean;
    onaccount?: () => void;
    onadmin?: () => void;
  };

  const PRESENCE_ORDER: readonly PresenceStatus[] = ["online", "idle", "dnd", "offline"];
  const REALTIME_PREFIX = "Temps réel : ";

  let { audio = true, onaccount, onadmin }: Props = $props();

  let panelOpen = $state(false);
  let devicesOpen = $state(false);
  let identity = $state<HTMLButtonElement | null>(null);

  const user = $derived($app.user);
  const name = $derived(displayName(user));
  const picture = $derived(avatarSource(user?.avatar_url));
  const statusLabel = $derived(
    $app.gatewayStatus === "online"
      ? "connecté"
      : $app.gatewayStatus === "connecting"
        ? "connexion…"
        : "hors ligne",
  );
  const permission = $derived($app.notifications.permission);
  const permissionLabel = $derived(
    permission === "granted"
      ? "autorisées"
      : permission === "denied"
        ? "bloquées par le navigateur"
        : permission === "unsupported"
          ? "non prises en charge"
          : "non autorisées",
  );

  $effect(() => {
    if (!audio) {
      devicesOpen = false;
    }
  });

  function closePanel(): void {
    panelOpen = false;
  }

  function dismissPanel(): void {
    const inside = document.activeElement?.closest("#user-panel") !== null;
    panelOpen = false;
    if (inside) {
      identity?.focus();
    }
  }

  function toggleDesktop(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    if (input.checked && permission === "default") {
      void enableNotifications();
    } else {
      setNotificationPreference("desktop", input.checked);
    }
  }

  function pickPresence(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    if (isPresenceChoice(value)) {
      setPresenceStatus(value);
    }
  }

  function toggleSound(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    setNotificationPreference("sound", input.checked);
    if (input.checked) {
      void testNotificationSound();
    }
  }

  function openAccount(): void {
    closePanel();
    onaccount?.();
  }

  function openAdmin(): void {
    closePanel();
    onadmin?.();
  }
</script>

<section class="settings" aria-label="Compte">
  {#if $app.error}
    <p class="error" role="alert" data-testid="app-error">
      <span>{$app.error}</span>
      <button type="button" class="ghost" onclick={clearError}>Fermer</button>
    </p>
  {/if}

  <div
    class="panel"
    id="user-panel"
    hidden={!panelOpen}
    use:dismissable={{ active: panelOpen, onclose: dismissPanel, outside: true, anchors: () => [identity] }}
  >
    <p class="who">Connecté en tant que <strong>{user?.username ?? ""}</strong></p>
    <label class="presence">
      <span class="presence-label">Statut</span>
      <select class="ui-field" data-testid="status-select" value={$app.selfStatus} onchange={pickPresence}>
        {#each PRESENCE_ORDER as status (status)}
          <option value={status} data-testid={`status-${status}`}>{PRESENCE_LABELS[status]}</option>
        {/each}
      </select>
    </label>
    <fieldset class="notifications">
      <legend>Notifications</legend>
      <p class="note">Notifications du système : {permissionLabel}</p>
      {#if permission === "default"}
        <button type="button" class="button-quiet compact" onclick={() => void enableNotifications()}>
          Activer les notifications
        </button>
      {/if}
      <label class="check">
        <input
          type="checkbox"
          checked={$app.notifications.desktop && permission === "granted"}
          disabled={permission === "denied" || permission === "unsupported"}
          onchange={toggleDesktop}
        />
        Notifier les mentions et les messages privés
      </label>
      <label class="check">
        <input type="checkbox" checked={$app.notifications.sound} onchange={toggleSound} />
        Jouer un son
      </label>
    </fieldset>
    {#if audio}
      <button
        type="button"
        class="button-quiet compact"
        aria-expanded={devicesOpen}
        onclick={() => (devicesOpen = !devicesOpen)}
      >
        <Icon name="sliders" size={14} />
        <span>{devicesOpen ? "Masquer les réglages audio" : "Réglages audio"}</span>
      </button>
      {#if devicesOpen}
        <AudioDevices />
      {/if}
    {/if}
    <button type="button" class="button-quiet compact leave" onclick={() => void signOut()}>
      <Icon name="logout" size={14} />
      <span>Déconnexion</span>
    </button>
  </div>

  <div class="bar">
    <button
      type="button"
      class="identity"
      aria-expanded={panelOpen}
      aria-controls="user-panel"
      title="Statut et préférences"
      bind:this={identity}
      onclick={() => (panelOpen = !panelOpen)}
    >
      <span
        class="avatar"
        aria-hidden="true"
        style:background={picture === null && user !== null ? accentColor(user.id) : undefined}
      >
        {#if picture}
          <img src={picture} alt="" referrerpolicy="no-referrer" />
        {:else}
          {initials(name)}
        {/if}
        <span class="presence-pip {$app.selfStatus}"></span>
      </span>
      <span class="text">
        <span class="name">{name}</span>
        <span class="status" class:offline={$app.gatewayStatus !== "online"} title={`${REALTIME_PREFIX}${statusLabel}`}>
          <Icon name="activity" size={11} />
          <span class="sr-only">{REALTIME_PREFIX}</span><span class="status-text">{statusLabel}</span>
        </span>
      </span>
      <span class="sr-only">, statut et préférences</span>
    </button>
    {#if $app.isInstanceAdmin}
      <button type="button" class="icon-button" title="Administration" data-testid="open-admin" onclick={openAdmin}>
        <Icon name="server" size={18} />
        <span class="sr-only">Administration</span>
      </button>
    {/if}
    <button type="button" class="icon-button" title="Mon compte" data-testid="open-settings" onclick={openAccount}>
      <Icon name="settings" size={18} />
      <span class="sr-only">Mon compte</span>
    </button>
    <button
      type="button"
      class="icon-button"
      title="Déconnexion"
      aria-label="Se déconnecter"
      onclick={() => void signOut()}
    >
      <Icon name="logout" size={18} />
    </button>
  </div>

  {#if $app.selfStatus === "dnd"}
    <p class="quiet-notice" data-testid="dnd-notice">
      <Icon name="moon" size={12} />
      <span>Ne pas déranger : aucun son ni notification.</span>
    </p>
  {/if}
</section>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 8px;
    font-size: 0.8125rem;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }
  .identity {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 7px;
    min-width: 0;
    padding: 3px 4px 3px 3px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-strong);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .identity:hover,
  .identity[aria-expanded="true"] {
    background-color: var(--bg-selected);
  }
  .avatar {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .presence-pip {
    position: absolute;
    right: -3px;
    bottom: -3px;
    width: 0.625rem;
    height: 0.625rem;
    border: 3px solid var(--surface-raised);
    border-radius: 50%;
    background-color: var(--status-offline);
  }
  .presence-pip.online {
    background-color: var(--status-online);
  }
  .presence-pip.idle {
    background-color: var(--status-idle);
  }
  .presence-pip.dnd {
    background-color: var(--status-dnd);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name,
  .status {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-size: 0.8125rem;
    font-weight: 700;
    line-height: 1.3;
  }
  .status {
    position: relative;
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--text-success);
    font-size: 0.6875rem;
    line-height: 1.35;
  }
  .status.offline {
    color: var(--text-warning);
  }
  .status-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bar .icon-button {
    width: 28px;
    height: 30px;
  }
  .quiet-notice {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0 6px 2px;
    color: var(--text-danger);
    font-size: 0.6875rem;
  }
  .error {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    margin: 0;
    padding: 8px 10px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-md);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.75rem;
  }
  .ghost {
    flex: none;
    padding: 0 4px;
    border: 0;
    background-color: transparent;
    color: inherit;
    font-size: 0.75rem;
    text-decoration: underline;
    cursor: pointer;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 6px 6px 10px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .panel[hidden] {
    display: none;
  }
  .who {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .who strong {
    color: var(--text-strong);
  }
  .presence {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .presence-label,
  .notifications legend {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .notifications {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .notifications legend {
    margin-bottom: 4px;
    padding: 0;
  }
  .note {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.75rem;
  }
  .check input {
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }
  .compact {
    min-height: 1.875rem;
    padding: 0.25rem 0.625rem;
  }
  .leave {
    border-color: transparent;
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  @media (max-width: 767px) {
    .compact {
      min-height: 44px;
    }
  }
</style>
