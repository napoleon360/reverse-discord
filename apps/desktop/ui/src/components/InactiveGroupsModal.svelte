<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { accentColor, avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app, describe, showFriends } from "../lib/store";
  import {
    INACTIVE_DAY_CHOICES,
    LEAVE_GROUPS_MAX,
    LEAVE_REASONS,
    batches,
    countLabel,
    groupTitle,
    inactivityLabel,
    remainingGroups,
  } from "../lib/socialText";
  import { inactiveGroups, leaveGroups } from "../lib/summaries";
  import type { InactiveGroup, LeaveGroupsResult } from "../lib/summaries";
  import Icon from "./Icon.svelte";

  type Props = { onclose: () => void };

  let { onclose }: Props = $props();

  let days = $state<number>(INACTIVE_DAY_CHOICES[0]);
  let groups = $state<InactiveGroup[]>([]);
  let loading = $state(true);
  let failure = $state<string | null>(null);
  let offline = $state(false);
  let selected = $state<Id[]>([]);
  let silent = $state(false);
  let confirming = $state(false);
  let busy = $state(false);
  let result = $state<LeaveGroupsResult | null>(null);
  let titles = $state<Record<Id, string>>({});
  let groupCount = $state(0);
  let generation = 0;

  const selfId = $derived($app.user?.id ?? null);
  const remaining = $derived(remainingGroups(groupCount, selected.length));
  const allSelected = $derived(groups.length > 0 && selected.length === groups.length);
  const someSelected = $derived(selected.length > 0 && !allSelected);

  async function load(): Promise<void> {
    const ticket = ++generation;
    loading = true;
    failure = null;
    offline = false;
    try {
      const listed = await inactiveGroups(days);
      if (ticket !== generation) {
        return;
      }
      groups = listed.groups;
      groupCount = listed.group_count;
      selected = selected.filter((id) => listed.groups.some((group) => group.id === id));
      titles = { ...titles, ...Object.fromEntries(listed.groups.map((group) => [group.id, groupTitle(group, selfId)])) };
    } catch (error) {
      if (ticket !== generation) {
        return;
      }
      offline = typeof navigator !== "undefined" && navigator.onLine === false;
      failure = describe(error);
    } finally {
      if (ticket === generation) {
        loading = false;
      }
    }
  }

  function choose(next: number): void {
    if (next === days || busy) {
      return;
    }
    days = next;
    confirming = false;
  }

  function toggle(id: Id, on: boolean): void {
    selected = on ? [...selected.filter((entry) => entry !== id), id] : selected.filter((entry) => entry !== id);
    confirming = false;
  }

  function toggleAll(on: boolean): void {
    selected = on ? groups.map((group) => group.id) : [];
    confirming = false;
  }

  async function leave(): Promise<void> {
    if (!confirming) {
      confirming = true;
      return;
    }
    busy = true;
    result = null;
    const outcome: LeaveGroupsResult = { left: [], failed: [] };
    try {
      for (const batch of batches(selected, LEAVE_GROUPS_MAX)) {
        const done = await leaveGroups(batch, silent);
        outcome.left.push(...done.left);
        outcome.failed.push(...done.failed);
      }
    } catch (error) {
      const settled = new Set([...outcome.left, ...outcome.failed.map((entry) => entry.id)]);
      outcome.failed.push(
        ...selected.filter((id) => !settled.has(id)).map((id) => ({ id, reason: "failed" as const })),
      );
      failure = describe(error);
    }
    const left = new Set(outcome.left);
    const activeLeft = $app.activeDmId !== null && left.has($app.activeDmId);
    app.update((state) => ({ ...state, dms: state.dms.filter((entry) => !left.has(entry.id)) }));
    if (activeLeft) {
      showFriends();
    }
    groups = groups.filter((group) => !left.has(group.id));
    groupCount = remainingGroups(groupCount, left.size);
    selected = outcome.failed.map((entry) => entry.id).filter((id) => groups.some((group) => group.id === id));
    result = outcome;
    confirming = false;
    busy = false;
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !busy) {
      if (confirming) {
        confirming = false;
      } else {
        onclose();
      }
    }
  }

  function indeterminate(node: HTMLInputElement, value: boolean) {
    node.indeterminate = value;
    return {
      update(next: boolean) {
        node.indeterminate = next;
      },
    };
  }

  $effect(() => {
    void load();
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer le nettoyage des groupes" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="inactive-groups-title"
    aria-describedby="inactive-groups-subtitle"
    data-testid="inactive-groups"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="hourglass" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="inactive-groups-title">Nettoyer les groupes inactifs</h2>
        <p class="ui-dialog-subtitle" id="inactive-groups-subtitle">
          Groupes sans aucun message depuis {days} jours ou plus.
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" disabled={busy} onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    <div class="ui-dialog-body body">
      <div class="periods" role="radiogroup" aria-label="Durée d'inactivité">
        {#each INACTIVE_DAY_CHOICES as choice (choice)}
          <label class="ui-choice">
            <input
              type="radio"
              name="inactive-days"
              value={choice}
              checked={days === choice}
              disabled={busy}
              data-testid={`inactive-days-${choice}`}
              onchange={() => choose(choice)}
            />
            {choice} jours
          </label>
        {/each}
      </div>

      {#if result !== null}
        <div class="ui-alert success" role="status" data-testid="inactive-groups-result">
          <p>
            {result.left.length === 0
              ? "Aucun groupe n'a été quitté."
              : `Vous avez quitté ${countLabel(result.left.length, "groupe", "groupes")}.`}
          </p>
          {#if result.failed.length > 0}
            <ul class="failures" data-testid="inactive-groups-failures">
              {#each result.failed as entry (entry.id)}
                <li>{titles[entry.id] ?? "Groupe"} : {LEAVE_REASONS[entry.reason]}</li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}

      {#if loading && groups.length === 0}
        <p class="state" role="status" data-testid="inactive-groups-loading">Recherche des groupes inactifs…</p>
      {:else if failure !== null && groups.length === 0}
        <div class="state" role="alert" data-testid="inactive-groups-error">
          <p>
            {offline
              ? "Hors ligne : reconnectez-vous pour lister vos groupes inactifs."
              : `La liste n'a pas pu être chargée : ${failure}.`}
          </p>
          <button type="button" class="button-secondary ui-compact" onclick={() => void load()}>Réessayer</button>
        </div>
      {:else if groups.length === 0}
        <p class="state" data-testid="inactive-groups-empty">
          Aucun groupe sans message depuis {days} jours : rien à nettoyer.
        </p>
      {:else}
        <label class="ui-choice select-all">
          <input
            type="checkbox"
            checked={allSelected}
            use:indeterminate={someSelected}
            disabled={busy}
            data-testid="inactive-groups-all"
            onchange={(event) => toggleAll(event.currentTarget.checked)}
          />
          Tout sélectionner ({groups.length})
        </label>
        <ul class="groups" aria-label="Groupes inactifs" data-testid="inactive-groups-list">
          {#each groups as group (group.id)}
            {@const picture = avatarPicture(group.icon_url, { motion: $motion, always: true })}
            {@const name = titles[group.id] ?? groupTitle(group, selfId)}
            <li>
              <label class="group-row" data-testid="inactive-group" data-dm-id={group.id}>
                <input
                  type="checkbox"
                  checked={selected.includes(group.id)}
                  disabled={busy}
                  aria-label={`Sélectionner ${name}`}
                  onchange={(event) => toggle(group.id, event.currentTarget.checked)}
                />
                <span class="mark" style:background={picture === null ? accentColor(group.id) : undefined} aria-hidden="true">
                  {#if picture}
                    <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
                  {:else}
                    {initials(name)}
                  {/if}
                </span>
                <span class="group-text">
                  <strong>{name}</strong>
                  <span>
                    {countLabel(group.recipients.length, "membre", "membres")} · dernière activité
                    {inactivityLabel(group.last_activity_at)}
                  </span>
                </span>
              </label>
            </li>
          {/each}
        </ul>
        <label class="ui-choice silent">
          <input type="checkbox" bind:checked={silent} disabled={busy} data-testid="inactive-groups-silent" />
          Partir sans prévenir le groupe
        </label>
        <p class="ui-hint">
          {silent
            ? "Aucun message ne sera publié : les membres verront seulement la liste des participants changer."
            : "Chaque groupe recevra un message « … a quitté le groupe ». Cochez l'option ci-dessus pour partir discrètement."}
          Si vous êtes propriétaire d'un groupe, la propriété passe à un autre membre.
        </p>
      {/if}

      {#if confirming}
        <p class="ui-alert danger" role="alert" data-testid="inactive-groups-confirm">
          Vous allez quitter {countLabel(selected.length, "groupe", "groupes")} ; il vous en restera {remaining}.
          Cette action est définitive : il faudra être réinvité pour revenir.
        </p>
      {/if}
    </div>

    <footer class="ui-dialog-foot">
      <button
        type="button"
        class="button-secondary"
        disabled={busy}
        onclick={() => (confirming ? (confirming = false) : onclose())}
      >
        {confirming ? "Retour" : "Fermer"}
      </button>
      <button
        type="button"
        class="button-danger"
        disabled={busy || selected.length === 0}
        data-testid="inactive-groups-leave"
        onclick={() => void leave()}
      >
        <Icon name="logout" size={15} />
        {busy
          ? "Départ en cours…"
          : confirming
            ? `Confirmer : quitter ${countLabel(selected.length, "groupe", "groupes")}`
            : selected.length === 0
              ? "Quitter les groupes"
              : `Quitter ${countLabel(selected.length, "groupe", "groupes")}`}
      </button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(560px, 100%);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .periods {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  .state p {
    margin: 0;
  }
  .select-all {
    align-self: flex-start;
    font-variant-numeric: tabular-nums;
  }
  .groups {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: min(320px, 40dvh);
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .group-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 8px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    cursor: pointer;
    transition: border-color var(--transition);
  }
  .group-row:hover {
    border-color: var(--border-strong);
  }
  .group-row:has(input:checked) {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .group-row input {
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .mark img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .group-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .group-text strong {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .silent {
    align-self: flex-start;
  }
  .failures {
    margin: 6px 0 0;
    padding-left: 18px;
  }
  .ui-alert p {
    margin: 0;
  }
  @media (max-width: 767px) {
    .ui-dialog-subtitle {
      overflow: visible;
      text-overflow: clip;
      white-space: normal;
    }
    .group-row {
      min-height: 44px;
    }
    .ui-dialog-foot button {
      min-height: 44px;
    }
  }
</style>
