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
  <fieldset>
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

  <fieldset>
    <legend>Mise en sourdine</legend>
    <p class="state" class:muted data-testid="notif-mute-state">{muteLabel}</p>
    <div class="mutes" role="group" aria-label="Mettre en sourdine pendant">
      {#each MUTE_CHOICES as choice (choice.id)}
        <button
          type="button"
          class="secondary"
          data-testid={`notif-mute-${choice.id}`}
          onclick={() => muteNotifications(scope, scopeId, choice.id)}
        >
          {choice.label}
        </button>
      {/each}
    </div>
    {#if muted}
      <button type="button" data-testid="notif-unmute" onclick={() => unmuteNotifications(scope, scopeId)}>
        Réactiver les notifications
      </button>
    {/if}
  </fieldset>

  <label class="check">
    <input
      type="checkbox"
      checked={suppress}
      data-testid="notif-suppress-everyone"
      onchange={toggleSuppress}
    />
    Ignorer @everyone et @here
  </label>
</div>

<style>
  .controls {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
  }
  legend {
    padding: 0 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .choice,
  .check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.875rem;
    cursor: pointer;
  }
  .check {
    align-items: center;
  }
  .choice input,
  .check input {
    flex: none;
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  .label {
    display: block;
  }
  .help {
    display: block;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .state {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .state.muted {
    color: var(--text-warning);
  }
  .mutes {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  button {
    padding: 6px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  button.secondary {
    background: var(--button-secondary-bg);
  }
</style>
