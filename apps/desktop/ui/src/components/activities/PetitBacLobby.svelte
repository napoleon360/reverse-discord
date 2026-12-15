<script lang="ts">
  import { tick } from "svelte";
  import { flip } from "svelte/animate";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { motion } from "../../lib/avatarMotion";
  import { PETITBAC_PACKS, activePack, aboutMinutes, dropTarget, packCategories, pickOptions, playersBadge, reorder } from "../../lib/games/lobbyKit";
  import type { PetitBacPack, PresetSpec } from "../../lib/games/lobbyKit";
  import { rememberLast } from "../../lib/games/lobbyStore";
  import {
    CATEGORY_MAX_CHARS,
    CUSTOM_MAX,
    PER_ROUND,
    POOL_MAX,
    RARE_LETTERS,
    ROUND_CHOICES,
    TIMER_CHOICES,
    categoryProblem,
    cleanCategory,
    foldKey,
  } from "../../lib/games/petitbacView";
  import type { PetitBacOptions, PetitBacView } from "../../lib/games/petitbacView";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ActivityLobbyShell from "./lobby/ActivityLobbyShell.svelte";
  import LobbyField from "./lobby/LobbyField.svelte";
  import LobbyPresets from "./lobby/LobbyPresets.svelte";
  import LobbyRoster from "./lobby/LobbyRoster.svelte";
  import LobbyStart from "./lobby/LobbyStart.svelte";

  type Props = {
    session: ActivitySession;
    view: PetitBacView;
    options: PetitBacOptions;
    selfId: Id | null;
    hosting: boolean;
    online: boolean;
    compact: boolean;
    send: (payload: Record<string, unknown>) => boolean;
    nameOf: (userId: Id | null) => string;
  };

  let { session, view, options, selfId, hosting, online, compact, send, nameOf }: Props = $props();

  const uid = $props.id();
  const SPEC: PresetSpec = {
    rounds: { kind: "one", values: ROUND_CHOICES },
    timer_s: { kind: "one", values: TIMER_CHOICES },
    rare_letters: { kind: "flag" },
    announce: { kind: "flag" },
    categories: { kind: "texts", max: POOL_MAX, chars: CATEGORY_MAX_CHARS },
  };

  let draft = $state<string[] | null>(null);
  let customDraft = $state("");
  let error = $state<string | null>(null);
  let dragging = $state<number | null>(null);
  let over = $state<number | null>(null);
  let chips = $state<(HTMLElement | undefined)[]>([]);

  const editable = $derived(hosting && online);
  const categories = $derived(draft ?? options.categories);
  const problem = $derived(categoryProblem(categories, view.bank));
  const changed = $derived(draft !== null && JSON.stringify(draft) !== JSON.stringify(options.categories));
  const known = $derived(new Set(view.bank.map(foldKey)));
  const unused = $derived(view.bank.filter((name) => !categories.some((entry) => foldKey(entry) === foldKey(name))));
  const customCount = $derived(categories.filter((entry) => !known.has(foldKey(entry))).length);
  const pack = $derived(activePack(view.catalog, categories, foldKey));
  const players = $derived(view.players.length || session.participants.filter((entry) => entry.role === "player").length);
  const current = $derived<Record<string, unknown>>({ ...options, categories: [...options.categories] });
  const duration = $derived(aboutMinutes(options.rounds * (options.timer_s + 45)));
  const recap = $derived(
    `${options.rounds} manches de ${options.timer_s} s · ${options.categories.length} catégories, ${PER_ROUND} tirées par manche${options.rare_letters ? " · lettres rares" : ""} · ${duration}`,
  );
  const badges = $derived([
    { icon: "users" as const, text: playersBadge(1, session.max_players) },
    { icon: "clock" as const, text: duration },
    { icon: "hash" as const, text: `${PER_ROUND} catégories par manche` },
  ]);
  const blocker = $derived(changed ? "Enregistrez ou annulez d'abord vos changements de catégories." : null);
  const slide = $derived({ duration: $motion.reduced ? 0 : 160 });

  function setDraft(next: string[]): void {
    error = null;
    draft = next;
  }

  function addCategory(label: string): boolean {
    const clean = cleanCategory(label);
    if (clean === null) {
      error = `Une catégorie fait de 2 à ${CATEGORY_MAX_CHARS} caractères, sans chevrons.`;
      return false;
    }
    if (categories.some((entry) => foldKey(entry) === foldKey(clean))) {
      error = "Cette catégorie est déjà dans la liste.";
      return false;
    }
    if (categories.length >= POOL_MAX) {
      error = `${POOL_MAX} catégories au plus : retirez-en une d'abord.`;
      return false;
    }
    if (!known.has(foldKey(clean)) && customCount >= CUSTOM_MAX) {
      error = `${CUSTOM_MAX} catégories personnalisées au plus.`;
      return false;
    }
    setDraft([...categories, clean]);
    return true;
  }

  function submitCustom(event: SubmitEvent): void {
    event.preventDefault();
    if (addCategory(customDraft)) {
      customDraft = "";
    }
  }

  function choosePack(value: PetitBacPack): void {
    setDraft(packCategories(value, view.catalog, categories, foldKey));
  }

  function move(index: number, step: number): void {
    const target = index + step;
    if (target < 0 || target >= categories.length) {
      return;
    }
    setDraft(reorder(categories, index, target));
    void tick().then(() => chips[target]?.querySelector<HTMLButtonElement>(step < 0 ? "[data-move='up']" : "[data-move='down']")?.focus());
  }

  function remove(index: number): void {
    setDraft(categories.filter((_, at) => at !== index));
  }

  function onChipKey(event: KeyboardEvent, index: number): void {
    if (!event.altKey) {
      return;
    }
    if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      event.preventDefault();
      move(index, -1);
    } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      event.preventDefault();
      move(index, 1);
    }
  }

  function onDragStart(event: DragEvent, index: number): void {
    dragging = index;
    event.dataTransfer?.setData("text/plain", String(index));
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
    }
  }

  function onDragOver(event: DragEvent, index: number): void {
    if (dragging === null) {
      return;
    }
    event.preventDefault();
    over = index;
  }

  function onDrop(event: DragEvent, index: number): void {
    event.preventDefault();
    if (dragging !== null && dragging !== index) {
      setDraft(reorder(categories, dragging, index));
    }
    dragging = null;
    over = null;
  }

  function endDrag(): void {
    dragging = null;
    over = null;
  }

  let fingerDrag: { pointer: number; from: number } | null = null;

  function chipAt(x: number, y: number): number | null {
    return dropTarget(
      categories.map((_, index) => chips[index]?.getBoundingClientRect() ?? null),
      x,
      y,
    );
  }

  function onGripDown(event: PointerEvent, index: number): void {
    if (!editable || event.pointerType === "mouse") {
      return;
    }
    event.preventDefault();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    fingerDrag = { pointer: event.pointerId, from: index };
    dragging = index;
    over = index;
  }

  function onGripMove(event: PointerEvent): void {
    if (fingerDrag === null || fingerDrag.pointer !== event.pointerId) {
      return;
    }
    event.preventDefault();
    over = chipAt(event.clientX, event.clientY);
  }

  function onGripUp(event: PointerEvent): void {
    if (fingerDrag === null || fingerDrag.pointer !== event.pointerId) {
      return;
    }
    const from = fingerDrag.from;
    const to = chipAt(event.clientX, event.clientY);
    fingerDrag = null;
    endDrag();
    if (to !== null && to !== from) {
      setDraft(reorder(categories, from, to));
    }
  }

  function onGripCancel(event: PointerEvent): void {
    if (fingerDrag !== null && fingerDrag.pointer === event.pointerId) {
      fingerDrag = null;
      endDrag();
    }
  }

  function applyCategories(): void {
    if (draft !== null && problem === null && send({ type: "configure", options: { ...options, categories: draft } })) {
      draft = null;
    }
  }

  function configure(patch: Partial<PetitBacOptions>): void {
    if (editable) {
      send({ type: "configure", options: { ...options, ...patch } });
    }
  }

  function applyPreset(patch: Record<string, unknown>): void {
    draft = null;
    error = null;
    configure(patch as Partial<PetitBacOptions>);
  }

  function start(): void {
    if (send({ type: "start" })) {
      rememberLast(selfId, "petitbac", pickOptions(current, SPEC));
    }
  }
</script>

<ActivityLobbyShell
  game="petitbac"
  title="Le Petit Bac"
  subtitle={view.players.length <= 1
    ? "Contre-la-montre en solo : remplissez la grille au plus vite, chaque seconde restante rapporte un point."
    : "Une lettre, sept catégories : 10 points pour une réponse unique, 5 si quelqu'un a eu la même idée. Le premier qui remplit sa grille peut crier « Stop ! »."}
  {badges}
  testid="petitbac-lobby"
  {compact}
  startable={editable && !changed}
  {recap}
  extraTitle="Catégories"
  extraIcon="hash"
>
  {#snippet presets()}
    <LobbyPresets game="petitbac" {current} spec={SPEC} {editable} {selfId} apply={applyPreset} />
  {/snippet}

  {#snippet settings()}
    <div class="options" data-testid="petitbac-options">
      <div class="pair">
        <LobbyField label="Manches">
          {#snippet children(labelId)}
            <RcordSelect
              value={options.rounds}
              options={ROUND_CHOICES.map((value) => ({ value, label: `${value} manches` }))}
              labelledby={labelId}
              testid="petitbac-rounds"
              disabled={!editable}
              onchange={(value: number) => configure({ rounds: value })}
            />
          {/snippet}
        </LobbyField>
        <LobbyField label="Temps par manche">
          {#snippet children(labelId)}
            <RcordSegmented
              value={options.timer_s}
              options={TIMER_CHOICES.map((value) => ({ value, label: `${value} s`, testid: `petitbac-timer-${value}` }))}
              labelledby={labelId}
              disabled={!editable}
              testid="petitbac-timer"
              onchange={(value: number) => configure({ timer_s: value })}
            />
          {/snippet}
        </LobbyField>
      </div>
      <RcordSwitch
        checked={options.rare_letters}
        label="Lettres rares"
        hint={`Ajoute ${RARE_LETTERS.split("").join(", ")} au tirage.`}
        testid="petitbac-rare"
        disabled={!editable}
        onchange={(value) => configure({ rare_letters: value })}
      />
      <RcordSwitch
        checked={options.announce}
        label="Publier le résultat dans le salon"
        testid="petitbac-announce"
        disabled={!editable}
        onchange={(value) => configure({ announce: value })}
      />
    </div>
  {/snippet}

  {#snippet salon()}
    <LobbyRoster {session} {selfId} {nameOf} testid="petitbac-lobby-players" />
    <p class="hint">{players <= 1 ? "Seul, vous jouez contre la montre." : `${players} joueurs comparent leurs réponses à chaque manche.`}</p>
  {/snippet}

  {#snippet extra()}
    <div class="categories" data-testid="petitbac-categories">
      <p class="counter" data-testid="petitbac-category-count" aria-live="polite">
        <strong>{categories.length} catégorie{categories.length > 1 ? "s" : ""} active{categories.length > 1 ? "s" : ""}</strong>
        · {PER_ROUND} tirées à chaque manche · {customCount}/{CUSTOM_MAX} personnalisée{customCount > 1 ? "s" : ""}
      </p>

      {#if hosting}
        <div class="packs" role="group" aria-label="Packs de catégories" data-testid="petitbac-packs">
          {#each PETITBAC_PACKS as entry (entry.value)}
            {@const toggle = entry.value === "classic" || entry.value === "pop" || entry.value === "complete"}
            <button
              type="button"
              class="pack"
              class:on={toggle && pack === entry.value}
              aria-pressed={toggle ? pack === entry.value : undefined}
              title={entry.hint}
              disabled={!editable}
              data-testid={`petitbac-pack-${entry.value}`}
              onclick={() => choosePack(entry.value)}
            >
              {#if entry.value === "none"}
                <Icon name="trash" size={12} />
              {:else if entry.value === "all"}
                <Icon name="check-square" size={12} />
              {:else}
                <Icon name="sparkle" size={12} />
              {/if}
              {entry.label}
            </button>
          {/each}
        </div>
      {/if}

      {#if categories.length === 0}
        <p class="empty" data-testid="petitbac-categories-empty">Aucune catégorie : choisissez un pack ou ajoutez-en depuis la liste.</p>
      {:else}
        <ol class="active" aria-label="Catégories actives, dans l'ordre">
          {#each categories as category, index (category)}
            {@const custom = !known.has(foldKey(category))}
            <li
              bind:this={chips[index]}
              class="chip"
              class:custom
              class:dragging={dragging === index}
              class:over={over === index && dragging !== index}
              draggable={editable ? "true" : undefined}
              data-testid="petitbac-category"
              ondragstart={(event) => onDragStart(event, index)}
              ondragover={(event) => onDragOver(event, index)}
              ondrop={(event) => onDrop(event, index)}
              ondragend={endDrag}
              animate:flip={slide}
            >
              {#if editable}
                <span
                  class="grip"
                  aria-hidden="true"
                  data-testid="petitbac-category-grip"
                  onpointerdown={(event) => onGripDown(event, index)}
                  onpointermove={onGripMove}
                  onpointerup={onGripUp}
                  onpointercancel={onGripCancel}
                ><Icon name="grip" size={12} /></span>
              {/if}
              <span class="rank" aria-hidden="true">{index + 1}</span>
              <span class="name">{category}</span>
              {#if custom}
                <span class="tag">perso</span>
              {/if}
              {#if editable}
                <span class="moves">
                  <button
                    type="button"
                    class="mini"
                    data-move="up"
                    aria-label={`Avancer ${category}`}
                    title="Avancer (Alt + ←)"
                    disabled={index === 0}
                    onclick={() => move(index, -1)}
                    onkeydown={(event) => onChipKey(event, index)}
                  >
                    <Icon name="chevron-left" size={12} />
                  </button>
                  <button
                    type="button"
                    class="mini"
                    data-move="down"
                    aria-label={`Reculer ${category}`}
                    title="Reculer (Alt + →)"
                    disabled={index === categories.length - 1}
                    onclick={() => move(index, 1)}
                    onkeydown={(event) => onChipKey(event, index)}
                  >
                    <Icon name="chevron-right" size={12} />
                  </button>
                  <button
                    type="button"
                    class="mini drop"
                    aria-label={`Retirer ${category}`}
                    title="Retirer"
                    data-testid="petitbac-category-remove"
                    onclick={() => remove(index)}
                  >
                    <Icon name="close" size={12} />
                  </button>
                </span>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}

      {#if hosting}
        {#if unused.length > 0}
          <div class="pool">
            <p class="pool-title" id={`${uid}-pool`}>Ajouter depuis la liste de rcord</p>
            <ul class="bank" aria-labelledby={`${uid}-pool`} data-testid="petitbac-bank">
              {#each unused as name (name)}
                <li>
                  <button
                    type="button"
                    class="add"
                    disabled={!editable || categories.length >= POOL_MAX}
                    aria-label={`Ajouter ${name}`}
                    data-testid="petitbac-bank-add"
                    onclick={() => addCategory(name)}
                  >
                    <Icon name="plus" size={12} />{name}
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
        <form class="custom" onsubmit={submitCustom}>
          <label class="ui-form-label" for={`${uid}-custom`}>Catégorie personnalisée</label>
          <div class="custom-row">
            <input
              id={`${uid}-custom`}
              class="ui-field"
              type="text"
              maxlength={CATEGORY_MAX_CHARS}
              placeholder="Par exemple : Super-héros"
              autocomplete="off"
              disabled={!editable}
              bind:value={customDraft}
              data-testid="petitbac-custom"
            />
            <button type="submit" class="button-secondary ui-compact" disabled={!editable || cleanCategory(customDraft) === null} data-testid="petitbac-custom-add">
              <Icon name="plus" size={14} /> Créer
            </button>
          </div>
        </form>
        {#if error !== null}
          <p class="problem" role="alert" data-testid="petitbac-category-error">{error}</p>
        {/if}
        {#if problem !== null}
          <p class="problem" role="status" data-testid="petitbac-category-problem">{problem}</p>
        {/if}
        {#if changed}
          <div class="apply">
            <button type="button" class="button-primary ui-compact" disabled={problem !== null || !editable} data-testid="petitbac-categories-apply" onclick={applyCategories}>
              <Icon name="check" size={14} /> Enregistrer les catégories
            </button>
            <button type="button" class="button-quiet ui-compact" data-testid="petitbac-categories-cancel" onclick={() => ((draft = null), (error = null))}>Annuler</button>
          </div>
        {/if}
      {/if}
    </div>
  {/snippet}

  {#snippet actions()}
    {#if hosting}
      {#if blocker !== null}
        <p class="blocker" id={`${uid}-blocker`} data-testid="petitbac-start-blocker">{blocker}</p>
      {/if}
      <LobbyStart
        label="Tirer la première lettre"
        disabled={!editable || changed}
        describedby={blocker === null ? undefined : `${uid}-blocker`}
        testid="petitbac-start"
        onclick={start}
      />
    {:else}
      <p class="blocker" role="status"><Icon name="hourglass" size={14} /> L'hôte règle la partie puis tire la première lettre.</p>
    {/if}
  {/snippet}
</ActivityLobbyShell>

<style>
  .options,
  .categories {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 12px;
  }
  .counter {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .counter strong {
    color: var(--rcord-text-strong);
  }
  .packs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pack {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 4px 12px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-normal);
    font: inherit;
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      background-color var(--rcord-motion-fast) var(--rcord-ease),
      transform var(--rcord-motion-fast) var(--rcord-ease);
  }
  .pack:hover:not(:disabled) {
    border-color: var(--rcord-border-strong);
    color: var(--rcord-text-strong);
  }
  .pack:active:not(:disabled) {
    transform: scale(0.97);
  }
  .pack.on {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .pack:disabled {
    cursor: default;
    opacity: var(--rcord-state-disabled-opacity);
  }
  .pack:focus-visible,
  .mini:focus-visible,
  .add:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .active {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-height: 32px;
    padding: 2px 4px 2px 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      opacity var(--rcord-motion-fast) var(--rcord-ease);
  }
  .chip.custom {
    border-style: dashed;
  }
  .chip[draggable="true"] {
    cursor: grab;
  }
  .chip.dragging {
    opacity: 0.5;
  }
  .chip.over {
    border-color: var(--rcord-brand);
    box-shadow: -3px 0 0 var(--rcord-brand);
  }
  .grip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--rcord-text-faint);
    touch-action: none;
  }
  @media (pointer: coarse) {
    .grip {
      min-width: 44px;
      min-height: 44px;
      margin: -6px 0 -6px -6px;
    }
  }
  .rank {
    min-width: 1.25rem;
    color: var(--rcord-text-accent);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .name {
    min-width: 0;
    font-weight: var(--rcord-font-weight-medium);
    overflow-wrap: break-word;
  }
  .tag {
    padding: 0 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-bg-accent-faint);
    color: var(--rcord-text-accent);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-bold);
  }
  .moves {
    display: inline-flex;
    gap: 2px;
  }
  .mini {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .mini:hover:not(:disabled) {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .mini.drop:hover:not(:disabled) {
    color: var(--rcord-text-danger);
  }
  .mini:disabled {
    cursor: default;
    opacity: 0.35;
  }
  .pool {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pool-title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .bank {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 28px;
    padding: 2px 10px 2px 6px;
    border: 1px dashed var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    background: none;
    color: var(--rcord-text-normal);
    font: inherit;
    font-size: var(--rcord-font-size-xs);
    cursor: pointer;
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      background-color var(--rcord-motion-fast) var(--rcord-ease);
  }
  .add:hover:not(:disabled) {
    border-color: var(--rcord-brand);
    border-style: solid;
    background-color: var(--rcord-bg-accent-faint);
    color: var(--rcord-text-strong);
  }
  .add:disabled {
    cursor: default;
    opacity: var(--rcord-state-disabled-opacity);
  }
  .custom {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .custom .ui-form-label {
    margin: 0;
  }
  .custom-row,
  .apply {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .custom-row input {
    flex: 1 1 200px;
    min-width: 0;
  }
  .empty {
    margin: 0;
    padding: 12px;
    border: 1px dashed var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .problem {
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-xs);
  }
  .hint,
  .blocker {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  .blocker {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 420px;
  }
  @media (max-width: 767px) {
    .pack,
    .add,
    .chip {
      min-height: 44px;
    }
    .mini {
      width: 44px;
      height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pack,
    .chip,
    .add {
      transition: none;
    }
    .pack:active:not(:disabled) {
      transform: none;
    }
  }
</style>
