<script lang="ts">
  import { PRESENCE_LABELS, isPresenceChoice } from "../lib/preferences";
  import { accountSwitcher } from "../lib/profileModal";
  import {
    app,
    enableNotifications,
    setNotificationPreference,
    setPresenceStatus,
    signOut,
    testNotificationSound,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import RcordSelect from "./RcordSelect.svelte";
  import Icon from "./StartIcon.svelte";
  import StatusEditor from "./StatusEditor.svelte";

  type Props = { onclose: () => void };

  const PRESENCE_ORDER: readonly PresenceStatus[] = ["online", "idle", "dnd", "offline"];

  let { onclose }: Props = $props();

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
</script>

<p class="who">Connecté en tant que <strong>{$app.user?.username ?? ""}</strong></p>
<label class="presence">
  <span class="presence-label">Statut</span>
  <RcordSelect
    testid="status-select"
    value={$app.selfStatus as string}
    options={PRESENCE_ORDER.map((status) => ({ value: status as string, label: PRESENCE_LABELS[status] }))}
    onchange={pickPresence}
  />
</label>
<StatusEditor />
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
    onclose();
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

<style>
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
