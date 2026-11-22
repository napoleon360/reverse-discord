<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id, Role, RoleSpec } from "../lib/api";
  import { displayName } from "../lib/format";
  import {
    MANAGE_GUILD,
    PERMISSION_FLAGS,
    colorToHex,
    grants,
    hexToColor,
    roleColor,
    withFlag,
  } from "../lib/permissions";
  import {
    app,
    guildPermissions,
    isEveryoneRole,
    removeRole,
    saveRole,
    setMemberRole,
  } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { onclose?: () => void; embedded?: boolean };

  type Draft = {
    name: string;
    colorHex: string;
    hoist: boolean;
    mentionable: boolean;
    position: number;
    permissions: number;
  };

  const NEW_ROLE = "new";
  const DEFAULT_COLOR = "#99aab5";
  const POSITION_MAX = 1000;
  const EVERYONE_LABEL = "Tout le monde";

  let { onclose, embedded = false }: Props = $props();

  let selectedId = $state<Id | typeof NEW_ROLE | null>(null);
  let draft = $state<Draft>(emptyDraft());
  let busy = $state(false);
  let confirmingDelete = $state(false);
  let notice = $state<string | null>(null);

  const canManage = $derived(grants(guildPermissions($app), MANAGE_GUILD));
  const guild = $derived($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null);
  const selectedRole = $derived(
    selectedId === null || selectedId === NEW_ROLE
      ? null
      : ($app.roles.find((role) => role.id === selectedId) ?? null),
  );
  const holders = $derived(
    selectedRole === null
      ? 0
      : $app.members.filter((member) =>
          ($app.memberRoles[member.id] ?? []).includes(selectedRole.id),
        ).length,
  );
  const everyoneSelected = $derived(selectedRole !== null && isEveryoneRole(selectedRole));

  function emptyDraft(): Draft {
    return {
      name: "",
      colorHex: DEFAULT_COLOR,
      hoist: false,
      mentionable: true,
      position: 0,
      permissions: 0,
    };
  }

  function roleLabel(role: Role): string {
    return isEveryoneRole(role) ? EVERYONE_LABEL : role.name;
  }

  function select(role: Role): void {
    selectedId = role.id;
    draft = {
      name: role.name,
      colorHex: role.color > 0 ? colorToHex(role.color) : DEFAULT_COLOR,
      hoist: role.hoist,
      mentionable: role.mentionable !== false,
      position: role.position,
      permissions: role.permissions,
    };
    confirmingDelete = false;
    notice = null;
  }

  function startNew(): void {
    selectedId = NEW_ROLE;
    draft = emptyDraft();
    confirmingDelete = false;
    notice = null;
  }

  function togglePermission(bit: number, event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    draft.permissions = withFlag(draft.permissions, bit, input.checked);
  }

  function boundedPosition(): number {
    const position = Number.isFinite(draft.position) ? Math.trunc(draft.position) : 0;
    return Math.min(Math.max(position, 0), POSITION_MAX);
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const name = draft.name.trim();
    if (busy || selectedId === null || (name === "" && !everyoneSelected)) {
      return;
    }
    const spec: RoleSpec = everyoneSelected
      ? { permissions: draft.permissions }
      : {
          name,
          color: hexToColor(draft.colorHex),
          hoist: draft.hoist,
          mentionable: draft.mentionable,
          position: boundedPosition(),
          permissions: draft.permissions,
        };
    busy = true;
    const saved = await saveRole(selectedId === NEW_ROLE ? null : selectedId, spec);
    busy = false;
    if (saved !== null) {
      select(saved);
      notice = "Rôle enregistré.";
    }
  }

  async function remove(): Promise<void> {
    if (busy || selectedRole === null || everyoneSelected) {
      return;
    }
    if (!confirmingDelete) {
      confirmingDelete = true;
      return;
    }
    busy = true;
    const removed = await removeRole(selectedRole.id);
    busy = false;
    confirmingDelete = false;
    if (removed) {
      selectedId = null;
      draft = emptyDraft();
      notice = "Rôle supprimé.";
    }
  }

  async function toggleMember(userId: Id, event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    if (selectedRole === null) {
      return;
    }
    const wanted = input.checked;
    input.disabled = true;
    const applied = await setMemberRole(userId, selectedRole.id, wanted);
    input.disabled = false;
    if (!applied) {
      input.checked = !wanted;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !embedded) {
      onclose?.();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet body()}
    {#if !canManage}
      <p class="notice">
        Lecture seule : la permission « Gérer le serveur » est nécessaire pour modifier les rôles.
      </p>
    {/if}

    <div class="layout">
      <nav class="role-list" aria-label="Liste des rôles">
        <button type="button" class="new" disabled={!canManage} onclick={startNew}>
          + Nouveau rôle
        </button>
        {#each $app.roles as role (role.id)}
          <button
            type="button"
            class="role"
            class:active={role.id === selectedId}
            aria-current={role.id === selectedId ? "true" : undefined}
            onclick={() => select(role)}
          >
            <span class="swatch" style:background={roleColor(role.color) ?? "#949ba4"}></span>
            <span class="role-name">{roleLabel(role)}</span>
            {#if isEveryoneRole(role)}
              <span class="badge" title="Rôle de base de tous les membres">base</span>
            {:else if role.hoist}
              <span class="badge" title="Affiché séparément">séparé</span>
            {/if}
          </button>
        {:else}
          <p class="empty">Aucun rôle pour l'instant.</p>
        {/each}
      </nav>

      {#if selectedId === null}
        <p class="placeholder">Sélectionnez un rôle ou créez-en un nouveau.</p>
      {:else}
        <form class="editor" onsubmit={save}>
          {#if everyoneSelected}
            <p class="everyone">
              <strong>{EVERYONE_LABEL}</strong> est le rôle de base du serveur : chaque membre le
              détient. Seules ses permissions se règlent ; il ne peut être ni renommé, ni déplacé,
              ni supprimé.
            </p>
          {/if}
          <fieldset class="ui-section" disabled={!canManage || busy || everyoneSelected}>
            <legend>{selectedId === NEW_ROLE ? "Nouveau rôle" : "Modifier le rôle"}</legend>
            <label class="ui-form-label">
              Nom
              <input class="ui-field" type="text" bind:value={draft.name} maxlength="64" required />
            </label>
            <div class="inline">
              <label class="ui-form-label">
                Couleur
                <span class="color">
                  <input type="color" bind:value={draft.colorHex} aria-label="Couleur du rôle" />
                  <code>{draft.colorHex.toUpperCase()}</code>
                </span>
              </label>
              <label class="ui-form-label">
                Position hiérarchique
                <input class="ui-field" type="number" bind:value={draft.position} min="0" max={POSITION_MAX} />
              </label>
            </div>
            <label class="check">
              <input type="checkbox" bind:checked={draft.hoist} />
              <span>
                Afficher les membres de ce rôle séparément
                <small>Les membres apparaissent sous un intitulé dédié dans la liste.</small>
              </span>
            </label>
            <label class="check">
              <input type="checkbox" data-testid="role-mentionable" bind:checked={draft.mentionable} />
              <span>
                Autoriser tout le monde à @mentionner ce rôle
                <small>
                  Décoché, seuls les membres autorisés à mentionner @everyone peuvent le mentionner.
                </small>
              </span>
            </label>
            <p class="preview">
              Aperçu :
              <strong style:color={draft.colorHex}>{draft.name.trim() || "Nom du rôle"}</strong>
            </p>
          </fieldset>

          <fieldset class="ui-section permissions" disabled={!canManage || busy}>
            <legend>Permissions</legend>
            {#each PERMISSION_FLAGS as flag (flag.key)}
              <label class="check">
                <input
                  type="checkbox"
                  checked={(draft.permissions & flag.bit) !== 0}
                  onchange={(event) => togglePermission(flag.bit, event)}
                />
                <span>
                  {flag.label}
                  <small>{flag.hint}</small>
                </span>
              </label>
            {/each}
          </fieldset>

          <div class="ui-actions">
            <button
              class="button-primary"
              type="submit"
              disabled={!canManage || busy || (draft.name.trim() === "" && !everyoneSelected)}
            >
              Enregistrer
            </button>
            {#if selectedRole !== null && !everyoneSelected}
              <button
                type="button"
                class="button-danger"
                disabled={!canManage || busy}
                onclick={() => void remove()}
              >
                {confirmingDelete ? "Confirmer la suppression" : "Supprimer le rôle"}
              </button>
            {/if}
            {#if notice}
              <span class="saved" role="status">{notice}</span>
            {/if}
          </div>

          {#if selectedRole !== null && !everyoneSelected}
            <fieldset class="ui-section members" disabled={!canManage}>
              <legend>Membres ayant ce rôle — {holders}</legend>
              {#each $app.members as member (member.id)}
                <label class="check">
                  <input
                    type="checkbox"
                    checked={($app.memberRoles[member.id] ?? []).includes(selectedRole.id)}
                    onchange={(event) => void toggleMember(member.id, event)}
                  />
                  <span>{displayName(member)} <small>@{member.username}</small></span>
                </label>
              {/each}
            </fieldset>
          {/if}
        </form>
      {/if}
    </div>
{/snippet}

{#if embedded}
  <div class="manager embedded" data-testid="role-manager-panel">
    {@render body()}
  </div>
{:else}
  <div class="ui-overlay">
    <button
      type="button"
      class="ui-backdrop"
      aria-label="Fermer l'éditeur de rôles"
      onclick={() => onclose?.()}
    ></button>
    <div
      class="ui-dialog manager"
      role="dialog"
      aria-modal="true"
      aria-labelledby="role-manager-title"
      data-testid="role-manager-panel"
      use:focusTrap
    >
      <header class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name="shield" size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id="role-manager-title">Rôles{guild ? ` — ${guild.name}` : ""}</h2>
        </div>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={() => onclose?.()}>
          <Icon name="close" size={18} />
        </button>
      </header>
      {@render body()}
    </div>
  </div>
{/if}

<style>
  .notice {
    margin: 0;
    padding: 8px 18px;
    background: var(--bg-warning-soft);
    color: var(--text-warning);
    font-size: 0.8125rem;
  }
  .layout {
    display: grid;
    grid-template-columns: 220px 1fr;
    min-height: 0;
    overflow: hidden;
  }
  .role-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    overflow-y: auto;
    border-right: 1px solid var(--border-subtle);
    background: var(--bg-secondary);
  }
  .role,
  .new {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
  }
  .new {
    justify-content: center;
    background: var(--accent);
    color: var(--text-on-accent);
  }
  .role.active {
    background: var(--bg-selected);
    color: var(--text-selected);
  }
  .role-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .swatch {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }
  .badge {
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--bg-tertiary);
    color: var(--text-muted);
    font-size: 0.625rem;
  }
  .placeholder,
  .empty {
    margin: 0;
    padding: 24px;
    color: var(--text-faint);
    font-size: 0.875rem;
  }
  .everyone {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--bg-secondary);
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow-y: auto;
  }
  .inline {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  input[type="text"],
  input[type="number"] {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  .color {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  input[type="color"] {
    width: 44px;
    height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }
  .check {
    display: flex;
    flex-direction: row;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .check span {
    display: flex;
    flex-direction: column;
  }
  small {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .permissions,
  .members {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
  }
  .preview {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  @media (max-width: 640px) {
  .layout {
    grid-template-columns: 1fr;
    overflow-y: auto;
  }
  }
  .manager {
    width: min(900px, 100%);
    height: min(700px, 100%);
  }
  .manager.embedded {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: min(640px, calc(100vh - 140px));
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
  }
  .layout {
    flex: 1;
  }
  .editor > .ui-actions {
    position: sticky;
    bottom: 0;
    z-index: 1;
    margin-top: auto;
    padding: 12px 0 16px;
    border-top: 1px solid var(--border-subtle);
    background-color: var(--surface-raised);
  }
  .swatch {
    box-shadow: 0 0 0 2px var(--border-muted);
  }
  .badge {
    border-radius: var(--radius-pill);
    font-weight: 700;
  }
  .role-list {
    gap: 2px;
    padding: 10px;
    background-color: var(--surface-sidebar);
  }
  .role,
  .new {
    min-height: 2.25rem;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    font-size: 0.875rem;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .role:hover {
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .role.active {
    box-shadow: inset 2px 0 0 var(--brand);
  }
  .new {
    margin-bottom: 6px;
    background-image: var(--accent-gradient);
    font-weight: 600;
  }
  .editor {
    gap: 16px;
    padding: 16px 18px 0;
  }
  .everyone {
    border: 1px solid var(--border-subtle);
    background-color: var(--surface-inset);
  }
  .check {
    padding: 8px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    cursor: pointer;
  }
  .check input {
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  .permissions,
  .members {
    gap: 6px;
  }
  @media (max-width: 767px) {
    .manager {
      height: 100%;
    }
    .role,
    .new {
      min-height: 44px;
    }
  }
  .saved {
    color: var(--text-success);
    font-size: 0.8125rem;
    font-weight: 600;
  }
</style>
