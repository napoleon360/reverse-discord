<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    DEFAULT_KEYBINDS,
    GLOBAL_ACTIONS,
    LOCAL_ACTIONS,
    SAFE_MODE_COMBO,
    bindingIssue,
    formatCombo,
    keybinds,
    saveKeybinds,
  } from "../../lib/keybinds";
  import { comboFromEvent, comboLabel } from "../../lib/keyCombos";
  import { GLOBAL_LABELS, LOCAL_LABELS, conflicts, withBinding } from "../../lib/keybindEdit";
  import type { GlobalAction, LocalAction } from "../../lib/keybinds";
  import { shownKeys } from "../../lib/modKeys";
  import { DESKTOP } from "../../lib/platform";
  import { keyLabel } from "../../lib/pushToTalk";
  import { app } from "../../lib/store";
  import CustomKeybinds from "./CustomKeybinds.svelte";

  type Scope = "local" | "global";
  type Target = { scope: Scope; action: LocalAction | GlobalAction };

  const ISSUES: Readonly<Record<string, string>> = {
    "modifier-only": shownKeys("Ajoutez une touche à Ctrl, Alt ou Maj."),
    reserved: shownKeys("Cette combinaison est réservée (Échap, Tab, Entrée, Espace ou le mode sans échec Ctrl+Maj+F12)."),
    "needs-modifier": shownKeys("Utilisez Ctrl, Alt ou Win avec cette touche, ou une touche F1 à F24."),
  };

  let recording = $state<Target | null>(null);
  let issue = $state<string | null>(null);

  const clashes = $derived(conflicts($keybinds));

  function clashFor(scope: Scope, action: string): boolean {
    const id = `${scope}:${action}`;
    return clashes.some(([left, right]) => left === id || right === id);
  }

  function labelOf(scope: Scope, binding: string | null): string {
    return scope === "global" ? comboLabel(binding, keyLabel) : comboLabel(binding, (key) => key);
  }

  function stop(): void {
    recording = null;
    window.removeEventListener("keydown", capture, true);
  }

  function capture(event: KeyboardEvent): void {
    const target = recording;
    if (target === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape" && !event.ctrlKey && !event.altKey && !event.shiftKey) {
      stop();
      return;
    }
    const combo = comboFromEvent(event, target.scope);
    if (combo === null) {
      return;
    }
    const problem = bindingIssue(combo, target.scope);
    if (problem !== null) {
      issue = ISSUES[problem] ?? null;
      return;
    }
    issue = null;
    saveKeybinds(withBinding($keybinds, target.scope, target.action, formatCombo(combo)));
    stop();
  }

  function record(target: Target): void {
    stop();
    issue = null;
    recording = target;
    window.addEventListener("keydown", capture, true);
  }

  function clear(target: Target): void {
    saveKeybinds(withBinding($keybinds, target.scope, target.action, null));
  }

  function reset(): void {
    stop();
    issue = null;
    saveKeybinds(DEFAULT_KEYBINDS);
  }

  onDestroy(stop);
</script>

{#snippet row(scope: Scope, action: LocalAction | GlobalAction, label: string, binding: string | null)}
  {@const active = recording !== null && recording.scope === scope && recording.action === action}
  <li class="ui-row bind" class:recording={active} class:clash={clashFor(scope, action)} data-testid={`keybind-${scope}-${action}`}>
    <span class="grow">{label}</span>
    <span class="ui-kbd" data-testid={`keybind-${scope}-${action}-value`}>
      {active ? "Appuyez sur une combinaison…" : labelOf(scope, binding)}
    </span>
    <button
      type="button"
      class="button-secondary ui-compact"
      data-testid={`keybind-${scope}-${action}-edit`}
      onclick={() => (active ? stop() : record({ scope, action }))}
    >
      {active ? "Annuler" : "Modifier"}
    </button>
    <button
      type="button"
      class="button-ghost ui-compact"
      disabled={binding === null}
      aria-label={`Effacer le raccourci : ${label}`}
      onclick={() => clear({ scope, action })}
    >
      Effacer
    </button>
  </li>
{/snippet}

<div class="pane" data-testid="settings-panel-keybinds">
  {#if issue}
    <p class="ui-alert warning" role="status" data-testid="keybind-issue">{issue}</p>
  {/if}
  {#if clashes.length > 0}
    <p class="ui-alert danger" role="alert" data-testid="keybind-conflict">
      Deux actions partagent le même raccourci : seule la première réagira. Changez l'une d'elles.
    </p>
  {/if}
  <fieldset class="ui-section first">
    <legend>Raccourcis locaux (fenêtre rcord au premier plan)</legend>
    <ul class="list">
      {#each LOCAL_ACTIONS as action (action)}
        {@render row("local", action, LOCAL_LABELS[action], $keybinds.local[action])}
      {/each}
    </ul>
  </fieldset>
  <fieldset class="ui-section">
    <legend>Raccourcis globaux (dans tout Windows, pendant un appel)</legend>
    {#if !DESKTOP}
      <p class="ui-hint">
        Les raccourcis globaux ne marchent que dans l'application de bureau Windows ; ils sont enregistrés ici et
        repris par l'application si vous l'utilisez sur ce poste.
      </p>
    {/if}
    <ul class="list">
      {#each GLOBAL_ACTIONS as action (action)}
        {@render row("global", action, GLOBAL_LABELS[action], $keybinds.global[action])}
      {/each}
      <li class="ui-row bind">
        <span class="grow">Appuyer pour parler (maintenir)</span>
        <span class="ui-kbd">{$app.settings.ui.ptt_key === "" ? "Aucun" : keyLabel($app.settings.ui.ptt_key)}</span>
        <span class="ui-hint">Se règle dans Voix & Vidéo</span>
      </li>
    </ul>
  </fieldset>
  <CustomKeybinds />
  <fieldset class="ui-section">
    <legend>Raccourcis fixes</legend>
    <ul class="list">
      <li class="ui-row bind">
        <span class="grow">Mode sans échec : désactiver tout le CSS personnalisé</span>
        <span class="ui-kbd" data-testid="keybind-safe-mode">{comboLabel(SAFE_MODE_COMBO, (key) => key)}</span>
      </li>
      <li class="ui-row bind">
        <span class="grow">Fermer la fenêtre ouverte, sinon marquer comme lu</span>
        <span class="ui-kbd">Échap</span>
      </li>
      <li class="ui-row bind">
        <span class="grow">Afficher l'aide des raccourcis (hors d'un champ)</span>
        <span class="ui-kbd">?</span>
      </li>
    </ul>
    <div class="ui-actions">
      <button type="button" class="button-ghost" data-testid="keybind-reset" onclick={reset}>
        Rétablir les raccourcis par défaut
      </button>
    </div>
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .grow {
    flex: 1;
    min-width: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
  }
  .bind.recording {
    border-color: var(--rcord-brand);
    box-shadow: 0 0 0 3px var(--rcord-state-focus-glow);
  }
  .bind.clash {
    border-color: var(--rcord-danger-line);
  }
</style>
