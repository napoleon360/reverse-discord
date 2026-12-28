<script lang="ts">
  import { tick } from "svelte";
  import { gatedRole, managedRoles, roleAuthority, roleTarget, toggleRole } from "../lib/memberPopout";
  import type { Id, Role } from "../lib/apiAll";
  import { nameInk } from "../lib/nameInk";
  import { roleColor, rolePaint } from "../lib/permissions";
  import { canToggleRole, editsAnyRole } from "../lib/roleGate";
  import { app, isEveryoneRole, rolesOf, sortRoles } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { userId: Id };

  let { userId }: Props = $props();

  function foldText(value: string): string {
    return value.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase("fr");
  }

  const uid = $props.id();
  let managed = $state<ReadonlySet<Id>>(new Set());
  let adding = $state(false);
  let search = $state("");
  let failure = $state<string | null>(null);
  let pending = $state<Id | null>(null);
  let addButton = $state<HTMLButtonElement | undefined>(undefined);
  let searchField = $state<HTMLInputElement | undefined>(undefined);

  const guildId = $derived($app.activeGuildId);
  const authority = $derived(roleAuthority($app));
  const target = $derived(roleTarget($app, userId));
  const editable = $derived(editsAnyRole(authority, target));
  const heldIds = $derived($app.memberRoles[userId] ?? []);
  const held = $derived(sortRoles(rolesOf($app, userId).filter((role) => !isEveryoneRole(role))));
  const candidates = $derived(
    editable
      ? sortRoles(
          $app.roles.filter(
            (role) =>
              !heldIds.includes(role.id) && canToggleRole(authority, target, gatedRole(role, managed), true),
          ),
        )
      : [],
  );
  const needle = $derived(foldText(search.trim()));
  const matches = $derived(needle === "" ? candidates : candidates.filter((role) => foldText(role.name).includes(needle)));

  $effect(() => {
    const guild = guildId;
    if (!editable || guild === null) {
      return;
    }
    let stale = false;
    void managedRoles(guild).then((ids) => {
      if (!stale) {
        managed = ids;
      }
    });
    return () => {
      stale = true;
    };
  });

  function swatch(role: Role, otherwise: string): string {
    return $nameInk(rolePaint(role), "card", true) ?? roleColor(role.color) ?? otherwise;
  }

  async function openSearch(): Promise<void> {
    adding = !adding;
    search = "";
    failure = null;
    if (adding) {
      await tick();
      searchField?.focus();
    }
  }

  async function closeSearch(): Promise<void> {
    adding = false;
    await tick();
    addButton?.focus();
  }

  async function change(roleId: Id, assigned: boolean): Promise<void> {
    if (pending !== null) {
      return;
    }
    pending = roleId;
    failure = null;
    const outcome = await toggleRole(userId, roleId, assigned);
    pending = null;
    if (!outcome.ok) {
      failure = outcome.error;
      return;
    }
    if (assigned) {
      await closeSearch();
    }
  }

  function onSearchKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void closeSearch();
    } else if (event.key === "Enter") {
      event.preventDefault();
      const first = matches[0];
      if (first !== undefined) {
        void change(first.id, true);
      }
    }
  }
</script>

{#if held.length > 0 || candidates.length > 0}
  <section class="roles" aria-labelledby={`${uid}-title`} data-testid="popout-roles">
    <h3 class="label" id={`${uid}-title`}>Rôles</h3>
    <ul class="pills">
      {#each held as role (role.id)}
        {@const removable = editable && canToggleRole(authority, target, gatedRole(role, managed), false)}
        <li class="pill" data-testid="popout-role" data-role-id={role.id}>
          <span class="swatch" style:background={swatch(role, "var(--pop-muted)")}></span>
          <span class="name">{role.name}</span>
          {#if removable}
            <button
              type="button"
              class="remove"
              aria-label={`Retirer le rôle ${role.name}`}
              data-testid="popout-role-remove"
              disabled={pending !== null}
              onclick={() => void change(role.id, false)}
            >
              <Icon name="close" size={12} />
            </button>
          {/if}
        </li>
      {/each}
      {#if candidates.length > 0}
        <li class="add-slot">
          <button
            type="button"
            class="add"
            aria-label="Ajouter un rôle"
            aria-expanded={adding}
            aria-controls={`${uid}-search`}
            data-testid="popout-role-add"
            bind:this={addButton}
            onclick={() => void openSearch()}
          >
            <Icon name="plus" size={14} />
          </button>
        </li>
      {/if}
    </ul>
    {#if adding}
      <div class="search" id={`${uid}-search`}>
        <input
          class="ui-field"
          type="search"
          placeholder="Rechercher un rôle"
          aria-label="Rechercher un rôle à ajouter"
          autocomplete="off"
          data-testid="popout-role-search"
          bind:value={search}
          bind:this={searchField}
          onkeydown={onSearchKey}
        />
        <ul class="options">
          {#each matches as role (role.id)}
            <li>
              <button
                type="button"
                class="option"
                data-testid="popout-role-option"
                data-role-id={role.id}
                disabled={pending !== null}
                onclick={() => void change(role.id, true)}
                onkeydown={(event) => {
                  if (event.key === "Escape") {
                    event.preventDefault();
                    event.stopPropagation();
                    void closeSearch();
                  }
                }}
              >
                <span class="swatch" style:background={swatch(role, "var(--text-muted)")}></span>
                <span class="name">{role.name}</span>
              </button>
            </li>
          {:else}
            <li class="empty">Aucun rôle ne correspond.</li>
          {/each}
        </ul>
      </div>
    {/if}
    {#if failure}
      <p class="error" role="alert" data-testid="popout-role-error">{failure}</p>
    {/if}
  </section>
{/if}

<style>
  .roles {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .label {
    margin: 0;
    color: var(--pop-strong);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    min-height: 24px;
    padding: 2px 6px;
    border: 1px solid var(--pop-border);
    border-radius: var(--radius-sm);
    background-color: var(--pop-pill);
    color: var(--pop-text);
    font-size: 0.75rem;
    box-sizing: border-box;
  }
  .swatch {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .remove,
  .add {
    display: inline-grid;
    place-items: center;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--pop-text);
    cursor: pointer;
  }
  .remove {
    width: 18px;
    height: 18px;
  }
  .add {
    width: 26px;
    height: 24px;
    border: 1px dashed var(--pop-border);
    background-color: var(--pop-pill);
  }
  .remove:hover,
  .add:hover {
    background-color: var(--pop-border);
  }
  .add-slot {
    display: inline-flex;
  }
  .search {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--bg-floating);
    color: var(--text-normal);
  }
  .options {
    display: flex;
    flex-direction: column;
    max-height: 168px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 32px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-normal);
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  .option:hover,
  .option:focus-visible {
    background-color: var(--bg-hover);
  }
  .empty {
    padding: 6px 8px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .error {
    margin: 0;
    padding: 6px 8px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-md);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.75rem;
  }
  @media (max-width: 767px) {
    .remove {
      width: 32px;
      height: 32px;
    }
    .add {
      width: 44px;
      height: 32px;
    }
    .option {
      min-height: 44px;
    }
  }
</style>
