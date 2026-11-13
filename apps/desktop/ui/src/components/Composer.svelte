<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { ATTACHMENTS_PER_MESSAGE } from "../lib/api";
  import type { Id, UploadTarget } from "../lib/api";
  import { formatBytes } from "../lib/format";
  import { EMPTY_DIRECTORY, mentionQuery } from "../lib/markdown";
  import type { MentionDirectory, MentionQuery } from "../lib/markdown";
  import { discardUpload, startUpload } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = {
    placeholder: string;
    disabled?: boolean;
    label?: string;
    directory?: MentionDirectory;
    uploadTarget?: UploadTarget | null;
    canAttach?: boolean;
    onsend: (content: string, attachmentIds: Id[]) => Promise<boolean>;
    ontyping?: () => void;
    onedit?: () => boolean;
  };

  type PendingUpload = {
    key: number;
    name: string;
    size: number;
    preview: string | null;
    progress: number;
    status: "uploading" | "done" | "error";
    error: string | null;
    attachmentId: Id | null;
  };

  type Suggestion = {
    key: string;
    kind: "user" | "role" | "everyone" | "channel";
    label: string;
    detail: string | null;
    color: string | null;
    insert: string;
  };

  const TYPING_INTERVAL_MS = 8000;
  const SUGGESTION_LIMIT = 8;
  const BROADCASTS: ReadonlyArray<{ name: string; detail: string }> = [
    { name: "everyone", detail: "Notifier tous les membres du salon" },
    { name: "here", detail: "Notifier les membres connectés" },
  ];

  let {
    placeholder,
    disabled = false,
    label = "Message",
    directory = EMPTY_DIRECTORY,
    uploadTarget = null,
    canAttach = false,
    onsend,
    ontyping,
    onedit,
  }: Props = $props();

  let content = $state("");
  let sending = $state(false);
  let dragging = $state(false);
  let notice = $state<string | null>(null);
  let uploads = $state<PendingUpload[]>([]);
  let query = $state<MentionQuery | null>(null);
  let selected = $state(0);
  let field = $state<HTMLTextAreaElement | undefined>(undefined);
  let picker = $state<HTMLInputElement | undefined>(undefined);
  let nextKey = 1;
  let lastTyping = 0;
  const aborts = new Map<number, () => void>();

  const rows = $derived(Math.min(Math.max(content.split("\n").length, 1), 8));
  const targetKey = $derived(
    uploadTarget === null
      ? ""
      : "channelId" in uploadTarget
        ? `channel:${uploadTarget.channelId}`
        : `dm:${uploadTarget.dmId}`,
  );
  const attachable = $derived(canAttach && !disabled && uploadTarget !== null);
  const uploading = $derived(uploads.some((upload) => upload.status === "uploading"));
  const ready = $derived(uploads.filter((upload) => upload.status === "done"));
  const sendable = $derived(
    !disabled && !sending && !uploading && (content.trim() !== "" || ready.length > 0),
  );
  const suggestions = $derived.by((): Suggestion[] => {
    if (query === null) {
      return [];
    }
    const needle = query.query.toLowerCase();
    const ranked: Array<{ rank: number; suggestion: Suggestion }> = [];
    const rank = (name: string): number => (name.toLowerCase().startsWith(needle) ? 0 : 1);
    if (query.trigger === "#") {
      for (const channel of directory.channels) {
        if (channel.name.toLowerCase().includes(needle)) {
          ranked.push({
            rank: rank(channel.name),
            suggestion: {
              key: `channel:${channel.id}`,
              kind: "channel",
              label: `#${channel.name}`,
              detail: null,
              color: null,
              insert: `#${channel.name} `,
            },
          });
        }
      }
    } else {
      if (directory.everyone) {
        for (const broadcast of BROADCASTS) {
          if (broadcast.name.startsWith(needle)) {
            ranked.push({
              rank: 0,
              suggestion: {
                key: `everyone:${broadcast.name}`,
                kind: "everyone",
                label: `@${broadcast.name}`,
                detail: broadcast.detail,
                color: null,
                insert: `@${broadcast.name} `,
              },
            });
          }
        }
      }
      for (const role of directory.roles) {
        if (role.name.toLowerCase().includes(needle)) {
          ranked.push({
            rank: rank(role.name),
            suggestion: {
              key: `role:${role.id}`,
              kind: "role",
              label: `@${role.name}`,
              detail: "Rôle",
              color: role.color,
              insert: `@${role.name} `,
            },
          });
        }
      }
      for (const user of directory.users) {
        const named = user.username.toLowerCase().includes(needle);
        if (named || user.label.toLowerCase().includes(needle)) {
          ranked.push({
            rank: Math.min(rank(user.username), rank(user.label)),
            suggestion: {
              key: `user:${user.id}`,
              kind: "user",
              label: user.label,
              detail: `@${user.username}`,
              color: null,
              insert: `@${user.username} `,
            },
          });
        }
      }
    }
    return ranked
      .sort((left, right) => left.rank - right.rank)
      .slice(0, SUGGESTION_LIMIT)
      .map((entry) => entry.suggestion);
  });
  const activeIndex = $derived(Math.min(selected, Math.max(suggestions.length - 1, 0)));

  function releasePreview(upload: PendingUpload): void {
    if (upload.preview !== null) {
      URL.revokeObjectURL(upload.preview);
    }
  }

  function clearUploads(discard: boolean): void {
    for (const upload of uploads) {
      aborts.get(upload.key)?.();
      if (discard && upload.attachmentId !== null) {
        discardUpload(upload.attachmentId);
      }
      releasePreview(upload);
    }
    aborts.clear();
    uploads = [];
  }

  function removeUpload(key: number): void {
    const upload = uploads.find((entry) => entry.key === key);
    if (upload === undefined) {
      return;
    }
    aborts.get(key)?.();
    aborts.delete(key);
    if (upload.attachmentId !== null) {
      discardUpload(upload.attachmentId);
    }
    releasePreview(upload);
    uploads = uploads.filter((entry) => entry.key !== key);
    notice = null;
  }

  function addFiles(files: File[]): void {
    if (!attachable || uploadTarget === null || files.length === 0) {
      return;
    }
    notice = null;
    for (const file of files) {
      if (uploads.length >= ATTACHMENTS_PER_MESSAGE) {
        notice = `Un message ne peut pas porter plus de ${ATTACHMENTS_PER_MESSAGE} fichiers.`;
        break;
      }
      const key = nextKey;
      nextKey += 1;
      uploads.push({
        key,
        name: file.name === "" ? "fichier" : file.name,
        size: file.size,
        preview: file.type.startsWith("image/") ? URL.createObjectURL(file) : null,
        progress: 0,
        status: "uploading",
        error: null,
        attachmentId: null,
      });
      const task = startUpload(uploadTarget, file, (fraction) => {
        const pending = uploads.find((entry) => entry.key === key);
        if (pending !== undefined) {
          pending.progress = fraction;
        }
      });
      aborts.set(key, task.abort);
      void task.done.then((outcome) => {
        aborts.delete(key);
        const pending = uploads.find((entry) => entry.key === key);
        if (pending === undefined) {
          if (outcome.attachment !== null) {
            discardUpload(outcome.attachment.id);
          }
          return;
        }
        if (outcome.attachment !== null) {
          pending.status = "done";
          pending.progress = 1;
          pending.attachmentId = outcome.attachment.id;
        } else {
          pending.status = "error";
          pending.error = outcome.error ?? "Envoi impossible";
        }
      });
    }
  }

  function refreshQuery(): void {
    if (field === undefined) {
      query = null;
      return;
    }
    const next = mentionQuery(content, field.selectionStart ?? content.length);
    if (next?.start !== query?.start || next?.query !== query?.query) {
      selected = 0;
    }
    query = next;
  }

  async function choose(suggestion: Suggestion): Promise<void> {
    if (query === null || field === undefined) {
      return;
    }
    const caret = field.selectionStart ?? content.length;
    const position = query.start + suggestion.insert.length;
    content = `${content.slice(0, query.start)}${suggestion.insert}${content.slice(caret)}`;
    query = null;
    await tick();
    field.focus();
    field.setSelectionRange(position, position);
  }

  async function send(): Promise<void> {
    if (!sendable) {
      return;
    }
    sending = true;
    const attachmentIds = ready.flatMap((upload) =>
      upload.attachmentId === null ? [] : [upload.attachmentId],
    );
    const sent = await onsend(content, attachmentIds);
    sending = false;
    if (sent) {
      content = "";
      query = null;
      notice = null;
      lastTyping = 0;
      clearUploads(false);
    }
    field?.focus();
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void send();
  }

  function onInput(): void {
    refreshQuery();
    const now = Date.now();
    if (content.trim() !== "" && now - lastTyping >= TYPING_INTERVAL_MS) {
      lastTyping = now;
      ontyping?.();
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (suggestions.length > 0) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : -1;
        selected = (activeIndex + step + suggestions.length) % suggestions.length;
        return;
      }
      if ((event.key === "Enter" || event.key === "Tab") && !event.isComposing) {
        event.preventDefault();
        void choose(suggestions[activeIndex]);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        query = null;
        return;
      }
    }
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void send();
      return;
    }
    const plain = !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey;
    if (
      event.key === "ArrowUp" &&
      plain &&
      !event.isComposing &&
      content === "" &&
      uploads.length === 0 &&
      onedit?.() === true
    ) {
      event.preventDefault();
    }
  }

  function onPaste(event: ClipboardEvent): void {
    const files = Array.from(event.clipboardData?.files ?? []);
    if (files.length > 0 && attachable) {
      event.preventDefault();
      addFiles(files);
    }
  }

  function carriesFiles(event: DragEvent): boolean {
    return Array.from(event.dataTransfer?.types ?? []).includes("Files");
  }

  function onDragOver(event: DragEvent): void {
    if (attachable && carriesFiles(event)) {
      event.preventDefault();
      dragging = true;
    }
  }

  function onDragLeave(event: DragEvent): void {
    const form = event.currentTarget as HTMLElement;
    if (!(event.relatedTarget instanceof Node) || !form.contains(event.relatedTarget)) {
      dragging = false;
    }
  }

  function onDrop(event: DragEvent): void {
    if (!carriesFiles(event)) {
      return;
    }
    event.preventDefault();
    dragging = false;
    addFiles(Array.from(event.dataTransfer?.files ?? []));
  }

  function onPick(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    addFiles(Array.from(input.files ?? []));
    input.value = "";
  }

  $effect(() => {
    const key = targetKey;
    return () => {
      if (key !== "") {
        clearUploads(true);
      }
    };
  });

  onDestroy(() => clearUploads(true));
</script>

<form
  class="composer"
  class:dragging
  onsubmit={onSubmit}
  ondragenter={onDragOver}
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={onDrop}
>
  {#if dragging}
    <p class="drop-hint" aria-hidden="true">Déposez les fichiers pour les joindre au message</p>
  {/if}

  {#if uploads.length > 0}
    <ul class="uploads" aria-label="Pièces jointes à envoyer">
      {#each uploads as upload (upload.key)}
        <li class="upload" class:failed={upload.status === "error"}>
          {#if upload.preview}
            <img src={upload.preview} alt={`Aperçu de ${upload.name}`} />
          {:else}
            <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
          {/if}
          <span class="upload-text">
            <span class="upload-name">{upload.name}</span>
            <span class="upload-meta">
              {#if upload.status === "error"}
                {upload.error}
              {:else if upload.status === "uploading"}
                Envoi… {Math.round(upload.progress * 100)} %
              {:else}
                {formatBytes(upload.size)} · prêt
              {/if}
            </span>
            {#if upload.status === "uploading"}
              <progress
                max="1"
                value={upload.progress}
                aria-label={`Progression de l'envoi de ${upload.name}`}
              ></progress>
            {/if}
          </span>
          <button
            type="button"
            class="icon-button remove"
            title="Retirer"
            aria-label={`Retirer ${upload.name}`}
            onclick={() => removeUpload(upload.key)}
          >
            <Icon name="close" size={14} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if notice}
    <p class="notice" role="alert">{notice}</p>
  {/if}

  <div class="row">
    {#if suggestions.length > 0}
      <ul class="suggestions" role="listbox" aria-label="Suggestions de mention">
        {#each suggestions as suggestion, index (suggestion.key)}
          <li role="presentation">
            <button
              type="button"
              role="option"
              class="suggestion"
              class:active={index === activeIndex}
              aria-selected={index === activeIndex}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => void choose(suggestion)}
            >
              <span class="suggestion-label" style:color={suggestion.color ?? undefined}>
                {suggestion.label}
              </span>
              {#if suggestion.detail}
                <span class="suggestion-detail">{suggestion.detail}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <input
      bind:this={picker}
      type="file"
      class="picker"
      multiple
      tabindex="-1"
      aria-hidden="true"
      onchange={onPick}
    />
    <button
      type="button"
      class="icon-button attach"
      title="Joindre un fichier"
      aria-label="Joindre un fichier"
      disabled={!attachable || uploads.length >= ATTACHMENTS_PER_MESSAGE}
      onclick={() => picker?.click()}
    >
      <Icon name="paperclip" size={20} />
    </button>
    <textarea
      bind:this={field}
      bind:value={content}
      {rows}
      maxlength="4000"
      {disabled}
      aria-label={label}
      {placeholder}
      oninput={onInput}
      onkeydown={onKey}
      onkeyup={refreshQuery}
      onclick={refreshQuery}
      onblur={() => (query = null)}
      onpaste={onPaste}
    ></textarea>
    <button type="submit" class="send" title="Envoyer" disabled={!sendable}>
      <Icon name="send" size={18} />
      <span class="sr-only">Envoyer</span>
    </button>
  </div>
</form>

<style>
  .composer {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 16px 16px;
  }
  .composer.dragging .row {
    border-style: dashed;
    border-color: var(--brand);
  }
  .drop-hint {
    margin: 0;
    padding: 10px;
    border: 1px dashed var(--brand);
    border-radius: var(--radius-lg);
    background-color: var(--bg-accent-faint);
    color: var(--text-mention);
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: center;
  }
  .row {
    position: relative;
    display: flex;
    align-items: flex-end;
    gap: 4px;
    padding: 5px 6px;
    border: 1px solid var(--border-muted);
    border-radius: 12px;
    background-color: var(--bg-input);
    box-shadow: var(--shadow-md);
    transition:
      border-color var(--transition),
      box-shadow var(--transition);
  }
  .row:hover {
    border-color: var(--border-strong);
  }
  .row:focus-within {
    border-color: var(--brand);
    box-shadow:
      0 0 0 3px var(--glow-brand),
      var(--shadow-md);
  }
  .row:has(textarea:disabled) {
    border-color: var(--border-subtle);
    background-color: var(--bg-secondary);
    box-shadow: none;
  }
  textarea {
    flex: 1;
    align-self: center;
    min-width: 0;
    padding: 8px 6px;
    border: 0;
    outline: none;
    background-color: transparent;
    color: var(--text-strong);
    font: inherit;
    font-size: 0.9375rem;
    line-height: 1.4;
    resize: none;
  }
  textarea:disabled {
    cursor: not-allowed;
  }
  .attach {
    width: 2.25rem;
    height: 2.25rem;
    border-radius: 9px;
  }
  .send {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    padding: 0;
    border: 0;
    border-radius: 9px;
    background-color: var(--accent);
    background-image: var(--accent-gradient);
    color: var(--text-on-accent);
    cursor: pointer;
    transition:
      background-color var(--transition),
      box-shadow var(--transition),
      transform var(--transition);
  }
  .send:hover:not(:disabled) {
    box-shadow: 0 0 0 3px var(--glow-brand);
  }
  .send:active:not(:disabled) {
    transform: scale(0.94);
  }
  .send:disabled {
    background-color: var(--bg-selected);
    background-image: none;
    color: var(--text-faint);
    cursor: default;
  }
  .picker {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .uploads {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    background-color: var(--bg-secondary);
    list-style: none;
  }
  .upload {
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    width: min(280px, 100%);
    padding: 6px;
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    background-color: var(--bg-primary);
  }
  .upload.failed {
    border-color: var(--danger-line);
  }
  .upload img,
  .file-icon {
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: var(--radius-md);
  }
  .upload img {
    object-fit: cover;
  }
  .file-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .upload-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .upload-name {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .upload-meta {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .upload.failed .upload-meta {
    color: var(--text-danger);
  }
  progress {
    width: 100%;
    height: 4px;
    accent-color: var(--brand);
  }
  .remove {
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 50%;
  }
  .notice {
    margin: 0;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    background-color: var(--bg-warning-soft);
    color: var(--text-warning);
    font-size: 0.75rem;
  }
  .suggestions {
    position: absolute;
    right: 0;
    bottom: calc(100% + 8px);
    left: 0;
    z-index: 4;
    max-height: 260px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid var(--border-muted);
    border-radius: 12px;
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
    list-style: none;
  }
  .suggestion {
    display: flex;
    align-items: baseline;
    gap: 8px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .suggestion.active,
  .suggestion:hover {
    background-color: var(--bg-selected);
    color: var(--text-selected);
  }
  .suggestion.active .suggestion-detail,
  .suggestion:hover .suggestion-detail {
    color: var(--text-muted);
  }
  .suggestion-label {
    font-weight: 600;
  }
  .suggestion-detail {
    overflow: hidden;
    color: var(--text-faint);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @media (max-width: 767px) {
    .composer {
      padding: 0 8px 8px;
    }
    .row {
      padding: 2px;
    }
    .attach,
    .send,
    .remove {
      width: 44px;
      height: 44px;
    }
  }
</style>
