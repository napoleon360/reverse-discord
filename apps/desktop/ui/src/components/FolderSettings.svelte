<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { FOLDER_COLORS, FOLDER_NAME_MAX, dissolveFolder, editFolder, folderColor, folderLabel } from "../lib/guildFolderOps";
  import { app, updateSettings } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { folderId: number; onclose: () => void };

  let { folderId, onclose }: Props = $props();

  const folders = $derived($app.settings.ui.guild_folders ?? []);
  const folder = $derived(folders.find((entry) => entry.id === folderId) ?? null);
  const initial = untrack(() => folders.find((entry) => entry.id === folderId));
  let name = $state(initial?.name ?? "");
  let color = $state<number>(initial?.color ?? FOLDER_COLORS[0]);

  $effect(() => {
    if (folder === null) {
      onclose();
    }
  });

  function guildName(id: string): string {
    return $app.guilds.find((guild) => guild.id === id)?.name ?? "Serveur";
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  function save(event: SubmitEvent): void {
    event.preventDefault();
    updateSettings({ ui: { guild_folders: editFolder(folders, folderId, name, color) } });
    onclose();
  }

  function dissolve(): void {
    updateSettings({ ui: { guild_folders: dissolveFolder(folders, folderId) } });
    onclose();
  }

  function pickColor(event: Event): void {
    const value = Number.parseInt((event.currentTarget as HTMLInputElement).value.slice(1), 16);
    if (Number.isFinite(value)) {
      color = value;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer les paramètres du dossier" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="folder-settings-title"
    data-testid="folder-settings"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true" style:color={`#${color.toString(16).padStart(6, "0")}`}>
        <Icon name="folder" size={20} />
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="folder-settings-title">Paramètres du dossier</h2>
        <p class="ui-dialog-subtitle">{folder === null ? "" : folderLabel(folder, guildName)}</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <form onsubmit={save}>
    <div class="ui-dialog-body">
      <label class="ui-form-label">
        Nom du dossier
        <input
          class="ui-field"
          type="text"
          bind:value={name}
          maxlength={FOLDER_NAME_MAX}
          placeholder={folder === null ? "" : folderLabel({ ...folder, name: undefined }, guildName)}
          data-testid="folder-name"
        />
      </label>
      <fieldset class="colors">
        <legend class="ui-form-label">Couleur</legend>
        {#each FOLDER_COLORS as swatch (swatch)}
          <button
            type="button"
            class="swatch"
            class:chosen={swatch === color}
            style:background-color={folderColor({ id: 0, color: swatch, guild_ids: [] })}
            aria-label={`Couleur ${swatch.toString(16)}`}
            aria-pressed={swatch === color}
            data-testid="folder-color"
            onclick={() => (color = swatch)}
          ></button>
        {/each}
        <input
          class="custom"
          type="color"
          aria-label="Couleur personnalisée"
          value={`#${color.toString(16).padStart(6, "0")}`}
          oninput={pickColor}
        />
      </fieldset>
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-danger" data-testid="folder-dissolve" onclick={dissolve}>
        Dissoudre le dossier
      </button>
      <button type="submit" class="button-primary" data-testid="folder-save">Enregistrer</button>
    </footer>
    </form>
  </div>
</div>

<style>
  .panel {
    width: min(440px, 100%);
  }
  .colors {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    margin: 12px 0 0;
    padding: 0;
    border: 0;
  }
  .colors legend {
    width: 100%;
    margin-bottom: 6px;
  }
  .swatch {
    width: 28px;
    height: 28px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    cursor: pointer;
  }
  .swatch.chosen {
    border-color: var(--text-normal);
    box-shadow: 0 0 0 2px var(--surface-raised);
  }
  .custom {
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }
</style>
