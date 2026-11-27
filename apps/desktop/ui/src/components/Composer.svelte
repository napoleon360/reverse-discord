<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { ATTACHMENTS_PER_MESSAGE, MESSAGE_MAX_CHARS, emojiUrl, setUploadSpoiler } from "../lib/api";
  import type { Id, PollDraft, SendOptions, UploadTarget, VoiceNote } from "../lib/api";
  import { dismissable } from "../lib/dismiss";
  import { EPHEMERAL_CHOICES } from "../lib/signature";
  import { loadDraft, saveDraft } from "../lib/drafts";
  import { customToken, emojiQuery, findCustom, searchCustom, usableEmojis } from "../lib/emoji";
  import type { EmojiQuery } from "../lib/emoji";
  import type { StandardEmoji } from "../lib/emojiCatalog";
  import { formatBytes } from "../lib/format";
  import { EMPTY_DIRECTORY, mentionQuery, tokenizeEmojis, tokenizeMentions } from "../lib/markdown";
  import type { MentionDirectory, MentionQuery } from "../lib/markdown";
  import { app, discardUpload, startUpload } from "../lib/store";
  import { formatTimestamp, readTimestampToken } from "../lib/timestamps";
  import { localeTag } from "../lib/format";
  import { display } from "../lib/displayPrefs";
  import type { RecordedNote } from "../lib/voiceRecorder";
  import Icon from "./Icon.svelte";

  type Props = {
    placeholder: string;
    disabled?: boolean;
    label?: string;
    directory?: MentionDirectory;
    uploadTarget?: UploadTarget | null;
    canAttach?: boolean;
    onsend: (content: string, attachmentIds: Id[], options?: SendOptions) => Promise<boolean>;
    onpoll?: (draft: PollDraft) => Promise<boolean>;
    ontyping?: () => void;
    onedit?: () => boolean;
    draftKey?: string;
    ephemeral?: boolean;
    commandGuild?: Id | null;
    commandChannel?: Id | null;
    companion?: boolean;
  };

  type SlashKit = typeof import("../lib/slashCommands");
  type EchoKit = typeof import("../lib/echoRun");

  type PendingUpload = {
    key: number;
    file: File;
    name: string;
    size: number;
    preview: string | null;
    progress: number;
    status: "uploading" | "done" | "error";
    error: string | null;
    attachmentId: Id | null;
    spoiler: boolean;
    serverSpoiler: boolean;
  };

  type Suggestion = {
    key: string;
    kind: "user" | "role" | "everyone" | "channel" | "emoji";
    label: string;
    detail: string | null;
    color: string | null;
    image: string | null;
    glyph: string | null;
    insert: string;
  };

  type Catalog = typeof import("../lib/emojiCatalog");

  const TYPING_INTERVAL_MS = 8000;
  const SUGGESTION_LIMIT = 8;
  const DRAFT_SAVE_MS = 400;
  const COUNTER_FROM = 3000;
  const COUNTER_WARNING = 3800;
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
    onpoll,
    ontyping,
    onedit,
    draftKey,
    ephemeral = true,
    commandGuild = null,
    commandChannel = null,
    companion = true,
  }: Props = $props();

  let slash = $state<SlashKit | null>(null);
  let echo = $state<EchoKit | null>(null);
  let slashMenu = $state<{ handleKey: (event: KeyboardEvent) => boolean } | null>(null);

  let pollOpen = $state(false);
  let silent = $state(false);
  let ttlSecs = $state<number | null>(null);
  let ttlMenu = $state(false);
  let ttlToggle = $state<HTMLButtonElement | null>(null);
  const ttlChoice = $derived(EPHEMERAL_CHOICES.find((choice) => choice.secs === ttlSecs) ?? null);
  let content = $state("");
  let sending = $state(false);
  let dragging = $state(false);
  let notice = $state<string | null>(null);
  let uploads = $state<PendingUpload[]>([]);
  let query = $state<MentionQuery | null>(null);
  let emojiSearch = $state<EmojiQuery | null>(null);
  let selected = $state(0);
  let field = $state<HTMLTextAreaElement | undefined>(undefined);
  let picker = $state<HTMLInputElement | undefined>(undefined);
  let catalog = $state<Catalog | null>(null);
  let pickerOpen = $state(false);
  let recording = $state(false);
  let annotating = $state<{ key: number | null; file: File | null } | null>(null);
  let voiceBusy = $state(false);
  let nextKey = 1;
  let lastTyping = 0;
  let draftTimer: ReturnType<typeof setTimeout> | null = null;
  const aborts = new Map<number, () => void>();

  const rows = $derived(Math.min(Math.max(content.split("\n").length, 1), 8));
  const targetKey = $derived(
    uploadTarget === null
      ? ""
      : "channelId" in uploadTarget
        ? `channel:${uploadTarget.channelId}`
        : `dm:${uploadTarget.dmId}`,
  );
  const storageKey = $derived(draftKey ?? targetKey);
  const owner = $derived($app.user?.id ?? null);
  const emojiGroups = $derived(usableEmojis($app.emojis, $app.guilds, $app.activeGuildId));
  const attachable = $derived(canAttach && !disabled && uploadTarget !== null);
  const uploading = $derived(uploads.some((upload) => upload.status === "uploading"));
  const ready = $derived(uploads.filter((upload) => upload.status === "done"));
  const outgoing = $derived(tokenizeMentions(prepared(content), directory));
  const length = $derived(Array.from(outgoing.trim()).length);
  const overLimit = $derived(length > MESSAGE_MAX_CHARS);
  const stampPreview = $derived.by((): string[] => {
    if (!content.includes("<t:")) {
      return [];
    }
    const options = { locale: localeTag($display.locale), hour12: $display.chat.clock === "12h" };
    return (content.match(/<t:-?\d{1,13}(?::[tTdDfFR])?>/g) ?? [])
      .slice(0, 3)
      .flatMap((token) => {
        const stamp = readTimestampToken(token);
        return stamp === null ? [] : [formatTimestamp(stamp.seconds, stamp.style, Date.now(), options)];
      });
  });
  const sendable = $derived(
    !disabled &&
      !sending &&
      !uploading &&
      !overLimit &&
      !recording &&
      (content.trim() !== "" || ready.length > 0),
  );
  const suggestions = $derived.by((): Suggestion[] => {
    if (query === null) {
      return emojiSearch === null ? [] : emojiSuggestions(emojiSearch.query);
    }
    const needle = query.query.toLowerCase();
    const ranked: Array<{ rank: number; suggestion: Suggestion }> = [];
    const rank = (name: string): number => (name.toLowerCase().startsWith(needle) ? 0 : 1);
    const entry = (
      key: string,
      kind: Suggestion["kind"],
      text: string,
      detail: string | null,
      color: string | null,
      insert: string,
    ): Suggestion => ({ key, kind, label: text, detail, color, image: null, glyph: null, insert });
    if (query.trigger === "#") {
      for (const channel of directory.channels) {
        if (channel.name.toLowerCase().includes(needle)) {
          ranked.push({
            rank: rank(channel.name),
            suggestion: entry(`channel:${channel.id}`, "channel", `#${channel.name}`, null, null, `#${channel.name} `),
          });
        }
      }
    } else {
      if (directory.everyone) {
        for (const broadcast of BROADCASTS) {
          if (broadcast.name.startsWith(needle)) {
            ranked.push({
              rank: 0,
              suggestion: entry(
                `everyone:${broadcast.name}`,
                "everyone",
                `@${broadcast.name}`,
                broadcast.detail,
                null,
                `@${broadcast.name} `,
              ),
            });
          }
        }
      }
      for (const role of directory.roles) {
        if (role.name.toLowerCase().includes(needle)) {
          ranked.push({
            rank: rank(role.name),
            suggestion: entry(`role:${role.id}`, "role", `@${role.name}`, "Rôle", role.color, `@${role.name} `),
          });
        }
      }
      for (const user of directory.users) {
        const named = user.username.toLowerCase().includes(needle);
        if (named || user.label.toLowerCase().includes(needle)) {
          ranked.push({
            rank: Math.min(rank(user.username), rank(user.label)),
            suggestion: entry(`user:${user.id}`, "user", user.label, `@${user.username}`, null, `@${user.username} `),
          });
        }
      }
    }
    return ranked
      .sort((left, right) => left.rank - right.rank)
      .slice(0, SUGGESTION_LIMIT)
      .map((ranking) => ranking.suggestion);
  });
  const activeIndex = $derived(Math.min(selected, Math.max(suggestions.length - 1, 0)));

  function uniqueName(name: string): boolean {
    let seen = 0;
    for (const group of emojiGroups) {
      seen += group.emojis.filter((emoji) => emoji.name === name).length;
    }
    return seen === 1;
  }

  function emojiSuggestions(needle: string): Suggestion[] {
    const custom = searchCustom(emojiGroups, needle, SUGGESTION_LIMIT).map(
      ({ emoji, guild }): Suggestion => ({
        key: `emoji:${emoji.id}`,
        kind: "emoji",
        label: `:${emoji.name}:`,
        detail: guild.name,
        color: null,
        image: emojiUrl(emoji.id, emoji.animated),
        glyph: null,
        insert: `${uniqueName(emoji.name) ? `:${emoji.name}:` : customToken(emoji)} `,
      }),
    );
    const standard = (catalog?.searchStandard(needle, SUGGESTION_LIMIT) ?? []).map(
      (emoji: StandardEmoji): Suggestion => ({
        key: `standard:${emoji.char}`,
        kind: "emoji",
        label: `:${emoji.names[0]}:`,
        detail: null,
        color: null,
        image: null,
        glyph: emoji.char,
        insert: `${emoji.char} `,
      }),
    );
    return [...custom, ...standard].slice(0, SUGGESTION_LIMIT);
  }

  function prepared(text: string): string {
    return tokenizeEmojis(text, (name) => {
      const custom = findCustom(emojiGroups, name);
      if (custom !== null) {
        return customToken(custom);
      }
      return catalog?.standardEmoji(name) ?? null;
    });
  }

  async function loadCatalog(): Promise<void> {
    if (catalog === null) {
      catalog = await import("../lib/emojiCatalog");
    }
  }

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

  function addFiles(files: File[], voice: VoiceNote | null = null): number[] {
    const added: number[] = [];
    if (!attachable || uploadTarget === null || files.length === 0) {
      return added;
    }
    notice = null;
    for (const file of files) {
      if (uploads.length >= ATTACHMENTS_PER_MESSAGE) {
        notice = `Un message ne peut pas porter plus de ${ATTACHMENTS_PER_MESSAGE} fichiers.`;
        break;
      }
      const key = nextKey;
      nextKey += 1;
      added.push(key);
      uploads.push({
        key,
        file,
        name: file.name === "" ? "fichier" : file.name,
        size: file.size,
        preview: file.type.startsWith("image/") ? URL.createObjectURL(file) : null,
        progress: 0,
        status: "uploading",
        error: null,
        attachmentId: null,
        spoiler: /^spoiler_/i.test(file.name),
        serverSpoiler: false,
      });
      const task = startUpload(
        uploadTarget,
        file,
        (fraction) => {
          const pending = uploads.find((entry) => entry.key === key);
          if (pending !== undefined) {
            pending.progress = fraction;
          }
        },
        voice,
      );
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
          pending.serverSpoiler = outcome.attachment.spoiler === true;
        } else {
          pending.status = "error";
          pending.error = outcome.error ?? "Envoi impossible";
        }
      });
    }
    return added;
  }

  function refreshQuery(): void {
    if (field === undefined) {
      query = null;
      emojiSearch = null;
      return;
    }
    const caret = field.selectionStart ?? content.length;
    const next = mentionQuery(content, caret);
    const emoji = next === null ? emojiQuery(content, caret) : null;
    if (
      next?.start !== query?.start ||
      next?.query !== query?.query ||
      emoji?.start !== emojiSearch?.start ||
      emoji?.query !== emojiSearch?.query
    ) {
      selected = 0;
    }
    query = next;
    emojiSearch = emoji;
    if (emoji !== null) {
      void loadCatalog();
    }
  }

  async function placeCaret(position: number): Promise<void> {
    await tick();
    field?.focus();
    field?.setSelectionRange(position, position);
  }

  async function choose(suggestion: Suggestion): Promise<void> {
    const start = query?.start ?? emojiSearch?.start;
    if (start === undefined || field === undefined) {
      return;
    }
    const caret = field.selectionStart ?? content.length;
    content = `${content.slice(0, start)}${suggestion.insert}${content.slice(caret)}`;
    query = null;
    emojiSearch = null;
    scheduleDraft();
    await placeCaret(start + suggestion.insert.length);
  }

  async function insertEmoji(text: string): Promise<void> {
    const caret = field?.selectionStart ?? content.length;
    const end = field?.selectionEnd ?? caret;
    const spaced = `${text} `;
    content = `${content.slice(0, caret)}${spaced}${content.slice(end)}`;
    scheduleDraft();
    await placeCaret(caret + spaced.length);
  }

  function storeDraft(): void {
    if (draftTimer !== null) {
      clearTimeout(draftTimer);
      draftTimer = null;
    }
    if (owner !== null && storageKey !== "") {
      saveDraft(owner, storageKey, content);
    }
  }

  function scheduleDraft(): void {
    if (draftTimer !== null) {
      clearTimeout(draftTimer);
    }
    draftTimer = setTimeout(storeDraft, DRAFT_SAVE_MS);
  }

  function echoContext(): { key: string; guildId: Id | null; channelId: Id | null; dmId: Id | null } {
    return {
      key: targetKey,
      guildId: commandGuild,
      channelId: commandChannel ?? (uploadTarget !== null && "channelId" in uploadTarget ? uploadTarget.channelId : null),
      dmId: uploadTarget !== null && "dmId" in uploadTarget ? uploadTarget.dmId : null,
    };
  }

  async function send(): Promise<void> {
    if (!sendable) {
      return;
    }
    let outgoingText = content;
    if (content.startsWith("/") && companion && uploadTarget !== null) {
      sending = true;
      let serverError: string | null = null;
      if (commandGuild !== null && commandChannel !== null) {
        const kit = slash ?? (await import("../lib/slashCommands"));
        slash = kit;
        const outcome = await kit.runSlash(commandGuild, commandChannel, content.trim());
        if (outcome.kind === "sent") {
          sending = false;
          notice = null;
          content = "";
          storeDraft();
          field?.focus();
          return;
        }
        if (outcome.kind === "error") {
          sending = false;
          notice = outcome.message;
          field?.focus();
          return;
        }
        serverError = outcome.kind === "unloaded" ? outcome.message : null;
      }
      const kit = echo ?? (await import("../lib/echoRun"));
      echo = kit;
      const ran = await kit.runEcho(echoContext(), content.trim());
      sending = false;
      if (ran.kind === "none" && serverError !== null) {
        notice = serverError;
        field?.focus();
        return;
      }
      if (ran.kind === "handled") {
        notice = null;
        content = "";
        storeDraft();
        field?.focus();
        return;
      }
      if (ran.kind === "error") {
        notice = ran.message;
        field?.focus();
        return;
      }
      if (ran.kind === "poll") {
        if (onpoll === undefined) {
          notice = "Les sondages ne sont pas disponibles dans cette conversation.";
          field?.focus();
          return;
        }
        sending = true;
        const posted = await onpoll(ran.draft);
        sending = false;
        if (posted) {
          notice = null;
          content = "";
          storeDraft();
        }
        field?.focus();
        return;
      }
      if (ran.kind === "send") {
        outgoingText = ran.content;
      }
    }
    sending = true;
    const flagged = ready.filter((upload) => upload.spoiler !== upload.serverSpoiler);
    try {
      for (const upload of flagged) {
        if (upload.attachmentId !== null) {
          upload.serverSpoiler = (await setUploadSpoiler(upload.attachmentId, upload.spoiler)).spoiler === true;
        }
      }
    } catch {
      sending = false;
      notice = "Le marquage spoiler n'a pas pu être enregistré.";
      return;
    }
    const attachmentIds = ready.flatMap((upload) =>
      upload.attachmentId === null ? [] : [upload.attachmentId],
    );
    const sent = await onsend(prepared(outgoingText), attachmentIds, { silent, ttlSecs });
    sending = false;
    if (sent) {
      silent = false;
      content = "";
      query = null;
      emojiSearch = null;
      notice = null;
      lastTyping = 0;
      clearUploads(false);
      storeDraft();
    }
    field?.focus();
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void send();
  }

  function onInput(): void {
    if (slash === null && commandGuild !== null && content.startsWith("/")) {
      void import("../lib/slashCommands").then((kit) => (slash = kit));
    }
    if (echo === null && companion && content.startsWith("/")) {
      void import("../lib/echoRun").then((kit) => {
        echo = kit;
        void kit.serverStatus();
      });
    }
    refreshQuery();
    scheduleDraft();
    const now = Date.now();
    if (content.trim() !== "" && now - lastTyping >= TYPING_INTERVAL_MS) {
      lastTyping = now;
      ontyping?.();
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (slashMenu?.handleKey(event) === true) {
      return;
    }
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
        emojiSearch = null;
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

  function togglePicker(): void {
    pickerOpen = !pickerOpen;
    if (pickerOpen) {
      void loadCatalog();
    }
  }

  function startRecording(): void {
    if (attachable && !recording && !voiceBusy) {
      notice = null;
      recording = true;
    }
  }

  function recordingFailed(message: string): void {
    recording = false;
    notice = message;
  }

  async function sendRecording(note: RecordedNote): Promise<void> {
    recording = false;
    voiceBusy = true;
    try {
      const extension = note.type.includes("ogg") ? "ogg" : "webm";
      const file = new File([note.blob], `message-vocal.${extension}`, { type: note.type });
      const [key] = addFiles([file], { durationMs: note.durationMs, waveform: note.waveform });
      if (key === undefined) {
        return;
      }
      const attachmentId = await settled(key);
      if (attachmentId !== null) {
        const sent = await onsend("", [attachmentId], { silent, ttlSecs });
        if (sent) {
          uploads = uploads.filter((entry) => entry.key !== key);
        }
      }
    } finally {
      voiceBusy = false;
    }
  }

  async function sendAnnotation(file: File): Promise<boolean> {
    const replacing = annotating?.key ?? null;
    if (replacing !== null) {
      removeUpload(replacing);
    }
    const [key] = addFiles([file]);
    if (key === undefined) {
      return false;
    }
    if ((await settled(key)) === null) {
      return false;
    }
    await send();
    return true;
  }

  async function settled(key: number): Promise<Id | null> {
    for (;;) {
      const upload = uploads.find((entry) => entry.key === key);
      if (upload === undefined || upload.status === "error") {
        return null;
      }
      if (upload.status === "done") {
        return upload.attachmentId;
      }
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }

  $effect(() => {
    const key = targetKey;
    return () => {
      if (key !== "") {
        clearUploads(true);
        recording = false;
      }
    };
  });

  $effect(() => {
    const key = storageKey;
    const user = owner;
    if (key === "" || user === null) {
      return;
    }
    content = untrack(() => loadDraft(user, key));
    return () => {
      if (draftTimer !== null) {
        clearTimeout(draftTimer);
        draftTimer = null;
      }
      saveDraft(user, key, untrack(() => content));
    };
  });

  onDestroy(() => {
    clearUploads(true);
  });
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
        <li class="upload" class:failed={upload.status === "error"} class:veiled={upload.spoiler}>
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
          {#if upload.preview && upload.status !== "error"}
            <button
              type="button"
              class="icon-button"
              title="Annoter"
              aria-label={`Annoter ${upload.name}`}
              data-testid="upload-annotate"
              onclick={() => (annotating = { key: upload.key, file: upload.file })}
            >
              <Icon name="pencil" size={14} />
            </button>
          {/if}
          <label class="spoiler-toggle" title="Marquer comme spoiler">
            <input
              type="checkbox"
              bind:checked={upload.spoiler}
              aria-label={`Marquer ${upload.name} comme spoiler`}
              data-testid="upload-spoiler"
            />
            <span>Spoiler</span>
          </label>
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
  {#if stampPreview.length > 0}
    <p class="stamp-preview" data-testid="timestamp-preview">
      <Icon name="clock" size={12} />Aperçu dans votre fuseau : {stampPreview.join(" · ")}
    </p>
  {/if}

  {#if pickerOpen}
    {#await import("./EmojiPicker.svelte") then picked}
      {@const Picker = picked.default}
      <Picker
        groups={emojiGroups}
        {catalog}
        onpick={(text: string) => void insertEmoji(text)}
        onclose={() => {
          pickerOpen = false;
          field?.focus();
        }}
      />
    {/await}
  {/if}

  {#if pollOpen && onpoll}
    {#await import("./PollComposer.svelte") then loaded}
      {@const PollComposer = loaded.default}
      <PollComposer
        onsubmit={onpoll}
        onclose={() => {
          pollOpen = false;
          field?.focus();
        }}
      />
    {/await}
  {/if}

  {#if annotating !== null}
    {#await import("./WhiteboardModal.svelte") then loaded}
      <loaded.default image={annotating.file} author={owner ?? "moi"} onsend={sendAnnotation} onclose={() => (annotating = null)} />
    {/await}
  {/if}

  {#if recording}
    {#await import("./VoiceRecorder.svelte") then loaded}
      {@const Recorder = loaded.default}
      <Recorder
        deviceId={$app.audioInputId}
        onrecorded={(note: RecordedNote) => void sendRecording(note)}
        oncancel={() => (recording = false)}
        onerror={recordingFailed}
      />
    {/await}
  {/if}

  <div class="row">
    {#if echo !== null || (slash !== null && commandGuild !== null)}
      {#await import("./SlashMenu.svelte") then loaded}
        <loaded.default
          bind:this={slashMenu}
          guildId={commandGuild}
          natives={companion}
          channelId={commandChannel}
          {content}
          onpick={(text: string) => {
            content = text;
            void placeCaret(text.length);
          }}
        />
      {/await}
    {/if}
    {#if suggestions.length > 0}
      <ul class="suggestions" role="listbox" aria-label="Suggestions">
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
              {#if suggestion.image}
                <img class="suggestion-emoji" src={suggestion.image} alt="" loading="lazy" />
              {:else if suggestion.glyph}
                <span class="suggestion-glyph" aria-hidden="true">{suggestion.glyph}</span>
              {/if}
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
      maxlength={MESSAGE_MAX_CHARS}
      {disabled}
      aria-label={label}
      aria-describedby={length >= COUNTER_FROM ? "composer-counter" : undefined}
      {placeholder}
      oninput={onInput}
      onkeydown={onKey}
      onkeyup={refreshQuery}
      onclick={refreshQuery}
      onblur={() => {
        query = null;
        emojiSearch = null;
      }}
      onpaste={onPaste}
    ></textarea>
    {#if length >= COUNTER_FROM}
      <span
        class="counter"
        class:warning={length >= COUNTER_WARNING}
        class:over={overLimit}
        id="composer-counter"
        data-testid="composer-counter"
        aria-live="polite"
      >
        {MESSAGE_MAX_CHARS - length}
      </span>
    {/if}
    <button
      type="button"
      class="icon-button attach"
      class:active={pickerOpen}
      title="Emojis"
      aria-label="Choisir un emoji"
      aria-expanded={pickerOpen}
      disabled={disabled}
      data-testid="emoji-button"
      onclick={togglePicker}
    >
      <Icon name="smile" size={20} />
    </button>
    <button
      type="button"
      class="icon-button attach"
      class:active={recording}
      title="Message vocal"
      aria-label="Enregistrer un message vocal"
      disabled={!attachable || recording || voiceBusy}
      data-testid="voice-button"
      onclick={startRecording}
    >
      <Icon name="mic" size={20} />
    </button>
    <button
      type="button"
      class="icon-button attach"
      title="Dessiner / Annoter"
      aria-label="Dessiner ou annoter puis envoyer"
      disabled={!attachable || uploads.length >= ATTACHMENTS_PER_MESSAGE}
      data-testid="draw-button"
      onclick={() => (annotating = { key: null, file: null })}
    >
      <Icon name="pencil" size={20} />
    </button>
    {#if onpoll}
      <button
        type="button"
        class="icon-button attach"
        class:active={pollOpen}
        title="Sondage"
        aria-label="Créer un sondage"
        aria-haspopup="dialog"
        disabled={disabled}
        data-testid="poll-button"
        onclick={() => (pollOpen = true)}
      >
        <Icon name="poll" size={20} />
      </button>
    {/if}
    <button
      type="button"
      class="icon-button attach"
      class:active={silent}
      title={silent ? "Message silencieux : aucun son ni notification" : "Envoyer en silencieux"}
      aria-label="Message silencieux"
      aria-pressed={silent}
      disabled={disabled}
      data-testid="silent-toggle"
      onclick={() => (silent = !silent)}
    >
      <Icon name="bell-off" size={20} />
    </button>
    {#if ephemeral}
    <div
      class="ttl"
      use:dismissable={{ active: ttlMenu, onclose: () => (ttlMenu = false), outside: true, anchors: () => [ttlToggle] }}
    >
      <button
        type="button"
        class="icon-button attach"
        class:active={ttlChoice !== null}
        bind:this={ttlToggle}
        title={ttlChoice === null ? "Message éphémère" : `Disparaît après ${ttlChoice.label}`}
        aria-label="Message éphémère"
        aria-haspopup="menu"
        aria-expanded={ttlMenu}
        disabled={disabled}
        data-testid="ttl-toggle"
        onclick={() => (ttlMenu = !ttlMenu)}
      >
        <Icon name="hourglass" size={20} />
        {#if ttlChoice !== null}
          <span class="ttl-tag" data-testid="ttl-tag">{ttlChoice.short}</span>
        {/if}
      </button>
      {#if ttlMenu}
        {#await import("./TtlMenu.svelte") then loaded}
          {@const TtlMenu = loaded.default}
          <TtlMenu
            value={ttlSecs}
            onchoose={(secs: number | null) => {
              ttlSecs = secs;
              ttlMenu = false;
            }}
          />
        {/await}
      {/if}
    </div>
    {/if}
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
    box-shadow: none;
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
  .attach.active {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .ttl {
    position: relative;
    display: flex;
  }
  .ttl .attach {
    position: relative;
  }
  .ttl-tag {
    position: absolute;
    right: -2px;
    bottom: -2px;
    padding: 0 3px;
    border-radius: 6px;
    background-color: var(--accent);
    color: var(--text-on-accent);
    font-size: 0.5625rem;
    font-weight: 700;
    line-height: 1.4;
  }
  .counter {
    align-self: center;
    min-width: 2.5rem;
    color: var(--text-faint);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .counter.warning {
    color: var(--text-warning);
  }
  .counter.over {
    color: var(--text-danger);
    font-weight: 700;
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
  .upload.veiled img {
    filter: blur(6px);
  }
  .spoiler-toggle {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-weight: 600;
    cursor: pointer;
  }
  .upload.veiled .spoiler-toggle {
    color: var(--text-accent);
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
  .stamp-preview {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 4px 10px;
    border-radius: var(--rcord-radius-md, 8px);
    background-color: var(--rcord-timestamp-bg);
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.75rem;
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
    align-items: center;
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
  .suggestion-emoji {
    flex: none;
    width: 22px;
    height: 22px;
    object-fit: contain;
  }
  .suggestion-glyph {
    flex: none;
    width: 22px;
    font-size: 1.125rem;
    line-height: 1;
    text-align: center;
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
