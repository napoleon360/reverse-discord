<script lang="ts">
  import { formatField, previewMarkdown } from "../lib/formatAction";
  import { onDestroy, tick, untrack } from "svelte";
  import { ATTACHMENTS_PER_MESSAGE, MESSAGE_MAX_CHARS, UPLOAD_MAX_BYTES, emojiUrl, setUploadMarks } from "../lib/api";
  import type { Id, PollDraft, SendOptions, UploadTarget, VoiceNote } from "../lib/api";
  import { composerInsert } from "../lib/chatOverlay";
  import { dismissable } from "../lib/dismiss";
  import { EPHEMERAL_CHOICES } from "../lib/signature";
  import { loadDraft, saveDraft } from "../lib/drafts";
  import { customToken, emojiQuery, findCustom, searchCustom, usableEmojis } from "../lib/emoji";
  import type { EmojiQuery } from "../lib/emoji";
  import type { StandardEmoji } from "../lib/emojiCatalog";
  import { EMPTY_DIRECTORY, mentionQuery, tokenizeEmojis, tokenizeMentions } from "../lib/markdown";
  import type { MentionDirectory, MentionQuery } from "../lib/markdown";
  import { app, discardUpload, liveTransfers, startUpload } from "../lib/store";
  import type { UploadOutcome, UploadTask } from "../lib/store";
  import { formatTimestamp, readTimestampToken } from "../lib/timestamps";
  import { formatBytes, localeTag } from "../lib/format";
  import { display } from "../lib/displayPrefs";
  import { scheduledMessages, waitingIn } from "../lib/scheduledState";
  import type { RecordedNote } from "../lib/voiceRecorder";
  import type { NativeBinding } from "../lib/natives";
  import Icon from "./StartIcon.svelte";

  type Props = {
    placeholder: string;
    disabled?: boolean;
    label?: string;
    directory?: MentionDirectory;
    uploadTarget?: UploadTarget | null;
    canAttach?: boolean;
    onsend: (content: string, attachmentIds: Id[], options?: SendOptions) => Promise<boolean | string>;
    onpoll?: (draft: PollDraft) => Promise<boolean>;
    onactivity?: () => void;
    ontyping?: () => void;
    onedit?: () => boolean;
    draftKey?: string;
    discreet?: boolean;
    ephemeral?: boolean;
    commandGuild?: Id | null;
    commandChannel?: Id | null;
    dropTarget?: boolean;
    dropPlace?: string | null;
    onsticker?: (stickerId: Id) => Promise<boolean>;
    uploader?: (file: File, onProgress: (fraction: number) => void) => UploadTask;
    onschedule?: (content: string, attachmentIds: Id[], options: SendOptions, sendAt: number) => Promise<boolean | string>;
    schedulePlace?: { id: Id; label: string } | null;
  };

  type SlashKit = typeof import("../lib/slashCommands");
  type NativeKit = typeof import("../lib/nativeRun");

  type PendingUpload = {
    key: number;
    file: File | null;
    transfer: number | null;
    name: string;
    size: number;
    preview: string | null;
    progress: number;
    status: "uploading" | "done" | "error";
    error: string | null;
    attachmentId: Id | null;
    spoiler: boolean;
    serverSpoiler: boolean;
    sensitive: boolean;
    serverSensitive: boolean;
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
    onactivity,
    ontyping,
    onedit,
    draftKey,
    discreet = false,
    ephemeral = true,
    commandGuild = null,
    commandChannel = null,
    dropTarget = false,
    dropPlace = null,
    onsticker,
    uploader,
    onschedule,
    schedulePlace = null,
  }: Props = $props();

  const LONG_PRESS_MS = 500;

  let schedulePicking = $state(false);
  let pressTimer: ReturnType<typeof setTimeout> | null = null;
  let pressFired = false;

  let slash = $state<SlashKit | null>(null);
  let native = $state<NativeKit | null>(null);
  let binding = $state<NativeBinding | null>(null);
  let slashMenu = $state<{ handleKey: (event: KeyboardEvent) => boolean } | null>(null);

  let pollOpen = $state(false);
  let silent = $state(false);
  let ttlSecs = $state<number | null>(null);
  let ttlMenu = $state(false);
  let moreOpen = $state(false);
  let moreToggle = $state<HTMLButtonElement | undefined>(undefined);
  const PHONE_QUERY = "(max-width: 767px)";
  const COMPACT_WIDTH = 660;
  let composerForm = $state<HTMLFormElement | null>(null);
  let compact = $state(typeof matchMedia === "function" && matchMedia(PHONE_QUERY).matches);
  const extrasId = `composer-extras-${Math.random().toString(36).slice(2, 10)}`;

  function closeMore(): void {
    const inside = moreToggle?.parentElement?.querySelector(`#${extrasId}`)?.contains(document.activeElement) === true;
    moreOpen = false;
    if (inside) {
      moreToggle?.focus();
    }
  }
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
  let gifOpen = $state(false);
  let windowDrag = $state(false);
  let dropNow = $state(false);
  let windowDepth = 0;
  let recording = $state(false);
  let annotating = $state<{ key: number | null; file: File | null } | null>(null);
  let voiceBusy = $state(false);
  let nextKey = 1;
  let lastTyping = 0;
  let draftTimer: ReturnType<typeof setTimeout> | null = null;
  const aborts = new Map<number, () => void>();
  const parked = new Set<number>();

  const rows = $derived(Math.min(Math.max(content.split("\n").length, 1), 8));
  const targetKey = $derived(
    uploadTarget === null
      ? ""
      : "channelId" in uploadTarget
        ? `channel:${uploadTarget.channelId}`
        : `dm:${uploadTarget.dmId}`,
  );
  const storageKey = $derived(draftKey ?? targetKey);
  const fileLimit = $derived($app.account?.max_file_bytes ?? $app.instance?.max_file_bytes ?? UPLOAD_MAX_BYTES);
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
  const schedulable = $derived(onschedule !== undefined && schedulePlace !== null);
  const waitingHere = $derived(schedulePlace === null ? 0 : waitingIn($scheduledMessages, schedulePlace.id));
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
        image: discreet ? null : emojiUrl(emoji.id, emoji.animated),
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
      catalog = await import("../lib/emojiCatalog").catch(() => null);
    }
  }

  $effect(() => {
    if (discreet) {
      void loadCatalog();
      for (const kit of [import("./SuggestionList.svelte"), import("./SlashMenu.svelte"), import("../lib/nativeRun")]) {
        kit.catch(() => undefined);
      }
    }
  });

  function releasePreview(upload: PendingUpload): void {
    if (upload.preview !== null) {
      URL.revokeObjectURL(upload.preview);
    }
  }

  const engine = () => import("../lib/transfers");

  function letGo(transfer: number | null, how: "releaseTransfer" | "detachTransfer"): void {
    if (transfer !== null) {
      void engine()
        .then((loaded) => loaded[how](transfer))
        .catch(() => undefined);
    }
  }

  function carrySpoiler(transfer: number | null, spoiler: boolean): void {
    if (transfer !== null) {
      void engine()
        .then((loaded) => loaded.markTransferSpoiler(transfer, spoiler))
        .catch(() => undefined);
    }
  }

  function clearUploads(discard: boolean): void {
    for (const upload of uploads) {
      if (discard && upload.transfer !== null) {
        parked.add(upload.key);
        letGo(upload.transfer, "detachTransfer");
      } else {
        aborts.get(upload.key)?.();
        if (discard && upload.attachmentId !== null) {
          discardUpload(upload.attachmentId);
        }
        letGo(upload.transfer, "releaseTransfer");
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
    letGo(upload.transfer, "releaseTransfer");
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
        transfer: null,
        name: file.name === "" ? "fichier" : file.name,
        size: file.size,
        preview: file.type.startsWith("image/") ? URL.createObjectURL(file) : null,
        progress: 0,
        status: "uploading",
        error: null,
        attachmentId: null,
        spoiler: /^spoiler_/i.test(file.name),
        serverSpoiler: false,
        sensitive: false,
        serverSensitive: false,
      });
      const task = uploader !== undefined ? uploader(file, (fraction) => progressed(key, fraction)) : startUpload(uploadTarget, file, (fraction) => progressed(key, fraction), voice, false, true);
      aborts.set(key, task.abort);
      void task.transfer?.then((transfer) => {
        const pending = uploads.find((entry) => entry.key === key);
        if (pending !== undefined) {
          pending.transfer = transfer;
          carrySpoiler(transfer, pending.spoiler);
        }
      });
      void task.done.then((outcome) => landed(key, outcome));
    }
    return added;
  }

  function progressed(key: number, fraction: number): void {
    const pending = uploads.find((entry) => entry.key === key);
    if (pending !== undefined) {
      pending.progress = fraction;
    }
  }

  function veiled(key: number, spoiler: boolean): void {
    const pending = uploads.find((entry) => entry.key === key);
    if (pending !== undefined) {
      pending.spoiler = spoiler;
    }
  }

  function landed(key: number, outcome: UploadOutcome): void {
    aborts.delete(key);
    const pending = uploads.find((entry) => entry.key === key);
    if (pending === undefined) {
      if (outcome.attachment !== null && !parked.has(key)) {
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
  }

  async function adopt(target: string): Promise<void> {
    const loaded = await engine().catch(() => null);
    if (loaded === null || targetKey !== target) {
      return;
    }
    for (const entry of loaded.claimTransfers(target, ATTACHMENTS_PER_MESSAGE - uploads.length)) {
      const key = nextKey;
      nextKey += 1;
      const ready = entry.attachment;
      uploads.push({
        key,
        file: null,
        transfer: entry.key,
        name: entry.name,
        size: entry.size,
        preview: null,
        progress: entry.size > 0 ? entry.sent / entry.size : 0,
        status: ready === null ? "uploading" : "done",
        error: null,
        attachmentId: ready?.id ?? null,
        spoiler: entry.spoiler,
        serverSpoiler: ready?.spoiler === true,
        sensitive: ready?.sensitive === true,
        serverSensitive: ready?.sensitive === true,
      });
      loaded.watchVeil(entry.key, (spoiler) => veiled(key, spoiler));
      if (ready === null) {
        aborts.set(key, () => loaded.cancelTransfer(entry.key));
        loaded.watch(entry.key, (fraction) => progressed(key, fraction));
        void loaded.outcome(entry.key).then(
          (outcome) => landed(key, { attachment: outcome.attachment, error: null }),
          (failure: unknown) => landed(key, { attachment: null, error: loaded.describeTransferFailure(failure) }),
        );
      }
    }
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

  function nativeContext(): { channelId: Id | null; dmId: Id | null } {
    return {
      channelId: uploadTarget !== null && "channelId" in uploadTarget ? uploadTarget.channelId : null,
      dmId: uploadTarget !== null && "dmId" in uploadTarget ? uploadTarget.dmId : null,
    };
  }

  function commandDone(): void {
    sending = false;
    notice = null;
    content = "";
    binding = null;
    storeDraft();
    field?.focus();
  }

  function commandRefused(message: string): void {
    sending = false;
    notice = message;
    field?.focus();
  }

  async function send(): Promise<void> {
    if (!sendable) {
      return;
    }
    let outgoingText = content;
    const command = content.startsWith("/")
      ? content.trim().replace(/^\/([A-Za-z]{1,32})(?=\s|$)/, (_: string, name: string) => `/${name.toLowerCase()}`)
      : "";
    if (command !== "") {
      let kit: NativeKit;
      try {
        kit = native ?? (await import("../lib/nativeRun"));
      } catch {
        notice = "Commandes indisponibles hors ligne : reconnectez-vous puis réessayez.";
        return;
      }
      native = kit;
      const route = kit.routeCommand(command, binding);
      if (route === "app" && commandGuild !== null && commandChannel !== null) {
        sending = true;
        const slashKit = slash ?? (await import("../lib/slashCommands"));
        slash = slashKit;
        const outcome = await slashKit.runSlash(commandGuild, commandChannel, command);
        if (outcome.kind === "sent") {
          commandDone();
          return;
        }
        if (outcome.kind === "error" || outcome.kind === "unloaded") {
          commandRefused(outcome.message);
          return;
        }
        sending = false;
      } else if (route === "native") {
        sending = true;
        const ran = await kit.runNative(nativeContext(), command);
        if (ran.kind === "handled") {
          commandDone();
          return;
        }
        if (ran.kind === "error") {
          commandRefused(ran.message);
          return;
        }
        sending = false;
        if (ran.kind === "send") {
          outgoingText = ran.content;
        }
      }
    }
    sending = true;
    if (!(await syncSpoilers())) {
      sending = false;
      notice = "Le marquage de vos fichiers (spoiler ou sensible) n'a pas pu être enregistré.";
      return;
    }
    const sent = await onsend(prepared(outgoingText), readyIds(), { silent, ttlSecs });
    sending = false;
    if (typeof sent === "string") {
      notice = sent;
    } else if (sent) {
      resetAfterSend();
    }
    field?.focus();
  }

  async function syncSpoilers(): Promise<boolean> {
    const flagged = uploader === undefined ? ready.filter((upload) => upload.spoiler !== upload.serverSpoiler || upload.sensitive !== upload.serverSensitive) : [];
    try {
      for (const upload of flagged) {
        if (upload.attachmentId !== null) {
          const { spoiler, sensitive } = upload;
          await setUploadMarks(upload.attachmentId, { spoiler, sensitive });
          upload.serverSpoiler = spoiler;
          upload.serverSensitive = sensitive;
        }
      }
      return true;
    } catch {
      return false;
    }
  }

  function readyIds(): Id[] {
    return ready.flatMap((upload) => (upload.attachmentId === null ? [] : [upload.attachmentId]));
  }

  function resetAfterSend(): void {
    silent = false;
    content = "";
    binding = null;
    query = null;
    emojiSearch = null;
    notice = null;
    lastTyping = 0;
    clearUploads(false);
    storeDraft();
  }

  function openSchedule(): void {
    moreOpen = false;
    if (!schedulable || disabled || sending || recording) {
      return;
    }
    const draft = {
      ephemeral: ttlSecs !== null,
      command: content.trimStart().startsWith("/"),
      uploading,
      overLimit,
      empty: content.trim() === "" && ready.length === 0,
    };
    void import("../lib/scheduleTimes")
      .then((kit) => {
        notice = kit.draftRefusal(draft);
        schedulePicking = notice === null;
      })
      .catch(() => (notice = "Programmation indisponible hors ligne : reconnectez-vous puis réessayez."));
  }

  async function confirmSchedule(sendAt: number): Promise<string | null> {
    if (onschedule === undefined) {
      return "La programmation n'est pas disponible ici.";
    }
    sending = true;
    if (!(await syncSpoilers())) {
      sending = false;
      return "Le marquage de vos fichiers (spoiler ou sensible) n'a pas pu être enregistré.";
    }
    const outcome = await onschedule(prepared(content), readyIds(), { silent, ttlSecs: null }, sendAt);
    sending = false;
    if (outcome === true) {
      resetAfterSend();
      return null;
    }
    return typeof outcome === "string" ? outcome : "Le message n'a pas pu être programmé.";
  }

  function closeSchedule(): void {
    schedulePicking = false;
    field?.focus();
  }

  function releasePress(): void {
    if (pressTimer !== null) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
  }

  function onSendPress(event: PointerEvent): void {
    pressFired = false;
    if (!schedulable || event.button !== 0) {
      return;
    }
    releasePress();
    pressTimer = setTimeout(() => {
      pressTimer = null;
      pressFired = true;
      openSchedule();
    }, LONG_PRESS_MS);
  }

  function onSendClick(event: MouseEvent): void {
    if (pressFired) {
      pressFired = false;
      event.preventDefault();
    }
  }

  function onSendMenu(event: MouseEvent): void {
    if (!schedulable) {
      return;
    }
    event.preventDefault();
    releasePress();
    openSchedule();
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void send();
  }

  function onInput(): void {
    if (slash === null && commandGuild !== null && content.startsWith("/")) {
      void import("../lib/slashCommands").then((kit) => (slash = kit));
    }
    if (native === null && content.startsWith("/")) {
      void import("../lib/nativeRun")
        .then((kit) => (native = kit))
        .catch(() => undefined);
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

  function windowDropAllowed(event: DragEvent): boolean {
    return (
      dropTarget &&
      !event.defaultPrevented &&
      attachable &&
      carriesFiles(event) &&
      document.querySelector('[aria-modal="true"]') === null
    );
  }

  function onWindowDragEnter(event: DragEvent): void {
    if (windowDropAllowed(event)) {
      event.preventDefault();
      windowDepth += 1;
      windowDrag = true;
    }
  }

  function onWindowDragOver(event: DragEvent): void {
    if (windowDropAllowed(event)) {
      event.preventDefault();
      windowDrag = true;
      dropNow = event.shiftKey;
    }
  }

  function onWindowDragLeave(event: DragEvent): void {
    if (!windowDrag) {
      return;
    }
    windowDepth = Math.max(windowDepth - 1, 0);
    if (windowDepth === 0 || event.relatedTarget === null) {
      windowDrag = false;
    }
  }

  function onWindowDrop(event: DragEvent): void {
    const allowed = windowDropAllowed(event);
    windowDrag = false;
    windowDepth = 0;
    if (!allowed) {
      return;
    }
    event.preventDefault();
    const files = Array.from(event.dataTransfer?.files ?? []);
    if (event.shiftKey) {
      void sendFilesNow(files);
    } else {
      addFiles(files);
    }
  }

  async function sendFilesNow(files: File[]): Promise<boolean> {
    gifOpen = false;
    const keys = addFiles(files);
    const ids: Id[] = [];
    for (const key of keys) {
      const id = await settled(key);
      if (id !== null) {
        ids.push(id);
      }
    }
    if (ids.length === 0) {
      return false;
    }
    const sent = await onsend("", ids, { silent, ttlSecs });
    if (typeof sent === "string") {
      notice = sent;
      return false;
    }
    if (sent) {
      uploads = uploads.filter((entry) => !keys.includes(entry.key));
    }
    return sent;
  }

  function onDragOver(event: DragEvent): void {
    if (dropTarget) {
      return;
    }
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
    if (dropTarget || !carriesFiles(event)) {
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
        if (typeof sent === "string") {
          notice = sent;
        } else if (sent) {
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
    const form = composerForm;
    if (form === null || typeof ResizeObserver !== "function" || typeof matchMedia !== "function") {
      return;
    }
    const phone = matchMedia(PHONE_QUERY);
    let width = Number.POSITIVE_INFINITY;
    const measure = (): void => {
      const narrow = phone.matches || width <= COMPACT_WIDTH;
      compact = narrow;
      if (!narrow) {
        moreOpen = false;
      }
    };
    const observer = new ResizeObserver((entries) => {
      width = entries[0]?.contentRect.width ?? width;
      measure();
    });
    observer.observe(form);
    phone.addEventListener("change", measure);
    measure();
    return () => {
      observer.disconnect();
      phone.removeEventListener("change", measure);
    };
  });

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
    const key = targetKey;
    if (key !== "" && $liveTransfers > 0) {
      untrack(() => void adopt(key));
    }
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

  $effect(() => {
    const request = $composerInsert;
    const key = storageKey;
    const target = targetKey;
    if (request === null) {
      return;
    }
    const matches = (key !== "" && request.key === key && request.submit !== true) || (request.submit === true && target !== "" && request.key === target);
    if (!matches) {
      return;
    }
    untrack(() => {
      composerInsert.set(null);
      if (disabled) {
        return;
      }
      if (request.submit === true && content.trim() === "" && uploads.length === 0 && !sending) {
        content = request.text;
        void send();
        return;
      }
      const spaced = content === "" || /\s$/.test(content) ? content : `${content} `;
      content = `${spaced}${request.text}`;
      void tick().then(() => {
        field?.focus();
        field?.setSelectionRange(content.length, content.length);
      });
    });
  });

  onDestroy(() => {
    clearUploads(true);
  });
</script>

<svelte:window
  ondragenter={onWindowDragEnter}
  ondragover={onWindowDragOver}
  ondragleave={onWindowDragLeave}
  ondrop={onWindowDrop}
/>

{#if windowDrag}
  {#await import("./DropOverlay.svelte") then overlay}
    <overlay.default place={dropPlace} immediate={dropNow} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

<form
  class="composer"
  class:dragging
  class:compact
  data-rcord-protected="compose"
  data-rcord-target={placeholder}
  bind:this={composerForm}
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
    {#await import("./ComposerUploads.svelte") then listed}
      <listed.default
        {uploads}
        onannotate={(key: number, file: File) => (annotating = { key, file })}
        onspoiler={(key: number, spoiler: boolean) => {
          const found = uploads.find((entry) => entry.key === key);
          if (found !== undefined) {
            found.spoiler = spoiler;
            carrySpoiler(found.transfer, spoiler);
          }
        }}
        onsensitive={(key: number, sensitive: boolean) => {
          const found = uploads.find((entry) => entry.key === key);
          if (found !== undefined) {
            found.sensitive = sensitive;
          }
        }}
        onremove={removeUpload}
        sealed={uploader !== undefined}
      />
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Aperçu des pièces jointes indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {/if}

  <div class="plugin-slot" data-plugin-slot="replies" data-conversation={nativeContext().channelId ?? nativeContext().dmId ?? ""}></div>
  {#if notice}
    <p class="notice" role="alert" data-testid="composer-notice">{notice}</p>
  {/if}
  {#if schedulePlace !== null && (waitingHere > 0 || schedulePicking)}
    {#await import("./ScheduleBar.svelte") then loaded}
      <loaded.default
        place={schedulePlace}
        count={waitingHere}
        picking={schedulePicking}
        excerpt={content.trim().slice(0, 280)}
        onpick={confirmSchedule}
        onclose={closeSchedule}
      />
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Programmation indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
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
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Sélecteur d'emoji indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {/if}

  {#if gifOpen}
    {#await import("./GifStickerPicker.svelte") then picked}
      <picked.default
        {discreet}
        canAttach={attachable}
        stickers={onsticker !== undefined}
        onfile={(file: File) => void sendFilesNow([file])}
        onattach={(file: File) => {
          addFiles([file]);
          field?.focus();
        }}
        canQueue={uploads.length < ATTACHMENTS_PER_MESSAGE}
        onsticker={(stickerId: Id) => {
          gifOpen = false;
          void onsticker?.(stickerId);
        }}
        onclose={() => {
          gifOpen = false;
          field?.focus();
        }}
      />
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Sélecteur de GIF et d'autocollants indisponible hors ligne : reconnectez-vous puis réessayez.</p>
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
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Création de sondage indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {/if}

  {#if annotating !== null}
    {#await import("./WhiteboardModal.svelte") then loaded}
      <loaded.default image={annotating.file} author={owner ?? "moi"} onsend={sendAnnotation} onclose={() => (annotating = null)} />
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Dessin indisponible hors ligne : reconnectez-vous puis réessayez.</p>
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
    {:catch}
      <p class="notice" role="alert" data-testid="lazy-offline">Enregistrement vocal indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {/if}

  <div class="row">
    {#if native !== null || (slash !== null && commandGuild !== null)}
      {#await import("./SlashMenu.svelte") then loaded}
        <loaded.default
          bind:this={slashMenu}
          guildId={commandGuild}
          channelId={commandChannel}
          {content}
          {binding}
          onpick={(text: string, chosen: NativeBinding | null) => {
            content = text;
            binding = chosen;
            void placeCaret(text.length);
          }}
        />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    {/if}
    {#if suggestions.length > 0}
      {#await import("./SuggestionList.svelte") then listed}
        <listed.default {suggestions} active={activeIndex} onchoose={(suggestion: Suggestion) => void choose(suggestion)} />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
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
      title={`Joindre un fichier (jusqu'à ${formatBytes(fileLimit)})`}
      aria-label="Joindre un fichier"
      disabled={!attachable || uploads.length >= ATTACHMENTS_PER_MESSAGE}
      onclick={() => picker?.click()}
    >
      <Icon name="paperclip" size={20} />
    </button>
    <textarea
      use:formatField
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
      class="icon-button attach more"
      class:active={moreOpen}
      bind:this={moreToggle}
      title="Plus d'actions"
      aria-label={schedulable
        ? "Plus d'actions : emoji, GIF, aperçu, message vocal, dessin, activité, sondage, programmation, silencieux, éphémère"
        : "Plus d'actions : emoji, GIF, aperçu, message vocal, dessin, activité, sondage, silencieux, éphémère"}
      aria-haspopup="true"
      aria-expanded={moreOpen}
      aria-controls={extrasId}
      data-testid="composer-more"
      onclick={() => (moreOpen = !moreOpen)}
    >
      <Icon name="plus" size={20} />
    </button>
    <div
      class="extras"
      class:open={moreOpen}
      id={extrasId}
      role="group"
      aria-label="Actions du message"
      data-testid="composer-extras"
      use:dismissable={{ active: moreOpen, onclose: closeMore, outside: true, anchors: () => [moreToggle ?? null] }}
    >
    <button
      type="button"
      class="icon-button attach"
      class:active={pickerOpen}
      title="Emojis"
      aria-label="Choisir un emoji"
      aria-expanded={pickerOpen}
      disabled={disabled}
      data-testid="emoji-button"
      onclick={() => {
        moreOpen = false;
        togglePicker();
      }}
    >
      <Icon name="smile" size={20} />
    </button>
    <button
      type="button"
      class="icon-button attach gif"
      class:active={gifOpen}
      title="GIF et autocollants"
      aria-label="Choisir un GIF ou un autocollant"
      aria-expanded={gifOpen}
      disabled={disabled || (!attachable && onsticker === undefined)}
      data-testid="gif-button"
      onclick={() => {
        moreOpen = false;
        gifOpen = !gifOpen;
      }}
    >
      GIF
    </button>
    <button
      type="button"
      class="icon-button attach"
      title="Aperçu du rendu Markdown"
      aria-label="Afficher l'aperçu du rendu Markdown du message"
      disabled={disabled}
      data-testid="composer-preview"
      onclick={() => {
        moreOpen = false;
        if (field !== undefined) {
          previewMarkdown(field);
        }
      }}
    >
      <Icon name="eye" size={20} />
    </button>
    <button
      type="button"
      class="icon-button attach"
      class:active={recording}
      title="Message vocal"
      aria-label="Enregistrer un message vocal"
      disabled={!attachable || recording || voiceBusy}
      data-testid="voice-button"
      onclick={() => {
        moreOpen = false;
        void startRecording();
      }}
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
      onclick={() => {
        moreOpen = false;
        annotating = { key: null, file: null };
      }}
    >
      <Icon name="pencil" size={20} />
    </button>
    {#if onactivity}
      <button
        type="button"
        class="icon-button attach"
        title="Activités"
        aria-label="Lancer une activité"
        aria-haspopup="dialog"
        disabled={disabled}
        data-testid="activity-button"
        onclick={() => {
          moreOpen = false;
          onactivity();
        }}
      >
        <Icon name="gamepad" size={20} />
      </button>
    {/if}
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
        onclick={() => {
          moreOpen = false;
          pollOpen = true;
        }}
      >
        <Icon name="poll" size={20} />
      </button>
    {/if}
    {#if schedulable}
      <button
        type="button"
        class="icon-button attach"
        title="Programmer l'envoi"
        aria-label="Programmer l'envoi"
        aria-haspopup="dialog"
        disabled={disabled || sending || recording}
        data-testid="schedule-button"
        onclick={openSchedule}
      >
        <Icon name="clock" size={20} />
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
        {:catch}
          <p class="notice" role="alert" data-testid="lazy-offline">Choix de la durée indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      {/if}
    </div>
    {/if}
    </div>
    <button
      type="submit"
      class="send"
      title={schedulable ? "Envoyer (clic droit ou appui long : programmer l'envoi)" : "Envoyer"}
      disabled={!sendable}
      aria-keyshortcuts={schedulable ? "Shift+F10" : undefined}
      data-testid="composer-send"
      onpointerdown={onSendPress}
      onpointerup={releasePress}
      onpointerleave={releasePress}
      onpointercancel={releasePress}
      onclick={onSendClick}
      oncontextmenu={onSendMenu}
    >
      <Icon name="send" size={18} />
      <span class="sr-only">Envoyer</span>
    </button>
  </div>
</form>

<style>
  .plugin-slot {
    display: contents;
  }
  .composer {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 16px 16px;
  }
  .composer::after {
    position: absolute;
    top: -7px;
    left: 28px;
    max-width: calc(100% - 56px);
    margin: 0;
  }
  .composer.dragging .row {
    border-style: dashed;
    border-color: var(--brand);
  }
  .gif {
    min-width: 34px;
    font-size: 0.6875rem;
    font-weight: 800;
    letter-spacing: 0.02em;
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
  textarea::placeholder {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .extras {
    display: contents;
  }
  .more {
    display: none;
  }
  .compact .more {
    display: inline-flex;
  }
  .compact .extras {
    position: absolute;
    right: 0;
    bottom: calc(100% + 6px);
    left: 0;
    z-index: 5;
    display: none;
    flex-wrap: wrap;
    gap: 4px;
    box-sizing: border-box;
    padding: 6px;
    border: 1px solid var(--border-muted);
    border-radius: 12px;
    background-color: var(--bg-floating, var(--bg-input));
    box-shadow: var(--shadow-md);
  }
  .compact .extras.open {
    display: flex;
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

  @media (max-width: 767px) {
    .composer {
      padding: 0 8px 8px;
    }
    .row {
      align-items: center;
      padding: 2px;
    }
    textarea {
      flex: 1 1 auto;
      width: 100%;
      min-width: 6rem;
    }
    .attach,
    .send {
      flex: none;
      width: 44px;
      height: 44px;
    }
  }
</style>
