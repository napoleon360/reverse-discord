<script lang="ts">
  import { tick } from "svelte";
  import type { Id } from "../../../lib/api";
  import {
    BUILTIN_PRESETS,
    LAST_PRESET_NAME,
    PERSONAL_MAX,
    PRESET_NAME_MAX,
    activePreset,
    matchesPatch,
    pickOptions,
    restoreOptions,
    shelfOf,
    withSaved,
    withoutSaved,
  } from "../../../lib/games/lobbyKit";
  import type { LobbyGame, PresetSpec, SavedPreset } from "../../../lib/games/lobbyKit";
  import { loadShelves, storeShelves } from "../../../lib/games/lobbyStore";
  import type { Segment } from "../../../lib/segmented";
  import Icon from "../../Icon.svelte";
  import RcordSegmented from "../../RcordSegmented.svelte";

  type Props = {
    game: LobbyGame;
    current: Record<string, unknown>;
    spec: PresetSpec;
    editable: boolean;
    selfId: Id | null;
    apply: (options: Record<string, unknown>) => void;
  };

  let { game, current, spec, editable, selfId, apply }: Props = $props();

  const uid = $props.id();
  const CUSTOM = "custom";

  let version = $state(0);
  let naming = $state(false);
  let draft = $state("");
  let note = $state<{ tone: "info" | "error"; text: string } | null>(null);
  let nameField = $state<HTMLInputElement | null>(null);

  const builtins = $derived(BUILTIN_PRESETS[game]);
  const matched = $derived(activePreset(builtins, current));
  const choices = $derived<Segment<string>[]>([
    ...builtins.map((preset) => ({ value: preset.id, label: preset.label, hint: preset.hint, testid: `${game}-preset-${preset.id}` })),
    {
      value: CUSTOM,
      label: "Personnalisé",
      hint: "S'active dès que vous modifiez une option ci-dessous",
      disabled: matched !== null,
      testid: `${game}-preset-custom`,
    },
  ]);
  const shelves = $derived.by(() => {
    void version;
    return loadShelves(selfId);
  });
  const shelf = $derived(shelves === null ? null : shelfOf(shelves, game));
  const personal = $derived<SavedPreset[]>(shelf === null ? [] : [...(shelf.last === null ? [] : [shelf.last]), ...shelf.saved]);
  const full = $derived((shelf?.saved.length ?? 0) >= PERSONAL_MAX);
  const activeHint = $derived(builtins.find((preset) => preset.id === matched)?.hint ?? "Réglages sur mesure : ajustez les options ci-dessous.");

  function restored(entry: SavedPreset): Record<string, unknown> | null {
    return restoreOptions(entry.options, spec);
  }

  function isCurrent(entry: SavedPreset): boolean {
    const options = restored(entry);
    return options !== null && matchesPatch(current, options);
  }

  function choose(value: string): void {
    note = null;
    const preset = builtins.find((entry) => entry.id === value);
    if (preset !== undefined && editable) {
      apply(preset.patch);
    }
  }

  function applySaved(entry: SavedPreset): void {
    const options = restored(entry);
    if (options === null) {
      note = { tone: "error", text: `« ${entry.name} » ne correspond plus aux options de ce jeu : supprimez-le puis enregistrez-le de nouveau.` };
      return;
    }
    note = null;
    apply(options);
  }

  async function openNaming(): Promise<void> {
    note = null;
    naming = true;
    draft = "";
    await tick();
    nameField?.focus();
  }

  function save(event: SubmitEvent): void {
    event.preventDefault();
    if (shelves === null) {
      return;
    }
    const outcome = withSaved(shelves, game, draft, pickOptions(current, spec), Date.now());
    if (!outcome.ok) {
      note = { tone: "error", text: outcome.reason };
      return;
    }
    if (!storeShelves(selfId, outcome.shelves)) {
      note = { tone: "error", text: "Enregistrement impossible : le stockage de ce navigateur est plein ou bloqué." };
      return;
    }
    version += 1;
    naming = false;
    note = { tone: "info", text: outcome.replaced ? "Préréglage mis à jour." : "Préréglage enregistré sur cet appareil." };
  }

  function remove(entry: SavedPreset): void {
    if (shelves === null) {
      return;
    }
    if (storeShelves(selfId, withoutSaved(shelves, game, entry.name))) {
      version += 1;
      note = { tone: "info", text: `« ${entry.name} » supprimé.` };
    }
  }

  function cancel(): void {
    naming = false;
    note = null;
  }
</script>

<div class="presets" data-testid={`${game}-presets`} data-active={matched ?? CUSTOM}>
  <RcordSegmented
    value={matched ?? CUSTOM}
    options={choices}
    label="Préréglage"
    describedby={`${uid}-active`}
    disabled={!editable}
    stretch
    testid={`${game}-preset`}
    onchange={choose}
  />
  <p class="active" id={`${uid}-active`}>{activeHint}</p>

  <div class="personal" data-testid={`${game}-personal`}>
    <p class="title" id={`${uid}-personal`}>Vos préréglages</p>
    {#if shelf === null}
      <p class="hint">Indisponibles : le stockage de ce navigateur est bloqué.</p>
    {:else}
      {#if personal.length > 0}
        <ul class="saved" aria-labelledby={`${uid}-personal`}>
          {#each personal as entry (entry.name)}
            {@const last = entry.name === LAST_PRESET_NAME}
            {@const on = isCurrent(entry)}
            <li class="chip" class:on class:last data-testid={last ? `${game}-preset-last` : `${game}-preset-saved`}>
              <button
                type="button"
                class="apply"
                disabled={!editable || on}
                title={last ? "Les réglages de votre dernière partie lancée" : `Appliquer « ${entry.name} »`}
                data-testid={last ? `${game}-preset-last-apply` : `${game}-preset-apply`}
                onclick={() => applySaved(entry)}
              >
                <Icon name={on ? "check" : last ? "replay" : "star"} size={12} />
                <span class="chip-name">{entry.name}</span>
              </button>
              {#if !last}
                <button
                  type="button"
                  class="drop"
                  aria-label={`Supprimer le préréglage « ${entry.name} »`}
                  title="Supprimer"
                  data-testid={`${game}-preset-delete`}
                  onclick={() => remove(entry)}
                >
                  <Icon name="close" size={12} />
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="hint">Enregistrez vos réglages favoris pour les retrouver en un clic ; vos dernières options lancées s'ajoutent d'elles-mêmes.</p>
      {/if}
      {#if naming}
        <form class="naming" onsubmit={save} data-testid={`${game}-preset-form`}>
          <label class="sr-only" for={`${uid}-name`}>Nom du préréglage</label>
          <input
            bind:this={nameField}
            id={`${uid}-name`}
            class="ui-field"
            type="text"
            maxlength={PRESET_NAME_MAX}
            placeholder={full ? "Nom d'un préréglage à remplacer" : "Nom du préréglage"}
            autocomplete="off"
            list={full ? `${uid}-names` : undefined}
            aria-describedby={full ? `${uid}-full` : undefined}
            bind:value={draft}
            data-testid={`${game}-preset-name`}
            onkeydown={(event) => {
              if (event.key === "Escape") {
                event.preventDefault();
                cancel();
              }
            }}
          />
          <button type="submit" class="button-secondary ui-compact" data-testid={`${game}-preset-save`}>Enregistrer</button>
          <button type="button" class="button-quiet ui-compact" onclick={cancel}>Annuler</button>
          {#if full}
            <datalist id={`${uid}-names`}>
              {#each shelf?.saved ?? [] as entry (entry.name)}
                <option value={entry.name}></option>
              {/each}
            </datalist>
          {/if}
        </form>
        {#if full}
          <p class="hint" id={`${uid}-full`} data-testid={`${game}-preset-full`}>
            {PERSONAL_MAX} préréglages au plus par jeu : reprenez le nom d'un préréglage existant pour le remplacer.
          </p>
        {/if}
      {:else}
        <button
          type="button"
          class="button-quiet ui-compact keep"
          data-testid={`${game}-preset-new`}
          onclick={openNaming}
        >
          <Icon name="bookmark" size={14} />
          Enregistrer ces réglages
        </button>
        {#if full}
          <p class="hint">{PERSONAL_MAX} préréglages au plus par jeu : remplacez-en un en reprenant son nom, ou supprimez-en un pour en ajouter.</p>
        {/if}
      {/if}
      {#if !editable && personal.length > 0}
        <p class="hint">Seul l'hôte peut appliquer un préréglage ; vous pouvez enregistrer ces réglages pour vos prochaines parties.</p>
      {/if}
    {/if}
    {#if note !== null}
      <p class="note" class:error={note.tone === "error"} role={note.tone === "error" ? "alert" : "status"} data-testid={`${game}-preset-note`}>
        {note.text}
      </p>
    {/if}
  </div>
</div>

<style>
  .presets {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .active {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .personal {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px dashed var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
  }
  .title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .saved {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: stretch;
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-raised);
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      background-color var(--rcord-motion-fast) var(--rcord-ease);
  }
  .chip.on {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-accent-soft);
  }
  .chip button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    min-height: 28px;
    border: 0;
    background: none;
    color: var(--rcord-text-normal);
    font: inherit;
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
  }
  .apply {
    padding: 2px 10px;
  }
  .drop {
    padding: 2px 8px 2px 4px;
    color: var(--rcord-text-muted);
  }
  .chip button:hover:not(:disabled) {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .chip button:disabled {
    cursor: default;
  }
  .chip.on .apply {
    color: var(--rcord-text-strong);
  }
  .chip button:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .chip-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .naming {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .naming input {
    flex: 1 1 160px;
    min-width: 0;
  }
  .keep {
    align-self: flex-start;
  }
  .hint,
  .note {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  .note {
    color: var(--rcord-text-normal);
  }
  .note.error {
    color: var(--rcord-text-danger);
  }
  @media (max-width: 767px) {
    .chip button {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .chip {
      transition: none;
    }
  }
</style>
