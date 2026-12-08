<script lang="ts">
  import { untrack } from "svelte";
  import type { Channel, ChannelPatch, Id } from "../lib/api";
  import { kindLabel } from "../lib/channelView";
  import { uiIntent } from "../lib/contextMenu";
  import { app } from "../lib/store";
  import { channelSiblings, editChannel, moveChannel } from "../lib/guildActions";
  import { removeChannel } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = {
    channel: Channel;
    categories: Channel[];
    onpermissions?: (channelId: Id) => void;
    onclose: () => void;
  };

  const NO_CATEGORY = "";

  let { channel, categories, onpermissions, onclose }: Props = $props();

  let busy = $state(false);
  let confirmingDelete = $state(false);
  let draft = $state(untrack(() => ({ name: channel.name, parentId: channel.parent_id ?? NO_CATEGORY })));

  function canMove(direction: -1 | 1): boolean {
    const siblings = channelSiblings($app.channels, channel);
    const index = siblings.findIndex((entry) => entry.id === channel.id);
    const target = index + direction;
    return index >= 0 && target >= 0 && target < siblings.length;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const trimmed = draft.name.trim();
    if (busy || trimmed === "") {
      return;
    }
    const patch: ChannelPatch = {};
    if (trimmed !== channel.name) {
      patch.name = trimmed;
    }
    const wantedParent = draft.parentId === NO_CATEGORY ? null : draft.parentId;
    if (channel.kind !== "category" && wantedParent !== channel.parent_id) {
      patch.parent_id = wantedParent;
    }
    if (patch.name === undefined && patch.parent_id === undefined) {
      onclose();
      return;
    }
    busy = true;
    const saved = await editChannel(channel.id, patch);
    busy = false;
    if (saved) {
      onclose();
    }
  }

  async function move(direction: -1 | 1): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    await moveChannel(channel.id, direction);
    busy = false;
  }

  async function remove(): Promise<void> {
    if (busy) {
      return;
    }
    if (!confirmingDelete) {
      confirmingDelete = true;
      return;
    }
    busy = true;
    const removed = await removeChannel(channel.id);
    busy = false;
    confirmingDelete = false;
    if (removed) {
      onclose();
    }
  }
</script>

<form class="editor" onsubmit={(event) => void save(event)}>
  <label>
    Nom
    <input class="ui-field" type="text" bind:value={draft.name} maxlength="64" required />
  </label>
  {#if channel.kind !== "category"}
    <label>
      Catégorie
      <RcordSelect
        testid="channel-draft-parent"
        bind:value={draft.parentId}
        options={[
          { value: NO_CATEGORY, label: "Aucune" },
          ...categories.map((category) => ({ value: category.id as string, label: category.name })),
        ]}
      />
    </label>
  {/if}
  <div class="editor-actions">
    <button
      type="button"
      class="icon-button tonal"
      title="Monter"
      aria-label={`Monter ${kindLabel(channel)} ${channel.name}`}
      disabled={busy || !canMove(-1)}
      onclick={() => void move(-1)}
    >
      <Icon name="arrow-up" size={16} />
    </button>
    <button
      type="button"
      class="icon-button tonal"
      title="Descendre"
      aria-label={`Descendre ${kindLabel(channel)} ${channel.name}`}
      disabled={busy || !canMove(1)}
      onclick={() => void move(1)}
    >
      <Icon name="arrow-down" size={16} />
    </button>
    {#if channel.kind !== "category"}
      <button
        type="button"
        class="icon-button tonal"
        title={channel.kind === "voice" ? "Limite, statut et « Rejoindre pour créer »" : "Sujet, mode lent et annonces"}
        aria-label={`Réglages avancés de ${channel.name}`}
        data-testid="channel-advanced"
        onclick={() => uiIntent.set({ kind: "channel-edit", channelId: channel.id })}
      >
        <Icon name="sliders" size={16} />
      </button>
      <button
        type="button"
        class="icon-button tonal"
        title="Permissions"
        aria-label={`Permissions de ${channel.name}`}
        onclick={() => onpermissions?.(channel.id)}
      >
        <Icon name="lock" size={16} />
      </button>
    {/if}
    <button
      type="button"
      class="icon-button warn"
      title={confirmingDelete ? "Confirmer la suppression" : "Supprimer"}
      aria-label={confirmingDelete
        ? `Confirmer la suppression de ${channel.name}`
        : `Supprimer ${kindLabel(channel)} ${channel.name}`}
      disabled={busy}
      onclick={() => void remove()}
    >
      <Icon name={confirmingDelete ? "check" : "trash"} size={16} />
    </button>
    <button type="submit" class="button-primary save" disabled={busy || draft.name.trim() === ""}>
      Enregistrer
    </button>
  </div>
  {#if confirmingDelete}
    <p class="warning" role="alert">
      {channel.kind === "category"
        ? "Les salons de cette catégorie seront conservés, sans catégorie."
        : "Les messages de ce salon seront supprimés définitivement."}
      Cliquez de nouveau pour confirmer.
    </p>
  {/if}
</form>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 4px 0 8px;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
  }
  .editor label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .save {
    flex: 1;
    min-height: 2rem;
    padding: 0.375rem 0.75rem;
  }
  .warning {
    margin: 0;
    color: var(--text-warning);
    font-size: 0.75rem;
  }
  @media (max-width: 767px) {
    .save {
      min-height: 44px;
    }
  }
</style>
