<script lang="ts">
  import type { Id } from "../lib/api";
  import { AUTO_ARCHIVE_CHOICES, FORUM_TAG_MAX, tagDraftIssue } from "../lib/forumView";
  import type { ForumInfo, ForumTag } from "../lib/forumView";
  import { deleteTag, saveTag, setAutoArchive, setRequireTag } from "../lib/forum";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { channelId: Id; info: ForumInfo | null; noun: string };

  let { channelId, info, noun }: Props = $props();

  let tagName = $state("");
  let tagEmoji = $state("");
  let tagModerated = $state(false);
  let editingTag = $state<Id | null>(null);
  let issue = $state<string | null>(null);
  let requiring = $state(false);

  const tags = $derived(info?.tags ?? []);

  function editTag(tag: ForumTag | null): void {
    editingTag = tag?.id ?? null;
    tagName = tag?.name ?? "";
    tagEmoji = tag?.emoji ?? "";
    tagModerated = tag?.moderated ?? false;
    issue = null;
  }

  async function submitTag(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    issue = tagDraftIssue(tagName, tags, editingTag);
    if (issue !== null) {
      return;
    }
    if (await saveTag(channelId, editingTag, { name: tagName, emoji: tagEmoji, moderated: tagModerated })) {
      editTag(null);
    }
  }

  async function toggleRequired(event: Event): Promise<void> {
    const wanted = (event.currentTarget as HTMLInputElement).checked;
    requiring = true;
    await setRequireTag(channelId, wanted);
    requiring = false;
  }
</script>

<div class="panel ui-glass" data-testid="forum-tags-panel">
  <form class="tag-form" onsubmit={submitTag}>
    <input class="ui-field emoji" type="text" maxlength="32" placeholder="🙂" aria-label="Emoji du tag" bind:value={tagEmoji} />
    <input
      class="ui-field"
      type="text"
      maxlength={FORUM_TAG_MAX}
      placeholder="Nom du tag"
      aria-label="Nom du tag"
      data-testid="forum-tag-name"
      bind:value={tagName}
    />
    <label class="check">
      <input type="checkbox" bind:checked={tagModerated} data-testid="forum-tag-moderated" />
      Modérateurs uniquement
    </label>
    <button type="submit" class="button-primary ui-compact" data-testid="forum-tag-save">
      {editingTag === null ? "Ajouter" : "Enregistrer"}
    </button>
    {#if editingTag !== null}
      <button type="button" class="button-quiet ui-compact" onclick={() => editTag(null)}>Annuler</button>
    {/if}
  </form>
  {#if issue !== null}
    <p class="ui-alert danger" role="alert">{issue}</p>
  {/if}
  <ul class="tag-list">
    {#each tags as tag (tag.id)}
      <li>
        <span>{tag.emoji ?? ""} {tag.name}{tag.moderated ? " · modérateurs" : ""}</span>
        <button type="button" class="icon-button small" title="Modifier" aria-label={`Modifier ${tag.name}`} onclick={() => editTag(tag)}>
          <Icon name="pencil" size={14} />
        </button>
        <button type="button" class="icon-button small" title="Supprimer" aria-label={`Supprimer ${tag.name}`} onclick={() => void deleteTag(channelId, tag.id)}>
          <Icon name="trash" size={14} />
        </button>
      </li>
    {:else}
      <li class="none">Aucun tag pour le moment.</li>
    {/each}
  </ul>
  <label class="check">
    <input
      type="checkbox"
      checked={info?.require_tag === true}
      disabled={requiring || info === null}
      data-testid="forum-require-tag"
      onchange={(event) => void toggleRequired(event)}
    />
    Exiger au moins un tag sur chaque {noun}
  </label>
  <label class="ui-form-label">
    Archivage après inactivité
    <RcordSelect
      testid="forum-auto-archive"
      value={String(info?.auto_archive_secs ?? 259_200)}
      options={AUTO_ARCHIVE_CHOICES.map((choice) => ({ value: String(choice.value), label: choice.label }))}
      onchange={(value: string) => void setAutoArchive(channelId, Number(value))}
    />
  </label>
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: var(--radius-lg);
  }
  .tag-form {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .tag-form .emoji {
    width: 3.5rem;
  }
  .check {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .tag-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tag-list li {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .tag-list li span {
    flex: 1;
  }
  .none {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
</style>
