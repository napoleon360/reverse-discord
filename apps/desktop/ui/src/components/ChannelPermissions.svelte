<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { untrack } from "svelte";
  import { listOverwrites, request } from "../lib/api";
  import type { ChannelOverwrite, Id, OverwriteTarget } from "../lib/api";
  import { displayName } from "../lib/format";
  import { MANAGE_ROLES, grants, roleColor, rolePaint } from "../lib/permissions";
  import { nameInk } from "../lib/nameInk";
  import { overwriteChoice, withChoice } from "../lib/overwriteChoice";
  import { CHANNEL_PERMISSION_FLAGS } from "../lib/permissionFlags";
  import type { OverwriteChoice } from "../lib/overwriteChoice";
  import { app, clearError, guildPermissions, isEveryoneRole, openOverwriteEditor, run } from "../lib/store";
  import { resetOverwrite, saveOverwrite } from "../lib/guildActions";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { onclose: () => void };

  type Target = { id: Id; kind: OverwriteTarget };

  type Masks = { allow: number; deny: number };

  const CHOICES: ReadonlyArray<{ id: OverwriteChoice; label: string }> = [
    { id: "inherit", label: "Hériter" },
    { id: "allow", label: "Autoriser" },
    { id: "deny", label: "Refuser" },
  ];
  const EVERYONE_LABEL = "Tout le monde";
  const NO_MEMBER = "";

  let { onclose }: Props = $props();

  let selected = $state<Target | null>(null);
  let draft = $state<Masks>({ allow: 0, deny: 0 });
  let dirty = $state(false);
  let busy = $state(false);
  let notice = $state<string | null>(null);
  let extraMembers = $state<Id[]>([]);
  let memberToAdd = $state<string>(NO_MEMBER);
  let inherited = $state<ChannelOverwrite[]>([]);
  let syncing = $state(false);

  const editor = $derived($app.overwriteEditor);
  const overwrites = $derived(editor?.overwrites ?? []);
  const channel = $derived(
    $app.channels.find((entry) => entry.id === editor?.channelId) ?? null,
  );
  const canManage = $derived(
    grants(guildPermissions($app), MANAGE_ROLES) || channel?.temp_voice_owner_id === $app.user?.id,
  );
  const category = $derived(
    channel === null || channel.parent_id === null
      ? null
      : ($app.channels.find((entry) => entry.id === channel.parent_id) ?? null),
  );
  const loaded = $derived(editor !== null && !editor.loading);
  const synced = $derived(category !== null && loaded && overwrites.length === 0);
  const roles = $derived(
    [...$app.roles].sort(
      (left, right) => Number(isEveryoneRole(right)) - Number(isEveryoneRole(left)),
    ),
  );
  const memberIds = $derived.by((): Id[] => {
    const listed = overwrites
      .filter((entry) => entry.target_kind === "member")
      .map((entry) => entry.target_id);
    for (const id of extraMembers) {
      if (!listed.includes(id)) {
        listed.push(id);
      }
    }
    return listed;
  });
  const addable = $derived($app.members.filter((member) => !memberIds.includes(member.id)));
  const current = $derived(
    selected === null
      ? null
      : (overwrites.find((entry) => entry.target_id === selected?.id) ?? null),
  );
  const selectedLabel = $derived(selected === null ? "" : targetLabel(selected));

  function memberName(id: Id): string {
    return displayName(
      $app.members.find((member) => member.id === id),
      id,
    );
  }

  function targetLabel(target: Target): string {
    if (target.kind === "member") {
      return memberName(target.id);
    }
    const role = $app.roles.find((entry) => entry.id === target.id);
    if (role === undefined) {
      return "Rôle supprimé";
    }
    return isEveryoneRole(role) ? EVERYONE_LABEL : role.name;
  }

  function masksOf(targetId: Id): Masks {
    const known = overwrites.find((entry) => entry.target_id === targetId);
    return { allow: known?.allow ?? 0, deny: known?.deny ?? 0 };
  }

  function isCustom(targetId: Id): boolean {
    return overwrites.some((entry) => entry.target_id === targetId);
  }

  function isInherited(targetId: Id): boolean {
    return !isCustom(targetId) && inherited.some((entry) => entry.target_id === targetId);
  }

  async function sync(): Promise<void> {
    if (channel === null || busy || syncing) {
      return;
    }
    const channelId = channel.id;
    syncing = true;
    clearError();
    const applied = await run(() =>
      request<ChannelOverwrite[]>(
        "POST",
        `/channels/${encodeURIComponent(channelId)}/sync-permissions`,
        {},
      ),
    );
    syncing = false;
    if (applied !== undefined) {
      inherited = applied;
      dirty = false;
      notice = "Salon synchronisé avec sa catégorie.";
      void openOverwriteEditor(channelId);
    }
  }

  function select(target: Target): void {
    selected = target;
    draft = masksOf(target.id);
    dirty = false;
    notice = null;
  }

  function choose(bit: number, choice: OverwriteChoice): void {
    draft = withChoice(draft, bit, choice);
    dirty = true;
    notice = null;
  }

  function addMember(): void {
    if (memberToAdd === NO_MEMBER) {
      return;
    }
    const id = memberToAdd;
    memberToAdd = NO_MEMBER;
    if (!extraMembers.includes(id)) {
      extraMembers = [...extraMembers, id];
    }
    select({ id, kind: "member" });
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || selected === null || editor === null) {
      return;
    }
    busy = true;
    clearError();
    const saved = await saveOverwrite(
      editor.channelId,
      selected.id,
      selected.kind,
      draft.allow,
      draft.deny,
    );
    busy = false;
    if (saved) {
      dirty = false;
      notice = "Permissions enregistrées.";
    }
  }

  async function reset(): Promise<void> {
    if (busy || selected === null || editor === null) {
      return;
    }
    if (current === null) {
      draft = { allow: 0, deny: 0 };
      dirty = false;
      return;
    }
    busy = true;
    clearError();
    const removed = await resetOverwrite(editor.channelId, selected.id);
    busy = false;
    if (removed) {
      draft = { allow: 0, deny: 0 };
      dirty = false;
      notice = "Réglage supprimé : ce salon hérite à nouveau du serveur.";
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  $effect(() => {
    const everyone = roles.find((role) => isEveryoneRole(role));
    const ready = loaded;
    untrack(() => {
      if (selected === null && ready && everyone !== undefined) {
        select({ id: everyone.id, kind: "role" });
      }
    });
  });

  $effect(() => {
    const parentId = category?.id ?? null;
    void $app.lockedChannels;
    if (parentId === null) {
      inherited = [];
      return;
    }
    let stale = false;
    void listOverwrites(parentId)
      .then((listed) => {
        if (!stale) {
          inherited = listed;
        }
      })
      .catch(() => undefined);
    return () => {
      stale = true;
    };
  });

  $effect(() => {
    const known = current;
    untrack(() => {
      if (!dirty && selected !== null) {
        draft = { allow: known?.allow ?? 0, deny: known?.deny ?? 0 };
      }
    });
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button
    type="button"
    class="ui-backdrop"
    aria-label="Fermer les permissions du salon"
    onclick={onclose}
  ></button>
  <div
    class="ui-dialog manager"
    role="dialog"
    aria-modal="true"
    aria-labelledby="channel-permissions-title"
    data-testid="channel-permissions-panel"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="lock" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="channel-permissions-title">
        Permissions{channel ? ` — ${channel.kind === "voice" ? "salon vocal " : "#"}${channel.name}` : ""}
      </h2>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if !canManage}
      <p class="banner">
        Lecture seule : la permission « Gérer les permissions » est nécessaire pour modifier ces
        réglages.
      </p>
    {/if}
    {#if category !== null && loaded}
      <p class="banner sync" class:synced role="status" data-testid="category-sync-state">
        <Icon name={synced ? "check" : "info"} size={16} />
        <span class="sync-text">
          {#if synced}
            Synchronisé avec la catégorie <strong>{category.name}</strong> : ce salon reprend toutes
            ses permissions.
          {:else}
            Non synchronisé avec la catégorie <strong>{category.name}</strong> :
            {overwrites.length} réglage{overwrites.length > 1 ? "s" : ""} propre{overwrites.length > 1
              ? "s"
              : ""} à ce salon s'y ajoute{overwrites.length > 1 ? "nt" : ""}.
          {/if}
        </span>
        {#if !synced && canManage}
          <button
            type="button"
            class="button-quiet ui-compact"
            disabled={syncing || busy}
            data-testid="category-sync"
            onclick={() => void sync()}
          >
            Synchroniser
          </button>
        {/if}
      </p>
    {/if}
    {#if $app.error}
      <p class="banner error" role="alert">{$app.error}</p>
    {/if}

    <div class="layout">
      <nav class="targets" aria-label="Rôles et membres réglés">
        <h3>Rôles</h3>
        {#each roles as role (role.id)}
          <button
            type="button"
            class="target"
            class:active={selected?.id === role.id}
            aria-current={selected?.id === role.id ? "true" : undefined}
            onclick={() => select({ id: role.id, kind: "role" })}
          >
            <span class="swatch" style:background={$nameInk(rolePaint(role), "list", true) ?? roleColor(role.color) ?? "#949ba4"}></span>
            <span class="target-name">{isEveryoneRole(role) ? EVERYONE_LABEL : role.name}</span>
            {#if isCustom(role.id)}
              <span class="badge" title="Réglage propre à ce salon">réglé</span>
            {:else if isInherited(role.id)}
              <span class="badge" title="Réglage hérité de la catégorie">hérité</span>
            {/if}
          </button>
        {/each}

        <h3>Membres</h3>
        {#each memberIds as memberId (memberId)}
          <button
            type="button"
            class="target"
            class:active={selected?.id === memberId}
            aria-current={selected?.id === memberId ? "true" : undefined}
            onclick={() => select({ id: memberId, kind: "member" })}
          >
            <span class="swatch member"></span>
            <span class="target-name">{memberName(memberId)}</span>
            {#if isCustom(memberId)}
              <span class="badge" title="Réglage propre à ce salon">réglé</span>
            {/if}
          </button>
        {:else}
          <p class="empty">Aucun membre réglé.</p>
        {/each}
        <label class="add-member">
          Ajouter un membre
          <RcordSelect
            testid="permissions-add-member"
            bind:value={memberToAdd}
            disabled={!canManage || addable.length === 0}
            options={[
              { value: NO_MEMBER, label: "Choisir…" },
              ...addable.map((member) => ({ value: member.id as string, label: displayName(member) })),
            ]}
            onchange={addMember}
          />
        </label>
      </nav>

      {#if editor === null || editor.loading}
        <p class="placeholder">Chargement des réglages…</p>
      {:else if selected === null}
        <p class="placeholder">Sélectionnez un rôle ou un membre.</p>
      {:else}
        <form class="editor" onsubmit={save}>
          <p class="intro">
            Réglages de <strong>{selectedLabel}</strong> dans ce salon. « Hériter » reprend les
            permissions {category === null ? "du serveur" : "de la catégorie, puis du serveur"} ;
            « Refuser » l'emporte sur les rôles, et le réglage d'un membre l'emporte sur celui de
            ses rôles.
          </p>
          {#each CHANNEL_PERMISSION_FLAGS as flag (flag.key)}
            {@const value = overwriteChoice(draft.allow, draft.deny, flag.bit)}
            <fieldset class="flag" disabled={!canManage || busy}>
              <legend>{flag.label}</legend>
              <small>{flag.hint}</small>
              <div class="choices">
                {#each CHOICES as choice (choice.id)}
                  <label class={`choice ${choice.id}`} class:active={value === choice.id}>
                    <input
                      type="radio"
                      name={`overwrite-${flag.key}`}
                      value={choice.id}
                      checked={value === choice.id}
                      onchange={() => choose(flag.bit, choice.id)}
                    />
                    {choice.label}
                  </label>
                {/each}
              </div>
            </fieldset>
          {/each}

          <div class="ui-actions">
            <button class="button-primary" type="submit" disabled={!canManage || busy || !dirty}>Enregistrer</button>
            <button
              type="button"
              class="button-quiet"
              disabled={!canManage || busy || (current === null && !dirty)}
              onclick={() => void reset()}
            >
              Tout hériter
            </button>
            {#if notice}
              <span class="saved" role="status">{notice}</span>
            {/if}
          </div>
        </form>
      {/if}
    </div>
  </div>
</div>

<style>
  h3 {
    margin: 8px 0 2px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    text-transform: uppercase;
  }
  h3:first-child {
    margin-top: 0;
  }
  .banner {
    margin: 0;
    padding: 8px 18px;
    background: var(--bg-warning-soft);
    color: var(--text-warning);
    font-size: 0.8125rem;
  }
  .banner.error {
    background: var(--bg-danger-soft);
    color: var(--text-strong);
  }
  .banner.sync {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .banner.synced {
    background: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .sync-text {
    flex: 1;
    min-width: 0;
  }
  .layout {
    display: grid;
    grid-template-columns: 230px 1fr;
    min-height: 0;
    overflow: hidden;
  }
  .targets {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    overflow-y: auto;
    border-right: 1px solid var(--border-subtle);
    background: var(--bg-secondary);
  }
  .target {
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
  .target.active {
    background: var(--bg-selected);
    color: var(--text-selected);
  }
  .target-name {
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
  .swatch.member {
    border-radius: 3px;
    background: var(--accent);
  }
  .badge {
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--bg-tertiary);
    color: var(--text-muted);
    font-size: 0.625rem;
  }
  .add-member {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 8px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .placeholder,
  .empty {
    margin: 0;
    padding: 24px;
    color: var(--text-faint);
    font-size: 0.875rem;
  }
  .empty {
    padding: 4px 8px;
    font-size: 0.75rem;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px 16px 0;
    overflow-y: auto;
  }
  .intro {
    margin: 0 0 4px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .flag {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 2px 12px;
    margin: 0;
    padding: 8px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
  }
  .flag legend {
    padding: 0 6px;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  small {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .choices {
    display: flex;
    gap: 4px;
  }
  .choice {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .choice.active {
    color: var(--text-selected);
  }
  .choice.inherit.active {
    border-color: var(--border-neutral);
    background: var(--bg-selected-strong);
  }
  .choice.allow.active {
    border-color: var(--status-online);
    background: var(--bg-success-tint);
  }
  .choice.deny.active {
    border-color: var(--danger);
    background: var(--bg-danger-tint);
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
  .targets {
    gap: 2px;
    padding: 10px;
    background-color: var(--surface-sidebar);
  }
  .target {
    min-height: 2.25rem;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    font-size: 0.875rem;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .target:hover {
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .target.active {
    box-shadow: inset 2px 0 0 var(--brand);
  }
  .editor {
    gap: 8px;
    padding: 16px 18px 0;
  }
  .flag {
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .choice {
    border-radius: var(--radius-pill);
    font-weight: 600;
    cursor: pointer;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  @media (max-width: 767px) {
    .manager {
      height: 100%;
    }
    .target {
      min-height: 44px;
    }
  }
  .saved {
    color: var(--text-success);
    font-size: 0.8125rem;
    font-weight: 600;
  }
</style>
