<script lang="ts">
  import type { Id, NotificationLevel, NotificationScope } from "../lib/api";
  import { formatDate } from "../lib/format";
  import { LEVEL_LABELS, MUTED_FOREVER, MUTE_CHOICES, SCOPE_LABELS } from "../lib/preferences";
  import type { LevelChoice } from "../lib/preferences";
  import {
    app,
    inheritedNotificationLevel,
    muteNotifications,
    notificationSetting,
    scopeMuted,
    setNotificationLevel,
    setSuppressEveryone,
    unmuteNotifications,
  } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { scope: NotificationScope; scopeId: Id | null };

  let { scope, scopeId }: Props = $props();

  const LEVELS: readonly NotificationLevel[] = ["all", "mentions", "nothing"];

  const group = $derived(`notif-${scope}-${scopeId ?? "global"}`);
  const setting = $derived(notificationSetting($app, scope, scopeId));
  const inherited = $derived(inheritedNotificationLevel($app, scope, scopeId));
  const chosen = $derived<LevelChoice>(setting?.level ?? (scope === "global" ? "mentions" : "default"));
  const muted = $derived(scopeMuted($app, scope, scopeId));
  const suppress = $derived(setting?.suppress_everyone ?? (scope === "global" ? false : inherited.suppress));
  const inheritedLabel = $derived(
    `Par défaut (${LEVEL_LABELS[inherited.level]}, ${inherited.source === null ? "valeur d'origine" : SCOPE_LABELS[inherited.source]})`,
  );
  const muteLabel = $derived.by((): string => {
    const until = setting?.muted_until ?? null;
    if (!muted || until === null) {
      return "Notifications actives";
    }
    return until >= MUTED_FOREVER ? "En sourdine jusqu'à réactivation" : `En sourdine jusqu'au ${formatDate(until)}`;
  });
  const levelHelp: Readonly<Record<NotificationLevel, string>> = {
    all: "Un son et une notification pour chaque message d'un autre membre.",
    mentions: "Seulement quand on vous mentionne, mentionne un de vos rôles, @everyone ou @here.",
    nothing: "Aucun son ni notification ; les pastilles de non-lus restent.",
  };

  function pickLevel(level: LevelChoice): void {
    setNotificationLevel(scope, scopeId, level);
  }

  function toggleSuppress(event: Event): void {
    setSuppressEveryone(scope, scopeId, (event.currentTarget as HTMLInputElement).checked);
  }
</script>

<div class="controls" data-testid={`notif-controls-${scope}`}>
  <fieldset class="ui-section">
    <legend>Niveau de notification</legend>
    <div class="choices">
      {#each LEVELS as level (level)}
        <label class="choice">
          <input
            type="radio"
            name={group}
            value={level}
            checked={chosen === level}
            data-testid={`notif-level-${level}`}
            onchange={() => pickLevel(level)}
          />
          <span>
            <span class="label">{LEVEL_LABELS[level]}</span>
            <span class="help">{levelHelp[level]}</span>
          </span>
        </label>
      {/each}
      {#if scope !== "global"}
        <label class="choice">
          <input
            type="radio"
            name={group}
            value="default"
            checked={chosen === "default"}
            data-testid="notif-level-default"
            onchange={() => pickLevel("default")}
          />
          <span>
            <span class="label">{inheritedLabel}</span>
            <span class="help">Retire ce réglage : niveau, sourdine et @everyone reprennent ceux du niveau supérieur.</span>
          </span>
        </label>
      {/if}
    </div>
  </fieldset>

  <fieldset class="ui-section">
    <legend>Mise en sourdine</legend>
    <p class="state" class:muted>
      <Icon name={muted ? "bell-off" : "bell"} size={16} />
      <span data-testid="notif-mute-state">{muteLabel}</span>
    </p>
    <div class="ui-actions" role="group" aria-label="Mettre en sourdine pendant">
      {#each MUTE_CHOICES as choice (choice.id)}
        <button
          type="button"
          class="button-quiet ui-compact"
          data-testid={`notif-mute-${choice.id}`}
          onclick={() => muteNotifications(scope, scopeId, choice.id)}
        >
          {choice.label}
        </button>
      {/each}
    </div>
    {#if muted}
      <div class="ui-actions">
        <button
          type="button"
          class="button-primary ui-compact"
          data-testid="notif-unmute"
          onclick={() => unmuteNotifications(scope, scopeId)}
        >
          <Icon name="bell" size={14} />
          Réactiver les notifications
        </button>
      </div>
    {/if}
  </fieldset>

  <fieldset class="ui-section">
    <legend>Mentions de groupe</legend>
    <label class="ui-choice check">
      <input
        type="checkbox"
        checked={suppress}
        data-testid="notif-suppress-everyone"
        onchange={toggleSuppress}
      />
      Ignorer @everyone et @here
    </label>
  </fieldset>
</div>

<style>
  .controls {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .choice {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 9px 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-normal);
    font-size: 0.875rem;
    cursor: pointer;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  .choice:hover {
    border-color: var(--border-strong);
  }
  .choice:has(input:checked) {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .choice input {
    flex: none;
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  .label {
    display: block;
    color: var(--text-strong);
    font-weight: 600;
  }
  .help {
    display: block;
    margin-top: 1px;
    color: var(--text-muted);
    font-size: 0.75rem;
    line-height: 1.4;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .state.muted {
    color: var(--text-warning);
  }
  .check {
    align-self: flex-start;
  }
  @media (max-width: 767px) {
    .choice {
      align-items: center;
      padding: 4px 12px 4px 4px;
    }
    .choice input {
      margin: 0;
    }
  }
</style>
