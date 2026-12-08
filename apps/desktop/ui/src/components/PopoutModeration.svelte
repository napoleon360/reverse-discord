<script lang="ts">
  import type { Id } from "../lib/apiAll";
  import { formatDate } from "../lib/format";
  import { banMember, kickMember, timeoutMember } from "../lib/moderation";
  import { app, timeoutEnd } from "../lib/store";
  import type { Attempt } from "../lib/store";
  import { CUSTOM_DURATION, DURATION_UNITS, TIMEOUT_PRESETS, customDuration } from "../lib/timeoutDurations";
  import type { DurationUnit } from "../lib/timeoutDurations";
  import type { ModAction } from "../lib/popout";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = {
    userId: Id;
    name: string;
    action: ModAction;
    custom?: boolean;
    oncancel: () => void;
    ondone: (message: string) => void;
  };

  type Choice = { label: string; seconds: number };

  const TITLES: Record<ModAction, string> = {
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

  let { userId, name, action, custom = false, oncancel, ondone }: Props = $props();

  const uid = $props.id();
  let busy = $state(false);
  let reason = $state("");
  let duration = $state(600);
  let customAmount = $state("");
  let customUnit = $state<DurationUnit>("minutes");
  let purge = $state(0);
  let failure = $state<string | null>(null);
  let primed = false;

  $effect(() => {
    if (custom && !primed) {
      primed = true;
      duration = CUSTOM_DURATION;
    }
  });

  function doneMessage(done: ModAction): string {
    if (done === "kick") {
      return `${name} a été expulsé du serveur.`;
    }
    if (done === "ban") {
      return `${name} a été banni du serveur.`;
    }
    if (done === "untimeout") {
      return `L'exclusion de ${name} est levée.`;
    }
    const until = timeoutEnd($app, userId);
    return until === null ? `${name} est exclu temporairement.` : `${name} est exclu jusqu'au ${formatDate(until)}.`;
  }

  async function confirm(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    busy = true;
    failure = null;
    let outcome: Attempt<void>;
    if (action === "kick") {
      outcome = await kickMember(userId, reason);
    } else if (action === "ban") {
      outcome = await banMember(userId, reason, purge);
    } else if (action === "timeout" && duration === CUSTOM_DURATION) {
      const chosen = customDuration(customAmount, customUnit);
      outcome = chosen.ok ? await timeoutMember(userId, chosen.seconds, reason) : { ok: false, error: chosen.error };
    } else {
      outcome = await timeoutMember(userId, action === "timeout" ? duration : null, reason);
    }
    busy = false;
    if (outcome.ok) {
      ondone(doneMessage(action));
    } else {
      failure = outcome.error;
    }
  }
</script>

<form class="mod-form" aria-labelledby={`${uid}-title`} data-testid="popout-moderation" onsubmit={confirm}>
  <p class="title" id={`${uid}-title`}>{TITLES[action]}</p>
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
      <div class="custom" data-testid="timeout-custom">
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
      <p class="hint">De 10 secondes à 28 jours.</p>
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
    <input class="ui-field" type="text" data-testid="mod-reason" bind:value={reason} maxlength={REASON_MAX} autocomplete="off" />
  </label>
  {#if failure}
    <p class="ui-alert danger" role="alert" data-testid="mod-error">{failure}</p>
  {/if}
  <div class="ui-actions">
    <button type="submit" class="button-danger" data-testid="mod-confirm" disabled={busy}>
      {busy ? "Envoi…" : "Confirmer"}
    </button>
    <button type="button" class="button-quiet" disabled={busy} onclick={oncancel}>Annuler</button>
  </div>
</form>

<style>
  .mod-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-lg);
    background-color: var(--bg-floating);
    color: var(--text-normal);
  }
  .title {
    margin: 0;
    color: var(--text-strong);
    font-weight: 700;
  }
  .custom {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 8px;
  }
  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
</style>
