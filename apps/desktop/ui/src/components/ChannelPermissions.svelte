<script lang="ts">
  import { untrack } from "svelte";
  import type { Id, OverwriteTarget } from "../lib/api";
  import { displayName } from "../lib/format";
  import {
    CHANNEL_PERMISSION_FLAGS,
    MANAGE_CHANNELS,
    grants,
    overwriteChoice,
    roleColor,
    withChoice,
  } from "../lib/permissions";
  import type { OverwriteChoice } from "../lib/permissions";
  import {
    app,
    clearError,
    guildPermissions,
    isEveryoneRole,
    resetOverwrite,
    saveOverwrite,
  } from "../lib/store";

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

  const editor = $derived($app.overwriteEditor);
  const overwrites = $derived(editor?.overwrites ?? []);
  const channel = $derived(
    $app.channels.find((entry) => entry.id === editor?.channelId) ?? null,
  );
  const canManage = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));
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
    const loaded = editor !== null && !editor.loading;
    untrack(() => {
      if (selected === null && loaded && everyone !== undefined) {
        select({ id: everyone.id, kind: "role" });
      }
    });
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

<div class="overlay">
  <button
    type="button"
    class="backdrop"
    aria-label="Fermer les permissions du salon"
    onclick={onclose}
  ></button>
  <div class="manager" role="dialog" aria-modal="true" aria-labelledby="channel-permissions-title">
    <header>
      <h2 id="channel-permissions-title">
        Permissions{channel ? ` — ${channel.kind === "voice" ? "🔊" : "#"} ${channel.name}` : ""}
      </h2>
      <button type="button" class="ghost" onclick={onclose}>Fermer</button>
    </header>

    {#if !canManage}
      <p class="banner">
        Lecture seule : la permission « Gérer les salons » est nécessaire pour modifier ces
        réglages.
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
            <span class="swatch" style:background={roleColor(role.color) ?? "#949ba4"}></span>
            <span class="target-name">{isEveryoneRole(role) ? EVERYONE_LABEL : role.name}</span>
            {#if isCustom(role.id)}
              <span class="badge" title="Réglage propre à ce salon">réglé</span>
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
          <select
            bind:value={memberToAdd}
            disabled={!canManage || addable.length === 0}
            onchange={addMember}
          >
            <option value={NO_MEMBER}>Choisir…</option>
            {#each addable as member (member.id)}
              <option value={member.id}>{displayName(member)}</option>
            {/each}
          </select>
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
            permissions du serveur ; « Refuser » l'emporte sur les rôles, et le réglage d'un membre
            l'emporte sur celui de ses rôles.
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

          <div class="actions">
            <button type="submit" disabled={!canManage || busy || !dirty}>Enregistrer</button>
            <button
              type="button"
              class="secondary"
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
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid #1e1f22;
  }
  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 17px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h3 {
    margin: 8px 0 2px;
    color: #949ba4;
    font-size: 11px;
    text-transform: uppercase;
  }
  h3:first-child {
    margin-top: 0;
  }
  .banner {
    margin: 0;
    padding: 8px 18px;
    background: #4a3f1c;
    color: #fbe2a4;
    font-size: 13px;
  }
  .banner.error {
    background: #5c2b2e;
    color: #f2f3f5;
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
    border-right: 1px solid #1e1f22;
    background: #2b2d31;
  }
  .target {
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
  .target.active {
    background: #404249;
    color: #fff;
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
    background: #5865f2;
  }
  .badge {
    padding: 1px 6px;
    border-radius: 8px;
    background: #1e1f22;
    color: #b5bac1;
    font-size: 10px;
  }
  .add-member {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 8px;
    color: #b5bac1;
    font-size: 12px;
  }
  select {
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: #1e1f22;
    color: #f2f3f5;
  }
  .placeholder,
  .empty {
    margin: 0;
    padding: 24px;
    color: #949ba4;
    font-size: 14px;
  }
  .empty {
    padding: 4px 8px;
    font-size: 12px;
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
    color: #b5bac1;
    font-size: 13px;
  }
  .flag {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 2px 12px;
    margin: 0;
    padding: 8px 12px;
    border: 1px solid #1e1f22;
    border-radius: 8px;
  }
  .flag legend {
    padding: 0 6px;
    color: #f2f3f5;
    font-size: 13px;
    font-weight: 600;
  }
  small {
    color: #949ba4;
    font-size: 11px;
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
    border: 1px solid #1e1f22;
    border-radius: 6px;
    background: #2b2d31;
    color: #b5bac1;
    font-size: 12px;
    cursor: pointer;
  }
  .choice.active {
    color: #fff;
  }
  .choice.inherit.active {
    border-color: #80848e;
    background: #4e5058;
  }
  .choice.allow.active {
    border-color: #23a559;
    background: rgba(35, 165, 89, 0.25);
  }
  .choice.deny.active {
    border-color: #da373c;
    background: rgba(218, 55, 60, 0.25);
  }
  .actions {
    position: sticky;
    bottom: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 0 16px;
    background: #313338;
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
  .ghost,
  .actions button.secondary {
    background: #4e5058;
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
