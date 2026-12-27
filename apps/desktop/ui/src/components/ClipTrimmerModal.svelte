<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { clipCards } from "../lib/clipState";
  import { askedPermitFor, permitFor, shelf } from "../lib/clips/control";
  import { GIF_MAX_MS } from "../lib/clips/gif";
  import { levels } from "../lib/clips/mix";
  import { SOUND_KEY, drawThumbnails, mixDraft, renderClip, renderGif, usedVoices } from "../lib/clips/render";
  import type { AskedPermit, Gains, Permit, RenderedClip } from "../lib/clips/render";
  import { COMMENT_MAX, TITLE_MAX, chooseSaveSlot, clipFileName } from "../lib/clips/share";
  import type { ClipFile } from "../lib/clips/share";
  import { clock, moveHandle } from "../lib/clips/timeline";
  import type { Range } from "../lib/clips/timeline";
  import { escapeLayer } from "../lib/escapeStack";
  import { displayName } from "../lib/format";
  import { DESKTOP } from "../lib/platform";
  import { app, findUser } from "../lib/store";
  import ClipList from "./ClipList.svelte";
  import ClipShare from "./ClipShare.svelte";
  import ClipTimeline from "./ClipTimeline.svelte";
  import Icon from "./Icon.svelte";

  type Props = { id: number; onclose: () => void };

  type Format = "webm" | "gif";

  const BARS = 120;
  const REBUILD_MS = 150;
  const STEP_MS = 100;
  const LEAP_MS = 1_000;
  const GONE = "Ce clip n'est plus disponible : son auteur a retiré son accord ou quitté le vocal, la connexion a été interrompue, ou bien vous avez vous-même changé de salon.";

  let { id, onclose }: Props = $props();

  const opened = untrack(() => shelf.find(id));
  const duration = opened?.duration ?? 0;

  let range = $state<Range>({ start: 0, end: duration });
  let playhead = $state(0);
  let playing = $state(false);
  let gains = $state<Record<string, number>>({});
  let bars = $state<number[]>([]);
  let title = $state("");
  let comment = $state("");
  let format = $state<Format>("webm");
  let view = $state<"edit" | "share">("edit");
  let video = $state<HTMLVideoElement | null>(null);
  let ready = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let saving = $state(false);
  let sending = $state(false);
  let confirming = $state(false);
  let url: string | null = null;
  let canvases: HTMLCanvasElement[] = [];
  let painted = false;
  let build = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let frame = 0;
  let known: string[] | null = null;

  const card = $derived($clipCards.find((entry) => entry.id === id) ?? null);
  const sources = $derived(card === null ? [] : [...(card.sound ? [SOUND_KEY] : []), ...card.voices]);
  const signature = $derived(JSON.stringify([sources, gains]));
  const refusal = $derived.by(() => {
    void $app;
    return card === null ? null : permitNow();
  });
  const length = $derived(range.end - range.start);
  const exported = $derived(format === "gif" ? Math.min(length, GIF_MAX_MS) : length);
  const weight = $derived.by(() => {
    const draft = card === null ? null : shelf.find(id);
    const kept = draft?.video.filter((chunk) => chunk.at >= range.start && chunk.at < range.end) ?? [];
    return kept.reduce((sum, chunk) => sum + chunk.data.byteLength, 0) + (sources.length > 0 ? length * 16 : 0);
  });

  function nameOf(userId: Id): string {
    return userId === $app.user?.id ? "Votre voix" : `Voix de ${$app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId)}`;
  }

  function usedBy(chosen: Gains): Id[] {
    const draft = shelf.find(id);
    return draft === null ? [] : usedVoices(draft, chosen);
  }

  function permitOf(chosen: Gains): Permit {
    const used = usedBy(chosen);
    return () => permitFor(id, used);
  }

  function permitNow(): string | null {
    return permitOf(gains)();
  }

  function dropPreview(): void {
    build += 1;
    pause();
    ready = false;
    if (video !== null) {
      video.removeAttribute("src");
      video.load();
    }
    if (url !== null) {
      URL.revokeObjectURL(url);
      url = null;
    }
  }

  async function rebuild(): Promise<void> {
    const draft = shelf.find(id);
    if (draft === null) {
      return;
    }
    const token = build;
    const chosen = { ...gains };
    try {
      const rendered = await renderClip(draft, { start: 0, end: draft.duration }, chosen, false, permitOf(chosen));
      if (token !== build || video === null) {
        return;
      }
      url = URL.createObjectURL(rendered.blob);
      video.src = url;
      video.currentTime = playhead / 1_000;
      const mixed = mixDraft(draft, chosen, { start: 0, end: draft.duration });
      bars = mixed === null ? [] : levels(mixed, BARS);
      failure = null;
      ready = true;
    } catch (caught) {
      if (token === build && permitNow() === null) {
        failure = caught instanceof Error ? caught.message : "L'aperçu n'a pas pu être préparé.";
      }
    }
  }

  function schedule(): void {
    if (timer !== null) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => {
      timer = null;
      void rebuild();
    }, REBUILD_MS);
  }

  $effect(() => {
    const wanted = signature;
    const blocked = refusal !== null;
    const gone = card === null;
    untrack(() => {
      dropPreview();
      const present = sources;
      const missing = known?.filter((source) => !present.includes(source)) ?? [];
      known = present;
      if (missing.length > 0 && !gone) {
        notice = "Une voix vient d'être effacée de ce clip : son accord a été retiré, ou la connexion a été interrompue.";
        bars = [];
      }
      if (gone) {
        eraseThumbnails();
      }
      if (gone || blocked || wanted === "") {
        return;
      }
      schedule();
      paintThumbnails();
    });
  });

  function eraseThumbnails(): void {
    bars = [];
    for (const canvas of canvases) {
      canvas.width = 0;
    }
    canvases = [];
  }

  function paintThumbnails(): void {
    const draft = shelf.find(id);
    if (painted || draft === null || canvases.length === 0) {
      return;
    }
    painted = true;
    void drawThumbnails(draft, canvases, permitOf({})).catch(() => {
      painted = false;
    });
  }

  function onthumbnails(next: HTMLCanvasElement[]): void {
    canvases = next;
    if (refusal === null) {
      paintThumbnails();
    }
  }

  function follow(): void {
    cancelAnimationFrame(frame);
    if (video === null || !playing) {
      return;
    }
    playhead = video.currentTime * 1_000;
    if (playhead >= range.end || video.ended) {
      pause();
      seek(range.end);
      return;
    }
    frame = requestAnimationFrame(follow);
  }

  function pause(): void {
    playing = false;
    cancelAnimationFrame(frame);
    video?.pause();
  }

  function play(): void {
    if (video === null || !ready) {
      return;
    }
    if (playhead < range.start || playhead >= range.end - 50) {
      seek(range.start);
    }
    playing = true;
    video.play().then(follow, () => {
      playing = false;
      failure = "La lecture a été refusée par le navigateur : appuyez de nouveau sur Lecture.";
    });
  }

  function toggle(): void {
    if (playing) {
      pause();
    } else {
      play();
    }
  }

  function seek(at: number): void {
    playhead = Math.min(duration, Math.max(0, at));
    if (video !== null && ready) {
      video.currentTime = playhead / 1_000;
    }
  }

  function setRange(next: Range): void {
    pause();
    range = next;
    notice = null;
  }

  function onKey(event: KeyboardEvent): void {
    const target = event.target as HTMLElement | null;
    const typing = target?.closest("input, textarea, [contenteditable], [role=listbox], [role=combobox]") != null;
    if (event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey || typing || card === null || view !== "edit") {
      return;
    }
    const pressing = target?.closest("button") != null;
    const step = event.shiftKey ? LEAP_MS : STEP_MS;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    if (key === " " && !pressing) {
      toggle();
    } else if (key === "k") {
      toggle();
    } else if (key === "i") {
      setRange(moveHandle(range, "start", playhead, duration));
    } else if (key === "o") {
      setRange(moveHandle(range, "end", playhead, duration));
    } else if (key === "ArrowLeft") {
      seek(playhead - step);
    } else if (key === "ArrowRight") {
      seek(playhead + step);
    } else if (key === "Home") {
      seek(range.start);
    } else if (key === "End") {
      seek(range.end);
    } else {
      return;
    }
    event.preventDefault();
  }

  async function render(permit: Permit): Promise<RenderedClip> {
    const draft = shelf.find(id);
    if (draft === null) {
      throw new Error(GONE);
    }
    const wanted = { ...range };
    return format === "gif" ? renderGif(draft, wanted, permit) : renderClip(draft, wanted, { ...gains }, true, permit);
  }

  function exportPermits(): { permit: Permit; ask: AskedPermit } {
    const used = usedBy(format === "gif" ? Object.fromEntries(sources.map((source) => [source, 0])) : { ...gains });
    return { permit: () => permitFor(id, used), ask: () => askedPermitFor(id, used) };
  }

  async function prepare(): Promise<{ file: ClipFile; permit: Permit; ask: AskedPermit }> {
    const { permit, ask } = exportPermits();
    const rendered = await render(permit);
    const name = clipFileName(title, card?.takenAt ?? Date.now(), format);
    return { file: { blob: rendered.blob, name, title, comment }, permit, ask };
  }

  async function save(): Promise<void> {
    if (saving || card === null) {
      return;
    }
    saving = true;
    failure = null;
    notice = null;
    pause();
    try {
      const { permit, ask } = exportPermits();
      const name = clipFileName(title, card.takenAt, format);
      const slot = await chooseSaveSlot(name, DESKTOP, permit, ask);
      if (slot === null) {
        return;
      }
      const rendered = await render(permit);
      await slot.write(rendered.blob);
      notice = `« ${name} » a été enregistré sur cet appareil (${clock(rendered.durationMs)}).`;
    } catch (caught) {
      failure = caught instanceof Error && caught.message !== "" ? caught.message : "Le clip n'a pas pu être enregistré.";
    } finally {
      saving = false;
    }
  }

  function remove(): void {
    if (!confirming) {
      confirming = true;
      return;
    }
    shelf.remove(id);
    onclose();
  }

  function leave(): void {
    if (sending) {
      return;
    }
    if (view === "share") {
      view = "edit";
      return;
    }
    onclose();
  }

  function share(): void {
    pause();
    notice = null;
    failure = null;
    view = "share";
  }

  onMount(() => {
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  onDestroy(() => {
    if (timer !== null) {
      clearTimeout(timer);
    }
    dropPreview();
    eraseThumbnails();
  });
</script>

<div class="ui-overlay" use:escapeLayer={leave}>
  <button type="button" class="ui-backdrop" aria-label="Fermer" tabindex="-1" onclick={leave}></button>
  <div class="ui-dialog panel" role="dialog" aria-modal="true" aria-labelledby="clip-title" data-testid="clip-editor" use:focusTrap>
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="clip" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="clip-title">{view === "share" ? "Envoyer le clip" : "Éditer le clip"}</h2>
        <p class="ui-dialog-subtitle">Tout reste sur cet appareil jusqu'à ce que vous l'envoyiez.</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" disabled={sending} data-testid="clip-close" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if card === null}
      <div class="ui-dialog-body">
        <p class="ui-alert warning" role="alert" data-testid="clip-gone">{GONE}</p>
        <ClipList current={id} />
      </div>
    {:else}
      <div class="ui-dialog-body body">
        <div class="main">
          <div class="screen" data-testid="clip-preview" data-ready={ready}>
            <video bind:this={video} playsinline preload="auto" aria-label="Aperçu du clip" onended={() => pause()}>
              <track kind="captions" />
            </video>
            {#if !ready}
              <p class="cover" role="status">{refusal ?? failure ?? "Préparation de l'aperçu…"}</p>
            {/if}
          </div>
          <div class="transport">
            <button
              type="button"
              class="icon-button tonal"
              title={playing ? "Pause (Espace)" : "Lecture (Espace)"}
              data-testid="clip-play"
              aria-pressed={playing}
              disabled={!ready}
              onclick={toggle}
            >
              <Icon name={playing ? "pause" : "play"} size={18} />
              <span class="sr-only">{playing ? "Pause" : "Lecture"}</span>
            </button>
            <span class="time" data-testid="clip-time">{clock(playhead)}</span>
            <span class="spacer"></span>
            <button type="button" class="button-quiet ui-compact" title="Commencer ici (I)" data-testid="clip-mark-start" onclick={() => setRange(moveHandle(range, "start", playhead, duration))}>
              Début ici
            </button>
            <button type="button" class="button-quiet ui-compact" title="Finir ici (O)" data-testid="clip-mark-end" onclick={() => setRange(moveHandle(range, "end", playhead, duration))}>
              Fin ici
            </button>
          </div>
          <ClipTimeline
            {duration}
            {range}
            {playhead}
            {bars}
            limit={format === "gif" ? GIF_MAX_MS : null}
            onrange={setRange}
            onseek={(at) => {
              pause();
              seek(at);
            }}
            {onthumbnails}
          />
          <p class="ui-hint selection" data-testid="clip-selection" data-start={Math.round(range.start)} data-end={Math.round(range.end)}>
            De {clock(range.start)} à {clock(range.end)} · {clock(length)} gardées, le reste n'est ni enregistré ni envoyé.
          </p>
          <p class="ui-hint keys">
            <kbd>Espace</kbd> lecture · <kbd>I</kbd> <kbd>O</kbd> début et fin · <kbd>←</kbd> <kbd>→</kbd> 0,1 s, avec <kbd>Maj</kbd> 1 s
          </p>
        </div>

        <div class="side">
          {#if view === "share"}
            <ClipShare {prepare} {refusal} bind:busy={sending} onback={() => (view = "edit")} />
          {:else}
            <fieldset class="group">
              <legend class="ui-form-label">Format</legend>
              <label class="choice">
                <input type="radio" name="clip-format" value="webm" checked={format === "webm"} data-testid="clip-format-webm" onchange={() => (format = "webm")} />
                <span>Vidéo avec le son <span class="faint">WebM</span></span>
              </label>
              <label class="choice">
                <input type="radio" name="clip-format" value="gif" checked={format === "gif"} data-testid="clip-format-gif" onchange={() => (format = "gif")} />
                <span>Boucle muette <span class="faint">GIF, 6 s au plus</span></span>
              </label>
            </fieldset>
            {#if sources.length > 0}
              <fieldset class="group" disabled={format === "gif"} data-testid="clip-sources">
                <legend class="ui-form-label">Pistes du clip</legend>
                {#each sources as source (source)}
                  <label class="choice">
                    <input
                      type="checkbox"
                      checked={(gains[source] ?? 1) > 0}
                      data-testid="clip-source"
                      data-source={source}
                      onchange={(event) => (gains = { ...gains, [source]: event.currentTarget.checked ? 1 : 0 })}
                    />
                    <span>{source === SOUND_KEY ? "Son du partage" : nameOf(source)}</span>
                  </label>
                {/each}
              </fieldset>
            {:else}
              <p class="ui-hint" data-testid="clip-silent">Clip sans son : aucune voix accordée ni son de partage isolé pendant ce passage.</p>
            {/if}
            <div class="words" data-rcord-protected="compose" data-rcord-target="Visible de qui reçoit ce clip">
              <label class="ui-form-label">
                Titre
                <input class="ui-field" type="text" maxlength={TITLE_MAX} placeholder="Facultatif" data-testid="clip-title-field" bind:value={title} />
              </label>
              <label class="ui-form-label">
                Commentaire
                <textarea class="ui-field" rows="2" maxlength={COMMENT_MAX} placeholder="Facultatif" data-testid="clip-comment-field" bind:value={comment}></textarea>
              </label>
            </div>
            {#if $clipCards.length > 1}
              <details class="others">
                <summary>Clips de cette session ({$clipCards.length})</summary>
                <ClipList current={id} />
              </details>
            {/if}
          {/if}
          {#if notice !== null}
            <p class="ui-alert success" role="status" data-testid="clip-notice">{notice}</p>
          {/if}
          {#if failure !== null && view === "edit"}
            <p class="ui-alert danger" role="alert" data-testid="clip-error">{failure}</p>
          {/if}
          {#if refusal !== null && view === "edit"}
            <p class="ui-alert warning" role="status" data-testid="clip-blocked">{refusal}</p>
          {/if}
        </div>
      </div>
      {#if view === "edit"}
        <footer class="ui-dialog-foot foot">
          <button type="button" class={confirming ? "button-danger" : "button-quiet"} data-testid="clip-delete" onblur={() => (confirming = false)} onclick={remove}>
            {confirming ? "Confirmer la suppression" : "Supprimer"}
          </button>
          <span class="size" data-testid="clip-size">{clock(exported)}{format === "webm" ? ` · environ ${(weight / 1_048_576).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Mo` : ""}</span>
          <button type="button" class="button-secondary" data-testid="clip-save-local" disabled={saving || refusal !== null} onclick={() => void save()}>
            <Icon name="download" size={16} />
            <span>{saving ? "Enregistrement…" : "Enregistrer"}</span>
          </button>
          <button type="button" class="button-primary" data-testid="clip-share-open" disabled={saving || refusal !== null} onclick={share}>
            <Icon name="send" size={16} />
            <span>Envoyer…</span>
          </button>
        </footer>
      {/if}
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(980px, 100%);
  }
  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    gap: 16px;
    overflow-y: auto;
  }
  .main,
  .side,
  .words {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .screen {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-media-bg);
    aspect-ratio: 16 / 9;
  }
  .screen video {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .cover {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    margin: 0;
    padding: 16px;
    background-color: var(--rcord-media-bg);
    color: var(--rcord-stage-text);
    font-size: var(--rcord-font-size-md);
    text-align: center;
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .time {
    color: var(--rcord-text-strong);
    font-variant-numeric: tabular-nums;
  }
  .spacer {
    flex: 1;
  }
  .selection {
    font-variant-numeric: tabular-nums;
  }
  .selection,
  .keys {
    margin: 0;
  }
  kbd {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    font: inherit;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .group:disabled {
    opacity: 0.6;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-base);
    cursor: pointer;
  }
  .choice > span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .faint {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  textarea {
    resize: vertical;
  }
  .others summary {
    display: flex;
    align-items: center;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-md);
    cursor: pointer;
  }
  .foot {
    flex-wrap: wrap;
  }
  .size {
    flex: 1;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  @media (max-width: 767px) {
    .body {
      display: flex;
      flex-direction: column;
    }
    .keys {
      display: none;
    }
    .size {
      flex-basis: 100%;
      order: -1;
    }
  }
</style>
