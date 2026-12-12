<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { ChannelKind, Id } from "../lib/api";
  import type { IconName } from "../lib/icons";
  import { app, sortChannels } from "../lib/store";
  import { addChannel } from "../lib/guildActions";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { parentId: Id | null; initialKind?: ChannelKind; onclose: () => void };

  type KindChoice = { id: ChannelKind; label: string; hint: string; icon: IconName };

  const NO_CATEGORY = "";
  const KINDS: readonly KindChoice[] = [
    { id: "text", label: "Textuel", hint: "Messages, fichiers et réactions", icon: "hash" },
    { id: "voice", label: "Vocal", hint: "Voix, caméra et partage d'écran", icon: "volume" },
    { id: "forum", label: "Forum", hint: "Posts avec titre, tags et réponses", icon: "forum" },
    { id: "media", label: "Médias", hint: "Galerie de photos et vidéos commentables", icon: "image" },
    { id: "stage", label: "Conférence", hint: "Scène d'orateurs et public qui lève la main", icon: "radio" },
    { id: "category", label: "Catégorie", hint: "Regroupe plusieurs salons", icon: "folder" },
  ];

  let { parentId, initialKind = "text", onclose }: Props = $props();

  let name = $state("");
  let kind = $state<ChannelKind>(untrack(() => initialKind));
  let chosenParent = $state<string>(untrack(() => parentId) ?? NO_CATEGORY);
  let busy = $state(false);
  let nameInput = $state<HTMLInputElement | null>(null);

  const categories = $derived(
    sortChannels($app.channels.filter((channel) => channel.kind === "category")),
  );
  const guildName = $derived(
    $app.guilds.find((entry) => entry.id === $app.activeGuildId)?.name ?? "ce serveur",
  );

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const channelName = name.trim();
    if (channelName === "" || busy) {
      return;
    }
    const parent = kind === "category" || chosenParent === NO_CATEGORY ? null : chosenParent;
    busy = true;
    const created = await addChannel(channelName, kind, parent);
    busy = false;
    if (created) {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="overlay">
  <button
    type="button"
    class="backdrop"
    tabindex="-1"
    aria-label="Fermer la création de salon"
    onclick={onclose}
  ></button>
  <div
    class="panel ui-glass"
    role="dialog"
    aria-modal="true"
    aria-labelledby="channel-create-title"
    data-testid="channel-create-dialog"
    use:focusTrap={{ initial: () => nameInput }}
  >
    <header>
      <div class="titles">
        <h2 id="channel-create-title">Nouveau salon</h2>
        <p class="subtitle">dans {guildName}</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    <form onsubmit={create}>
      <fieldset class="kinds">
        <legend>Type</legend>
        {#each KINDS as choice (choice.id)}
          <label class="kind" class:chosen={kind === choice.id}>
            <input type="radio" name="channel-kind" value={choice.id} bind:group={kind} />
            <span class="kind-icon" aria-hidden="true"><Icon name={choice.icon} size={18} /></span>
            <span class="kind-text">
              <span class="kind-label">{choice.label}</span>
              <span class="kind-hint">{choice.hint}</span>
            </span>
          </label>
        {/each}
      </fieldset>

      <label class="entry">
        Nom
        <input
          class="ui-field"
          type="text"
          bind:value={name}
          bind:this={nameInput}
          placeholder={kind === "category" ? "Nom de la catégorie" : "nom-du-salon"}
          maxlength="64"
          autocomplete="off"
          required
        />
      </label>

      {#if kind !== "category" && categories.length > 0}
        <label class="entry">
          Catégorie
          <RcordSelect
            testid="channel-create-parent"
            bind:value={chosenParent}
            options={[
              { value: NO_CATEGORY, label: "Aucune" },
              ...categories.map((category) => ({ value: category.id as string, label: category.name })),
            ]}
          />
        </label>
      {/if}

      <footer>
        <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
        <button type="submit" class="button-primary" disabled={busy || name.trim() === ""}>
          {kind === "category" ? "Créer la catégorie" : "Créer le salon"}
        </button>
      </footer>
    </form>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: var(--z-modal);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background-color: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    padding: 18px;
    overflow-y: auto;
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    box-sizing: border-box;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }
  .titles {
    min-width: 0;
  }
  h2 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.125rem;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .subtitle {
    margin: 2px 0 0;
    overflow: hidden;
    color: var(--text-faint);
    font-size: 0.8125rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kinds {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend,
  .entry {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  legend {
    margin-bottom: 6px;
    padding: 0;
  }
  .kind {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    cursor: pointer;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  .kind:hover {
    border-color: var(--border-strong);
  }
  .kind.chosen {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .kind input {
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }
  .kind-icon {
    display: flex;
    flex: none;
    color: var(--text-muted);
  }
  .kind.chosen .kind-icon {
    color: var(--text-strong);
  }
  .kind-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .kind-label {
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .kind-hint {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .entry {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 2px;
  }
  @media (max-width: 767px) {
    .panel {
      padding: 14px;
    }
  }
</style>
