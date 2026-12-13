<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Id, User } from "../lib/api";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import {
    addGroupRecipient,
    leaveGroup,
    removeGroupIcon,
    removeGroupRecipient,
    renameGroup,
    uploadGroupIcon,
  } from "../lib/groupDm";
  import {
    GROUP_MAX_MEMBERS,
    canRemoveRecipient,
    groupCandidates,
    groupFull,
  } from "../lib/socialView";
  import { app, dmTitle } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { dmId: Id; onclose: () => void };

  let { dmId, onclose }: Props = $props();

  const NAME_MAX = 100;

  let name = $state("");
  let busy = $state(false);
  let leaving = $state(false);
  let silent = $state(false);
  let picker = $state<HTMLInputElement | null>(null);
  let seeded = false;

  const group = $derived($app.dms.find((entry) => entry.id === dmId && entry.is_group) ?? null);
  const selfId = $derived($app.user?.id ?? null);
  const icon = $derived(avatarPicture(group?.icon_url, { motion: $motion, always: true }));
  const candidates = $derived(group === null ? [] : groupCandidates($app.relationships, group));
  const full = $derived(group !== null && groupFull(group));

  $effect(() => {
    if (group === null) {
      onclose();
    } else if (!seeded) {
      seeded = true;
      name = group.name ?? "";
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  async function guarded(task: () => Promise<unknown>): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    await task();
    busy = false;
  }

  function rename(event: SubmitEvent): void {
    event.preventDefault();
    void guarded(() => renameGroup(dmId, name));
  }

  function pickIcon(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file !== undefined) {
      void guarded(() => uploadGroupIcon(dmId, file));
    }
  }

  function leave(): void {
    if (!leaving) {
      leaving = true;
      return;
    }
    void guarded(() => leaveGroup(dmId, silent));
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet face(user: User)}
  {@const picture = avatarPicture(user.avatar_url, { motion: $motion })}
  <span class="avatar" style:background={picture === null ? accentColor(user.id) : undefined}>
    {#if picture}
      <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(displayName(user))}
    {/if}
  </span>
{/snippet}

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer la gestion du groupe" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="group-settings-title"
    data-testid="group-settings"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" class:pictured={icon !== null} aria-hidden="true">
        {#if icon}
          <img src={icon} alt="" data-testid="group-icon" />
        {:else}
          <Icon name="users" size={20} />
        {/if}
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="group-settings-title">
          {group === null ? "Groupe" : dmTitle($app, group)}
        </h2>
        <p class="ui-dialog-subtitle" data-testid="group-count">
          {group?.recipients.length ?? 0} membres sur {GROUP_MAX_MEMBERS}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    {#if group !== null}
      <div class="ui-dialog-body">
        <form class="line" onsubmit={rename}>
          <label class="ui-label" for="group-name">Nom du groupe</label>
          <div class="inline">
            <input
              id="group-name"
              class="ui-field"
              type="text"
              maxlength={NAME_MAX}
              placeholder="Sans nom : la liste des membres s'affiche"
              data-testid="group-name"
              bind:value={name}
            />
            <button
              type="submit"
              class="button-primary"
              data-testid="group-rename"
              disabled={busy || name.trim() === (group.name ?? "")}
            >
              Renommer
            </button>
          </div>
        </form>
        <div class="line">
          <p class="ui-label">Icône du groupe</p>
          <div class="inline">
            <input
              type="file"
              class="sr-only"
              accept="image/png,image/jpeg,image/gif,image/webp"
              aria-label="Choisir une icône de groupe"
              data-testid="group-icon-input"
              bind:this={picker}
              onchange={pickIcon}
            />
            <button type="button" class="button-quiet" disabled={busy} onclick={() => picker?.click()}>
              <Icon name="upload" size={15} />
              Changer l'icône
            </button>
            {#if group.icon_url}
              <button
                type="button"
                class="button-quiet"
                data-testid="group-icon-remove"
                disabled={busy}
                onclick={() => void guarded(() => removeGroupIcon(dmId))}
              >
                Retirer l'icône
              </button>
            {/if}
          </div>
        </div>
        <div class="line">
          <p class="ui-label">Membres</p>
          <ul class="people" data-testid="group-members">
            {#each group.recipients as user (user.id)}
              <li data-testid="group-member">
                {@render face(user)}
                <span class="who">
                  <strong>{displayName(user)}</strong>
                  {#if group.owner_id === user.id}
                    <span class="owner" title="Créateur du groupe">
                      <Icon name="crown" size={13} />
                      <span class="sr-only">, créateur du groupe</span>
                    </span>
                  {/if}
                </span>
                {#if canRemoveRecipient(group, selfId, user.id)}
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    data-testid="group-remove"
                    disabled={busy}
                    onclick={() => void guarded(() => removeGroupRecipient(dmId, user.id))}
                  >
                    Retirer
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        </div>
        <div class="line">
          <p class="ui-label">Ajouter des amis</p>
          {#if full}
            <p class="ui-hint" data-testid="group-full">
              Le groupe est complet : {GROUP_MAX_MEMBERS} membres au plus.
            </p>
          {:else if candidates.length === 0}
            <p class="ui-hint">Tous vos amis sont déjà dans ce groupe.</p>
          {:else}
            <ul class="people" data-testid="group-candidates">
              {#each candidates as user (user.id)}
                <li data-testid="group-candidate">
                  {@render face(user)}
                  <span class="who"><strong>{displayName(user)}</strong></span>
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    data-testid="group-add"
                    disabled={busy}
                    onclick={() => void guarded(() => addGroupRecipient(dmId, user.id))}
                  >
                    Ajouter
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>
      <footer class="ui-dialog-foot">
        {#if leaving}
          <label class="ui-choice leave-silent">
            <input type="checkbox" bind:checked={silent} disabled={busy} data-testid="group-leave-silent" />
            Partir sans prévenir le groupe
          </label>
        {/if}
        <button
          type="button"
          class="button-danger"
          data-testid="group-leave"
          disabled={busy}
          onclick={leave}
        >
          <Icon name="logout" size={15} />
          {leaving ? "Confirmer : quitter le groupe" : "Quitter le groupe"}
        </button>
      </footer>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .leave-silent {
    margin-right: auto;
  }
  .line {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .inline {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .inline .ui-field {
    flex: 1;
    width: auto;
    min-width: 160px;
  }
  .pictured {
    overflow: hidden;
    padding: 0;
  }
  .pictured img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .people {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 220px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .people li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-radius: var(--radius-md);
  }
  .people li:hover {
    background-color: var(--bg-hover);
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent, #fff);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .who {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
  }
  .who strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .owner {
    display: inline-flex;
    color: var(--text-warning);
  }
</style>
