<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    CUSTOM_ACTIONS,
    CUSTOM_KEYBINDS_MAX,
    CUSTOM_LABELS,
    ISSUE_TEXTS,
    bindIssue,
    comboFromKey,
    comboFromMouse,
    describeCombo,
    findConflicts,
    isMouseCombo,
    nextBindId,
  } from "../../lib/customKeybinds";
  import type { CustomAction, CustomKeybind, FixedBinding } from "../../lib/customKeybinds";
  import { GLOBAL_ACTIONS, LOCAL_ACTIONS, keybinds } from "../../lib/keybinds";
  import { GLOBAL_LABELS, LOCAL_LABELS } from "../../lib/keybindEdit";
  import {
    customKeybinds,
    customProblems,
    saveCustomKeybinds,
    setRecording,
    startKeybinds,
  } from "../../lib/keybindRuntime";
  import { shownKeys } from "../../lib/modKeys";
  import { DESKTOP } from "../../lib/platform";
  import { keyLabel } from "../../lib/pushToTalk";
  import { BUILTIN_SOUNDS } from "../../lib/soundboard";
  import { app } from "../../lib/store";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Recording = { id: string; fresh: boolean };

  const RELEASE_GRACE_MS = 1_000;

  let recording = $state<Recording | null>(null);
  let issue = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let saving = $state(false);

  const binds = $derived($customKeybinds);
  const fixed = $derived<FixedBinding[]>([
    ...LOCAL_ACTIONS.map((action) => ({ id: `local:${action}`, label: LOCAL_LABELS[action], combo: $keybinds.local[action] })),
    ...GLOBAL_ACTIONS.map((action) => ({
      id: `global:${action}`,
      label: GLOBAL_LABELS[action],
      combo: $keybinds.global[action],
    })),
  ]);
  const conflicts = $derived(findConflicts(binds, fixed));
  const guildSounds = $derived(
    $app.activeGuildId === null ? [] : ($app.soundboard.sounds[$app.activeGuildId] ?? []),
  );
  const soundOptions = $derived([
    ...BUILTIN_SOUNDS.map((sound) => ({ value: sound.key, label: `${sound.emoji} ${sound.name}` })),
    ...guildSounds.map((sound) => ({ value: sound.id, label: sound.emoji ? `${sound.emoji} ${sound.name}` : sound.name })),
  ]);

  function conflictText(id: string): string | null {
    const found = conflicts.find((entry) => entry.id === id);
    if (found === undefined) {
      return null;
    }
    const names = found.with.map(
      (other) =>
        fixed.find((entry) => entry.id === other)?.label ??
        CUSTOM_LABELS[binds.find((entry) => entry.id === other)?.action ?? "toggle-mute"],
    );
    return `Même combinaison que : ${names.join(", ")}.`;
  }

  async function commit(next: CustomKeybind[]): Promise<boolean> {
    saving = true;
    const outcome = await saveCustomKeybinds(next);
    saving = false;
    failure = outcome.ok ? null : outcome.text;
    return outcome.ok;
  }

  function patch(id: string, change: Partial<CustomKeybind>): void {
    void commit(binds.map((bind) => (bind.id === id ? { ...bind, ...change } : bind)));
  }

  function pickAction(bind: CustomKeybind, value: string): void {
    const action = CUSTOM_ACTIONS.find((entry) => entry === value);
    if (action === undefined || action === bind.action) {
      return;
    }
    const sound = action === "soundboard" ? (bind.sound ?? BUILTIN_SOUNDS[0]?.key ?? null) : undefined;
    const next: CustomKeybind = { id: bind.id, action, combo: bind.combo, enabled: bind.enabled, global: bind.global };
    if (sound !== undefined) {
      next.sound = sound;
    }
    void commit(binds.map((entry) => (entry.id === bind.id ? next : entry)));
  }

  function remove(id: string): void {
    void commit(binds.filter((bind) => bind.id !== id));
  }

  function stop(): void {
    recording = null;
    setRecording(false);
    window.removeEventListener("keydown", captureKey, true);
    window.removeEventListener("mousedown", captureMouse, true);
  }

  function accept(combo: string): void {
    const target = recording;
    if (target === null) {
      return;
    }
    const current = binds.find((bind) => bind.id === target.id);
    const draft: CustomKeybind = current
      ? { ...current, combo, global: current.global && !isMouseCombo(combo) }
      : { id: target.id, action: "toggle-mute", combo, enabled: true, global: false };
    const problem = bindIssue(draft);
    if (problem !== null) {
      issue = shownKeys(ISSUE_TEXTS[problem]);
      return;
    }
    issue = null;
    stop();
    void commit(current ? binds.map((bind) => (bind.id === draft.id ? draft : bind)) : [...binds, draft]);
  }

  function captureKey(event: KeyboardEvent): void {
    if (recording === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape" && !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
      stop();
      return;
    }
    const combo = comboFromKey(event);
    if (combo !== null) {
      accept(combo);
    }
  }

  function captureMouse(event: MouseEvent): void {
    if (recording === null) {
      return;
    }
    const combo = comboFromMouse(event);
    if (combo !== null) {
      event.preventDefault();
      event.stopPropagation();
      swallowRelease();
      accept(combo);
    }
  }

  function swallowRelease(): void {
    const swallow = (follow: Event): void => {
      follow.preventDefault();
      follow.stopPropagation();
    };
    window.addEventListener("mouseup", swallow, { capture: true, once: true });
    window.addEventListener("auxclick", swallow, { capture: true, once: true });
    setTimeout(() => {
      window.removeEventListener("mouseup", swallow, true);
      window.removeEventListener("auxclick", swallow, true);
    }, RELEASE_GRACE_MS);
  }

  function record(id: string, fresh: boolean): void {
    stop();
    issue = null;
    recording = { id, fresh };
    setRecording(true);
    window.addEventListener("keydown", captureKey, true);
    window.addEventListener("mousedown", captureMouse, true);
  }

  function add(): void {
    record(nextBindId(binds), true);
  }

  onMount(() => {
    void startKeybinds();
  });

  onDestroy(stop);
</script>

<fieldset class="ui-section" data-testid="custom-keybinds">
  <legend>Raccourcis personnalisés</legend>
  <p class="ui-hint">
    Associez une touche, une combinaison ou un bouton latéral de souris à une action vocale. Les raccourcis sont
    enregistrés sur votre compte et suivent vos appareils.
    {DESKTOP
      ? "Cochez « Dans tout Windows » pour qu'un raccourci clavier marche hors de rcord pendant un appel, sans crochet clavier global."
      : "Dans le navigateur, ils ne marchent que quand rcord a le focus."}
  </p>
  {#if issue}
    <p class="ui-alert warning" role="status" data-testid="custom-keybind-issue">{issue}</p>
  {/if}
  {#if failure}
    <p class="ui-alert danger" role="alert" data-testid="custom-keybind-error">{failure}</p>
  {/if}
  <ul class="list">
    {#each binds as bind (bind.id)}
      {@const active = recording?.id === bind.id}
      {@const clash = conflictText(bind.id)}
      {@const problem = $customProblems[bind.id] ?? null}
      <li
        class="ui-row bind"
        class:recording={active}
        class:clash={clash !== null}
        class:off={!bind.enabled}
        data-testid="custom-keybind"
        data-id={bind.id}
        data-action={bind.action}
      >
        <div class="main">
          <RcordSelect
            testid="custom-keybind-action"
            value={bind.action}
            options={CUSTOM_ACTIONS.map((action) => ({ value: action, label: CUSTOM_LABELS[action] }))}
            onchange={(value) => pickAction(bind, value)}
          />
          {#if bind.action === "soundboard"}
            <RcordSelect
              testid="custom-keybind-sound"
              value={bind.sound ?? ""}
              options={soundOptions}
              onchange={(value) => patch(bind.id, { sound: value })}
            />
          {/if}
        </div>
        <span class="ui-kbd" data-testid="custom-keybind-value">
          {active ? "Appuyez sur une combinaison ou un bouton…" : shownKeys(describeCombo(bind.combo, keyLabel))}
        </span>
        <button
          type="button"
          class="button-secondary ui-compact"
          data-testid="custom-keybind-record"
          onclick={() => (active ? stop() : record(bind.id, false))}
        >
          {active ? "Annuler" : "Modifier"}
        </button>
        <div class="switches">
          <RcordSwitch
            label="Actif"
            checked={bind.enabled}
            testid="custom-keybind-enabled"
            disabled={saving}
            onchange={(on) => patch(bind.id, { enabled: on })}
          />
          {#if DESKTOP}
            <RcordSwitch
              label="Dans tout Windows"
              checked={bind.global}
              testid="custom-keybind-global"
              disabled={saving || isMouseCombo(bind.combo)}
              onchange={(on) => patch(bind.id, { global: on })}
            />
          {/if}
        </div>
        <button
          type="button"
          class="button-ghost ui-compact"
          aria-label={`Supprimer le raccourci : ${CUSTOM_LABELS[bind.action]}`}
          data-testid="custom-keybind-delete"
          disabled={saving}
          onclick={() => remove(bind.id)}
        >
          Supprimer
        </button>
        {#if clash !== null}
          <p class="note danger" data-testid="custom-keybind-conflict">{clash}</p>
        {/if}
        {#if problem !== null}
          <p class="note warning" data-testid="custom-keybind-problem">{problem}</p>
        {/if}
      </li>
    {/each}
    {#if recording?.fresh}
      <li class="ui-row bind recording" data-testid="custom-keybind-new">
        <span class="grow">Nouveau raccourci</span>
        <span class="ui-kbd">Appuyez sur une combinaison ou un bouton… (Échap pour annuler)</span>
        <button type="button" class="button-ghost ui-compact" onclick={stop}>Annuler</button>
      </li>
    {/if}
  </ul>
  <div class="ui-actions">
    <button
      type="button"
      class="button-primary"
      data-testid="custom-keybind-add"
      disabled={saving || recording !== null || binds.length >= CUSTOM_KEYBINDS_MAX}
      onclick={add}
    >
      Ajouter un raccourci
    </button>
  </div>
</fieldset>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .bind {
    flex-wrap: wrap;
  }
  .bind.off {
    opacity: 0.72;
  }
  .bind.recording {
    border-color: var(--rcord-brand);
    box-shadow: 0 0 0 3px var(--rcord-state-focus-glow);
  }
  .bind.clash {
    border-color: var(--rcord-danger-line);
  }
  .main {
    display: flex;
    flex: 1 1 220px;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .switches {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .grow {
    flex: 1;
    min-width: 0;
    color: var(--rcord-text-strong);
  }
  .note {
    flex-basis: 100%;
    margin: 0;
    font-size: var(--rcord-font-size-xs);
  }
  .note.danger {
    color: var(--rcord-text-danger);
  }
  .note.warning {
    color: var(--rcord-text-warning);
  }
</style>
