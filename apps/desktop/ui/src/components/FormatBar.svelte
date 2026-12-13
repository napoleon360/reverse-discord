<script lang="ts">
  import { onMount, tick } from "svelte";
  import { applyEdit, overLimitText } from "../lib/formatHost";
  import { draftContext } from "../lib/draftContext";
  import { caretPoint, placeBar } from "../lib/formatGeometry";
  import { selectionOf, shortcutText } from "../lib/formatKeys";
  import type { FieldKind, FormatTarget } from "../lib/formatKeys";
  import { BIO_MARKS, INLINE_MARKS, MARK_INFO, TITLE_MARKS, cleanLinkLabel, cleanLinkUrl, linkEdit, markActive, toggleMark } from "../lib/formatMarks";
  import type { MarkId } from "../lib/formatMarks";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { field: FormatTarget; kind: FieldKind; onclose: (dismiss: boolean) => void };

  let { field, kind, onclose }: Props = $props();

  const WIDE_MARKS: readonly MarkId[] = ["bold", "italic", "underline", "strike", "code", "codeblock", "quote", "spoiler"];
  const WIDE_MORE: readonly MarkId[] = ["heading1", "heading2", "heading3", "subtext"];
  const NARROW_MARKS: readonly MarkId[] = ["bold", "italic", "underline", "strike"];
  const NARROW_MORE: readonly MarkId[] = ["spoiler", "code", "codeblock", "quote", "heading1", "heading2", "heading3", "subtext"];
  const NARROW_INLINE_MORE: readonly MarkId[] = ["code", "spoiler"];
  const NARROW_TITLE_MARKS: readonly MarkId[] = ["italic", "underline", "strike", "code"];
  const NARROW_TITLE_MORE: readonly MarkId[] = ["spoiler"];

  function marksFor(shape: FieldKind, small: boolean): { primary: readonly MarkId[]; extra: readonly MarkId[] } {
    if (shape === "bio") {
      return { primary: BIO_MARKS, extra: [] };
    }
    if (shape === "title") {
      return small ? { primary: NARROW_TITLE_MARKS, extra: NARROW_TITLE_MORE } : { primary: TITLE_MARKS, extra: [] };
    }
    if (shape === "inline") {
      return small ? { primary: NARROW_MARKS, extra: NARROW_INLINE_MORE } : { primary: INLINE_MARKS, extra: [] };
    }
    return small ? { primary: NARROW_MARKS, extra: NARROW_MORE } : { primary: WIDE_MARKS, extra: WIDE_MORE };
  }
  const MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
  const NARROW = typeof matchMedia === "function" ? matchMedia("(max-width: 767px)") : null;
  const COARSE = typeof matchMedia === "function" ? matchMedia("(pointer: coarse)") : null;
  const ids = $props.id();

  let bar = $state<HTMLDivElement | null>(null);
  let start = $state(0);
  let end = $state(0);
  let value = $state("");
  let narrow = $state(NARROW?.matches === true);
  let touch = $state(COARSE?.matches === true);
  let mode = $state<"marks" | "link" | "preview">("marks");
  let more = $state(false);
  let left = $state(-9999);
  let top = $state(-9999);
  let linkLabel = $state("");
  let linkUrl = $state("");
  let linkTried = $state(false);
  let notice = $state<string | null>(null);
  let labelField = $state<HTMLInputElement | null>(null);
  let urlField = $state<HTMLInputElement | null>(null);

  const marks = $derived(marksFor(kind, narrow));
  const primary = $derived(marks.primary);
  const extra = $derived(marks.extra);
  const shown = $derived(more ? [...primary, ...extra] : primary);
  const labelOk = $derived(cleanLinkLabel(linkLabel) !== null);
  const urlOk = $derived(cleanLinkUrl(linkUrl) !== null);

  function shortcut(keys: string | null): string {
    return keys === null ? "" : ` (${shortcutText(keys, MAC)})`;
  }

  function active(mark: MarkId): boolean {
    return start !== end && markActive(value, start, end, mark);
  }

  function read(): void {
    if (field.value !== value) {
      notice = null;
    }
    ({ start, end } = selectionOf(field));
    value = field.value;
  }

  async function place(): Promise<void> {
    await tick();
    if (bar === null || !field.isConnected) {
      return;
    }
    const rect = field.getBoundingClientRect();
    const placed = placeBar(
      rect,
      caretPoint(field, Math.min(start, end)),
      caretPoint(field, Math.max(start, end)),
      { width: bar.offsetWidth, height: bar.offsetHeight },
      { width: window.innerWidth, height: window.innerHeight },
      touch,
    );
    left = placed.left;
    top = placed.top;
  }

  function sync(): void {
    if (mode === "link" && document.activeElement === field) {
      mode = "marks";
    }
    read();
    void place();
  }

  function refocus(target: EventTarget | null): void {
    if (target instanceof HTMLElement && bar?.contains(target)) {
      target.focus({ preventScroll: true });
    }
  }

  export function warn(text: string): void {
    notice = text;
    void place();
  }

  function apply(mark: MarkId, event: MouseEvent): void {
    const from = event.currentTarget;
    const fromKeyboard = event.detail === 0;
    const selection = selectionOf(field);
    const done = applyEdit(field, toggleMark(field.value, selection.start, selection.end, mark));
    notice = done ? null : overLimitText(field);
    read();
    void place();
    if (fromKeyboard) {
      refocus(from);
    }
  }

  export function focusFirst(): void {
    void tick().then(() => bar?.querySelector<HTMLButtonElement>("button")?.focus());
  }

  export function openLink(): void {
    read();
    const selected = value.slice(Math.min(start, end), Math.max(start, end));
    const asUrl = cleanLinkUrl(selected);
    linkLabel = asUrl === null ? selected.replace(/\s+/g, " ").trim() : "";
    linkUrl = asUrl ?? "";
    linkTried = false;
    mode = "link";
    void tick().then(() => {
      (linkLabel === "" ? labelField : urlField)?.focus();
      void place();
    });
  }

  function insertLink(event: SubmitEvent): void {
    event.preventDefault();
    linkTried = true;
    const edit = linkEdit(Math.min(start, end), Math.max(start, end), linkLabel, linkUrl);
    if (edit === null) {
      (labelOk ? urlField : labelField)?.focus();
      return;
    }
    if (!applyEdit(field, edit)) {
      notice = overLimitText(field);
      return;
    }
    mode = "marks";
    onclose(false);
  }

  function backToField(): void {
    field.focus({ preventScroll: true });
    field.setSelectionRange(start, end);
  }

  export function openPreview(): void {
    read();
    mode = "preview";
    void place();
  }

  export function previewing(): boolean {
    return mode === "preview";
  }

  function togglePreview(): void {
    read();
    mode = mode === "preview" ? "marks" : "preview";
    void place();
  }

  function cycleTab(event: KeyboardEvent): void {
    event.preventDefault();
    event.stopPropagation();
    const current = document.activeElement;
    if (mode === "link") {
      const items = Array.from(bar?.querySelectorAll<HTMLElement>("input, button:not([disabled])") ?? []);
      const index = items.findIndex((item) => item === current);
      items[(Math.max(index, 0) + (event.shiftKey ? -1 : 1) + items.length) % items.length]?.focus();
      return;
    }
    const panel = bar?.querySelector<HTMLElement>(".preview-close") ?? null;
    if (panel !== null && current === panel && event.shiftKey) {
      focusFirst();
      return;
    }
    if (panel !== null && current !== panel && !event.shiftKey) {
      panel.focus();
      return;
    }
    backToField();
  }

  export function escape(): void {
    if (mode !== "marks") {
      mode = "marks";
      focusFirst();
      void place();
      return;
    }
    backToField();
    onclose(true);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      escape();
      return;
    }
    if (event.key === "Tab") {
      cycleTab(event);
      return;
    }
    if (mode === "link" || (event.key !== "ArrowRight" && event.key !== "ArrowLeft" && event.key !== "Home" && event.key !== "End")) {
      return;
    }
    const buttons = Array.from(bar?.querySelectorAll<HTMLButtonElement>(".tools > button") ?? []);
    const index = buttons.findIndex((button) => button === document.activeElement);
    if (index === -1) {
      return;
    }
    event.preventDefault();
    const next =
      event.key === "Home"
        ? 0
        : event.key === "End"
          ? buttons.length - 1
          : (index + (event.key === "ArrowRight" ? 1 : -1) + buttons.length) % buttons.length;
    buttons[next]?.focus();
  }

  function keepSelection(event: MouseEvent): void {
    if (!(event.target instanceof HTMLInputElement)) {
      event.preventDefault();
    }
  }

  function stillHere(node: EventTarget | null): boolean {
    return node === field || (node instanceof Node && bar?.contains(node) === true);
  }

  function onFocusOut(event: FocusEvent): void {
    if (stillHere(event.relatedTarget)) {
      return;
    }
    requestAnimationFrame(() => {
      if (!stillHere(document.activeElement)) {
        onclose(false);
      }
    });
  }

  onMount(() => {
    read();
    void place();
    const onSelection = (): void => {
      if (document.activeElement === field) {
        sync();
      }
    };
    const onViewport = (): void => {
      narrow = NARROW?.matches === true;
      touch = COARSE?.matches === true;
      void place();
    };
    const host = bar;
    host?.addEventListener("mousedown", keepSelection);
    host?.addEventListener("keydown", onKey);
    host?.addEventListener("focusout", onFocusOut);
    document.addEventListener("selectionchange", onSelection);
    field.addEventListener("input", sync);
    field.addEventListener("scroll", onViewport);
    window.addEventListener("resize", onViewport);
    window.addEventListener("scroll", onViewport, true);
    const resized = typeof ResizeObserver === "function" ? new ResizeObserver(() => void place()) : null;
    if (host !== null) {
      resized?.observe(host);
    }
    let anchor = field.getBoundingClientRect();
    let frame = 0;
    const follow = (): void => {
      const box = field.getBoundingClientRect();
      if (box.top !== anchor.top || box.left !== anchor.left || box.width !== anchor.width) {
        anchor = box;
        void place();
      }
      frame = requestAnimationFrame(follow);
    };
    frame = requestAnimationFrame(follow);
    return () => {
      cancelAnimationFrame(frame);
      resized?.disconnect();
      host?.removeEventListener("mousedown", keepSelection);
      host?.removeEventListener("keydown", onKey);
      host?.removeEventListener("focusout", onFocusOut);
      document.removeEventListener("selectionchange", onSelection);
      field.removeEventListener("input", sync);
      field.removeEventListener("scroll", onViewport);
      window.removeEventListener("resize", onViewport);
      window.removeEventListener("scroll", onViewport, true);
    };
  });
</script>

<div
  bind:this={bar}
  class="format-bar"
  class:touch
  style:left={`${left}px`}
  style:top={`${top}px`}
  data-testid="format-bar"
>
  {#if mode === "link"}
    <form class="link" onsubmit={insertLink} aria-labelledby={`${ids}-link`} novalidate>
      <p class="link-title" id={`${ids}-link`}>Lien masqué</p>
      <label class="ui-form-label">
        Texte affiché
        <input
          bind:this={labelField}
          class="ui-field"
          type="text"
          maxlength="256"
          bind:value={linkLabel}
          aria-invalid={linkTried && !labelOk}
          aria-describedby={linkTried && !labelOk ? `${ids}-label-error` : undefined}
          data-testid="format-link-label"
        />
      </label>
      {#if linkTried && !labelOk}
        <p class="error" id={`${ids}-label-error`}>Saisissez un texte de 1 à 256 caractères, sans crochets.</p>
      {/if}
      <label class="ui-form-label">
        Adresse
        <input
          bind:this={urlField}
          class="ui-field"
          type="url"
          inputmode="url"
          maxlength="2048"
          placeholder="https://…"
          bind:value={linkUrl}
          aria-invalid={linkTried && !urlOk}
          aria-describedby={linkTried && !urlOk ? `${ids}-url-error` : undefined}
          data-testid="format-link-url"
        />
      </label>
      {#if linkTried && !urlOk}
        <p class="error" id={`${ids}-url-error`}>Saisissez une adresse https:// complète, sans espace ni parenthèse.</p>
      {/if}
      <div class="link-actions">
        <button type="button" class="button-quiet" onclick={() => { mode = "marks"; focusFirst(); void place(); }}>Annuler</button>
        <button type="submit" class="button-primary" data-testid="format-link-insert">Insérer le lien</button>
      </div>
    </form>
  {:else}
    <div class="tools" role="toolbar" aria-label="Mise en forme" aria-orientation="horizontal">
      {#each shown as mark (mark)}
        {@const info = MARK_INFO[mark]}
        <button
          type="button"
          class="tool"
          class:pressed={active(mark)}
          aria-pressed={active(mark)}
          aria-label={info.label}
          title={`${info.label}${shortcut(info.keys)}`}
          data-testid={`format-${mark}`}
          onclick={(event) => apply(mark, event)}
        >
          <span class={`glyph ${mark}`} aria-hidden="true">{info.icon}</span>
        </button>
      {/each}
      {#if kind !== "bio"}
        <button
          type="button"
          class="tool"
          aria-label="Lien masqué"
          title={`Lien masqué${shortcut("Ctrl+K")}`}
          data-testid="format-link"
          onclick={openLink}
        >
          <Icon name="link" size={16} />
        </button>
        {#if extra.length > 0}
          <button
            type="button"
            class="tool"
            aria-label={more ? "Moins de mises en forme" : "Plus de mises en forme"}
            aria-expanded={more}
            title={more ? "Moins de mises en forme" : "Plus de mises en forme"}
            data-testid="format-more"
            onclick={() => {
              more = !more;
              void place();
            }}
          >
            <Icon name={more ? "chevron-left" : "more"} size={16} />
          </button>
        {/if}
        <button
          type="button"
          class="tool"
          aria-label="Aperçu du rendu"
          aria-pressed={mode === "preview"}
          title={kind === "message" ? "Aperçu du rendu Markdown de tout le message" : "Aperçu du rendu Markdown du champ"}
          data-testid="format-preview"
          onclick={togglePreview}
        >
          <Icon name="eye" size={16} />
        </button>
      {/if}
    </div>
    {#if mode === "preview"}
      <div class="preview" role="region" aria-labelledby={`${ids}-preview`} data-testid="format-preview-panel">
        <div class="preview-head">
          <p class="preview-title" id={`${ids}-preview`}>Aperçu du rendu</p>
          <button type="button" class="preview-close" data-testid="format-preview-close" onclick={togglePreview}>Fermer l'aperçu</button>
        </div>
        {#if value.trim() === ""}
          <p class="ui-hint">Rien à prévisualiser pour l'instant.</p>
        {:else}
          {#await import("./EmbedMarkdown.svelte")}
            <p class="ui-hint">Chargement…</p>
          {:then loaded}
            <loaded.default text={value} context={draftContext($app)} inline={kind === "inline" || kind === "title"} />
          {:catch}
            <p class="ui-hint">Aperçu indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}
      </div>
    {/if}
  {/if}
  {#if notice !== null}
    <p class="error notice" role="status" data-testid="format-notice">{notice}</p>
  {/if}
</div>

<style>
  .format-bar {
    box-sizing: border-box;
    position: fixed;
    z-index: calc(var(--z-modal) + 15);
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: calc(100vw - 32px);
    padding: 4px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
    animation: format-in 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  @keyframes format-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .tool {
    display: inline-grid;
    place-items: center;
    min-width: 32px;
    height: 32px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-muted);
    font: inherit;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .tool:hover,
  .tool:focus-visible {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .tool.pressed,
  .tool[aria-pressed="true"],
  .tool[aria-expanded="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .touch .tool {
    min-width: 44px;
    height: 44px;
  }
  .glyph {
    font-size: 0.875rem;
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
  }
  .glyph.bold {
    font-weight: 800;
  }
  .glyph.italic {
    font-style: italic;
    font-family: Georgia, "Times New Roman", serif;
  }
  .glyph.underline {
    text-decoration: underline;
  }
  .glyph.strike {
    text-decoration: line-through;
  }
  .glyph.code,
  .glyph.codeblock {
    font-family: ui-monospace, Consolas, monospace;
    font-size: 0.75rem;
  }
  .glyph.spoiler {
    padding: 0 3px;
    border-radius: 3px;
    background-color: var(--bg-spoiler);
    color: var(--text-normal);
  }
  .link {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(320px, calc(100vw - 42px));
    padding: 6px;
  }
  .link-title {
    margin: 0;
    color: var(--text-strong);
    font-weight: 700;
  }
  .link-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .notice {
    box-sizing: border-box;
    max-width: min(420px, calc(100vw - 42px));
    padding: 2px 6px 4px;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  .preview-head {
    position: sticky;
    top: -8px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: -8px -10px 6px;
    padding: 6px 10px;
    background-color: var(--surface-raised);
  }
  .preview-title {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .preview-close {
    min-height: 28px;
    padding: 2px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-link, var(--text-accent));
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .preview-close:hover,
  .preview-close:focus-visible {
    background-color: var(--bg-selected);
  }
  .touch .preview-close {
    min-height: 44px;
  }
  .preview {
    box-sizing: border-box;
    width: min(420px, calc(100vw - 42px));
    max-height: 240px;
    padding: 8px 10px;
    overflow-y: auto;
    border-top: 1px solid var(--border-subtle);
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  @media (prefers-reduced-motion: reduce) {
    .format-bar {
      animation: none;
    }
  }
</style>
