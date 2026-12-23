<script lang="ts">
  import { dismissable } from "../lib/dismiss";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { PRESENCE_LABELS, isPresenceChoice } from "../lib/preferences";
  import { accountSwitcher } from "../lib/profileModal";
  import { presenceLine } from "../lib/richPresence";
  import {
    app,
    clearError,
    enableNotifications,
    hearsSpeech,
    setNotificationPreference,
    setPresenceStatus,
    signOut,
    testNotificationSound,
    toggleDeafen,
    toggleMute,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import Icon from "./StartIcon.svelte";

  type Props = {
    onaccount?: () => void;
    onvoicesettings?: () => void;
  };

  type Quick = "input" | "output";

  const PRESENCE_ORDER: readonly PresenceStatus[] = ["online", "idle", "dnd", "offline"];
  const REALTIME_PREFIX = "Temps réel : ";

  const loadDevices = () => import("./AudioDevices.svelte");
  const loadStatusEditor = () => import("./StatusEditor.svelte");

  let { onaccount, onvoicesettings }: Props = $props();

  let panelOpen = $state(false);
  let quick = $state<Quick | null>(null);
  let identity = $state<HTMLButtonElement | null>(null);
  let inputChevron = $state<HTMLButtonElement | null>(null);
  let outputChevron = $state<HTMLButtonElement | null>(null);

  const user = $derived($app.user);
  const name = $derived(displayName(user));
  const picture = $derived(avatarPicture(user?.avatar_url, { motion: $motion, always: true }));
  const connected = $derived($app.voice.connected);
  const speaking = $derived(user !== null && hearsSpeech($app, user.id));
  const realtime = $derived(
    $app.gatewayStatus === "online"
      ? "connecté"
      : $app.gatewayStatus === "connecting"
        ? "connexion…"
        : "hors ligne",
  );
  const activity = $derived.by((): string => {
    if ($app.gatewayStatus !== "online") {
      return $app.gatewayStatus === "connecting" ? "Connexion…" : "Hors ligne";
    }
    if (connected) {
      return speaking ? "Parle en vocal" : "En vocal";
    }
    const rich = user === null ? undefined : $app.rich[user.id];
    return presenceLine(rich, Date.now() / 1000) ?? PRESENCE_LABELS[$app.selfStatus];
  });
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
  const muteLabel = $derived($app.voice.muted ? "Réactiver le micro" : "Couper le micro");
  const deafenLabel = $derived($app.voice.deafened ? "Réactiver le son" : "Sourdine");

  function dismissPanel(): void {
    const inside = document.activeElement?.closest("#user-panel") !== null;
    panelOpen = false;
    if (inside) {
      identity?.focus();
    }
  }

  function toggleQuick(next: Quick): void {
    panelOpen = false;
    quick = quick === next ? null : next;
  }

  function dismissQuick(): void {
    const anchor = quick === "input" ? inputChevron : outputChevron;
    const inside = document.activeElement?.closest("#audio-quick-panel") !== null;
    quick = null;
    if (inside) {
      anchor?.focus();
    }
  }

  function togglePanel(): void {
    quick = null;
    panelOpen = !panelOpen;
  }

  function toggleDesktop(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    if (input.checked && permission === "default") {
      void enableNotifications();
    } else {
      setNotificationPreference("desktop", input.checked);
    }
  }

  function pickPresence(value: string): void {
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
    panelOpen = false;
    quick = null;
    onaccount?.();
  }

  function openVoiceSettings(): void {
    quick = null;
    onvoicesettings?.();
  }
</script>

<section class="settings" aria-label="Compte" data-testid="user-bar">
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
      {#await import("./RcordSelect.svelte") then picker}
        <picker.default
          testid="status-select"
          value={$app.selfStatus as string}
          options={PRESENCE_ORDER.map((status) => ({ value: status as string, label: PRESENCE_LABELS[status] }))}
          onchange={pickPresence}
        />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    </label>
    {#if panelOpen}
      {#await loadStatusEditor() then loaded}
        {@const StatusEditor = loaded.default}
        <StatusEditor />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    {/if}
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
    <button
      type="button"
      class="button-quiet compact leave"
      data-testid="switch-account"
      onclick={() => {
        panelOpen = false;
        accountSwitcher.set(true);
      }}
    >
      <Icon name="users" size={14} />
      <span>Changer de compte</span>
    </button>
    <button type="button" class="button-quiet compact leave" onclick={() => void signOut()}>
      <Icon name="logout" size={14} />
      <span>Déconnexion</span>
    </button>
  </div>

  <div
    class="quick"
    id="audio-quick-panel"
    hidden={quick === null}
    use:dismissable={{
      active: quick !== null,
      onclose: dismissQuick,
      outside: true,
      anchors: () => [inputChevron, outputChevron],
    }}
  >
    {#if quick !== null}
      {#await loadDevices() then loaded}
        {@const AudioDevices = loaded.default}
        {#key quick}
          <AudioDevices variant={quick} onsettings={openVoiceSettings} />
        {/key}
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    {/if}
  </div>

  <div class="bar">
    <button
      type="button"
      class="identity"
      aria-expanded={panelOpen}
      aria-controls="user-panel"
      title="Statut et préférences"
      bind:this={identity}
      onclick={togglePanel}
    >
      <span
        class="avatar"
        class:speaking
        aria-hidden="true"
        data-testid="self-avatar"
        data-speaking={speaking}
        style:background={picture === null && user !== null ? accentColor(user.id) : undefined}
      >
        {#if picture}
          <img src={picture} alt="" referrerpolicy="no-referrer" />
        {:else}
          {initials(name)}
        {/if}
        <span class="presence-pip rcord-presence {$app.selfStatus}"></span>
      </span>
      <span class="text">
        <span class="name">{name}</span>
        <span
          class="status"
          class:offline={$app.gatewayStatus !== "online"}
          class:live={connected && $app.gatewayStatus === "online"}
          title={`${REALTIME_PREFIX}${realtime}`}
        >
          <span class="sr-only">{REALTIME_PREFIX}{realtime}, </span><span class="status-text" data-testid="self-status-line">{activity}</span>
        </span>
      </span>
      <span class="sr-only">, statut et préférences</span>
    </button>
    <span class="plugin-slot" data-plugin-slot="badge"></span>
    <div class="split" class:warn={$app.voice.muted} class:server-cut={$app.voice.serverMuted}>
      <button
        type="button"
        class="icon-button main"
        aria-pressed={$app.voice.muted}
        title={connected ? muteLabel : "Micro : rejoignez un salon vocal"}
        data-testid="mic-toggle"
        disabled={!connected || !$app.voice.microphone || $app.voice.serverMuted}
        onclick={toggleMute}
      >
        <Icon name={$app.voice.muted || $app.voice.serverMuted ? "mic-off" : "mic"} size={18} />
        <span class="sr-only">{muteLabel}</span>
      </button>
      <button
        type="button"
        class="icon-button chevron"
        aria-expanded={quick === "input"}
        aria-controls="audio-quick-panel"
        aria-label="Réglages rapides du micro"
        title="Réglages rapides du micro"
        data-testid="mic-chevron"
        bind:this={inputChevron}
        onclick={() => toggleQuick("input")}
      >
        <Icon name={quick === "input" ? "chevron-down" : "chevron-up"} size={12} />
      </button>
    </div>
    <div class="split" class:warn={$app.voice.deafened} class:server-cut={$app.voice.serverDeafened}>
      <button
        type="button"
        class="icon-button main"
        aria-pressed={$app.voice.deafened}
        title={connected ? deafenLabel : "Casque : rejoignez un salon vocal"}
        data-testid="deafen-toggle"
        disabled={!connected}
        onclick={toggleDeafen}
      >
        <Icon name={$app.voice.deafened || $app.voice.serverDeafened ? "headphones-off" : "headphones"} size={18} />
        <span class="sr-only">{deafenLabel}</span>
      </button>
      <button
        type="button"
        class="icon-button chevron"
        aria-expanded={quick === "output"}
        aria-controls="audio-quick-panel"
        aria-label="Réglages rapides de la sortie audio"
        title="Réglages rapides de la sortie audio"
        data-testid="deafen-chevron"
        bind:this={outputChevron}
        onclick={() => toggleQuick("output")}
      >
        <Icon name={quick === "output" ? "chevron-down" : "chevron-up"} size={12} />
      </button>
    </div>
    <button
      type="button"
      class="icon-button gear"
      title="Paramètres utilisateur"
      data-testid="open-settings"
      onclick={openAccount}
    >
      <Icon name="settings" size={18} />
      <span class="sr-only">Paramètres utilisateur</span>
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
  .plugin-slot {
    display: contents;
  }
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
    gap: 6px;
    min-width: 0;
    padding: 3px 2px 3px 3px;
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
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow var(--transition);
  }
  .avatar.speaking {
    box-shadow:
      0 0 0 2px var(--surface-raised),
      0 0 0 4px var(--emerald);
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
    border: 3px solid var(--presence-cutout);
    border-radius: 50%;
    background-color: var(--status-offline);
    --presence-cutout: var(--surface-raised);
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
    color: var(--text-faint);
    font-size: 0.6875rem;
    line-height: 1.35;
  }
  .status.live {
    color: var(--text-success);
  }
  .status.offline {
    color: var(--text-warning);
  }
  .split {
    display: flex;
    flex: none;
    align-items: stretch;
    border-radius: var(--radius-md);
    background-color: var(--bg-hover);
  }
  .split .main {
    width: 28px;
    height: 32px;
    border-radius: var(--radius-md) 0 0 var(--radius-md);
  }
  .split .chevron {
    width: 12px;
    height: 32px;
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
    color: var(--text-faint);
  }
  .split.warn {
    background-color: var(--bg-danger-soft);
  }
  .split.warn .main {
    color: var(--text-danger);
  }
  .split.server-cut {
    background-color: var(--danger);
  }
  .split.server-cut .main {
    color: var(--text-on-accent);
  }
  .gear {
    flex: none;
    width: 28px;
    height: 32px;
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
  .panel[hidden],
  .quick[hidden] {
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
    .split .main,
    .split .chevron,
    .gear {
      height: 44px;
    }
    .split .chevron {
      width: 28px;
    }
  }
</style>
