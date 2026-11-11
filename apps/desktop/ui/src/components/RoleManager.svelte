<script lang="ts">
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

  type Props = { onclose: () => void };

  type Draft = {
    name: string;
    colorHex: string;
    hoist: boolean;
    position: number;
    permissions: number;
  };

  const NEW_ROLE = "new";
  const DEFAULT_COLOR = "#99aab5";
  const POSITION_MAX = 1000;
  const EVERYONE_LABEL = "Tout le monde";

  let { onclose }: Props = $props();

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
    return { name: "", colorHex: DEFAULT_COLOR, hoist: false, position: 0, permissions: 0 };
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
    if (event.key === "Escape") {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="overlay">
  <button type="button" class="backdrop" aria-label="Fermer l'éditeur de rôles" onclick={onclose}
  ></button>
  <div class="manager" role="dialog" aria-modal="true" aria-labelledby="role-manager-title">
    <header>
      <h2 id="role-manager-title">Rôles{guild ? ` — ${guild.name}` : ""}</h2>
      <button type="button" class="ghost" onclick={onclose}>Fermer</button>
    </header>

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
          <fieldset disabled={!canManage || busy || everyoneSelected}>
            <legend>{selectedId === NEW_ROLE ? "Nouveau rôle" : "Modifier le rôle"}</legend>
            <label>
              Nom
              <input type="text" bind:value={draft.name} maxlength="64" required />
            </label>
            <div class="inline">
              <label>
                Couleur
                <span class="color">
                  <input type="color" bind:value={draft.colorHex} aria-label="Couleur du rôle" />
                  <code>{draft.colorHex.toUpperCase()}</code>
                </span>
              </label>
              <label>
                Position hiérarchique
                <input type="number" bind:value={draft.position} min="0" max={POSITION_MAX} />
              </label>
            </div>
            <label class="check">
              <input type="checkbox" bind:checked={draft.hoist} />
              <span>
                Afficher les membres de ce rôle séparément
                <small>Les membres apparaissent sous un intitulé dédié dans la liste.</small>
              </span>
            </label>
            <p class="preview">
              Aperçu :
              <strong style:color={draft.colorHex}>{draft.name.trim() || "Nom du rôle"}</strong>
            </p>
          </fieldset>

          <fieldset class="permissions" disabled={!canManage || busy}>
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

          <div class="actions">
            <button
              type="submit"
              disabled={!canManage || busy || (draft.name.trim() === "" && !everyoneSelected)}
            >
              Enregistrer
            </button>
            {#if selectedRole !== null && !everyoneSelected}
              <button
                type="button"
                class="danger"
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
            <fieldset class="members" disabled={!canManage}>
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
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(0, 0, 0, 0.6);
    cursor: default;
  }
  .manager {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(860px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 10px;
    background: #313338;
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.6);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    border-bottom: 1px solid #1e1f22;
  }
  h2 {
    margin: 0;
    font-size: 17px;
  }
  .notice {
    margin: 0;
    padding: 8px 18px;
    background: #4a3f1c;
    color: #fbe2a4;
    font-size: 13px;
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
    border-right: 1px solid #1e1f22;
    background: #2b2d31;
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
    color: #dbdee1;
    text-align: left;
    cursor: pointer;
  }
  .new {
    justify-content: center;
    background: #5865f2;
    color: #fff;
  }
  .role.active {
    background: #404249;
    color: #fff;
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
    background: #1e1f22;
    color: #b5bac1;
    font-size: 10px;
  }
  .placeholder,
  .empty {
    margin: 0;
    padding: 24px;
    color: #949ba4;
    font-size: 14px;
  }
  .everyone {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: #2b2d31;
    color: #dbdee1;
    font-size: 13px;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow-y: auto;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 12px;
    border: 1px solid #1e1f22;
    border-radius: 8px;
  }
  legend {
    padding: 0 6px;
    color: #b5bac1;
    font-size: 12px;
    text-transform: uppercase;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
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
    background: #1e1f22;
    color: #f2f3f5;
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
    flex-direction: row;
    align-items: flex-start;
    gap: 8px;
    color: #dbdee1;
    font-size: 13px;
  }
  .check span {
    display: flex;
    flex-direction: column;
  }
  small {
    color: #949ba4;
    font-size: 11px;
  }
  .permissions,
  .members {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
  }
  .preview {
    margin: 0;
    color: #b5bac1;
    font-size: 13px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .actions button,
  .ghost {
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  .ghost {
    background: #4e5058;
  }
  .actions button.danger {
    background: #da373c;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .saved {
    color: #23a559;
    font-size: 13px;
  }
  @media (max-width: 640px) {
    .layout {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
  }
</style>
