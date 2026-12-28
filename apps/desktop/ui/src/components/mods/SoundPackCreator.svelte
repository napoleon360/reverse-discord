<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { SOUND_LABELS } from "../../lib/audio/soundCatalog";
  import type { SoundId } from "../../lib/audio/soundManifest";
  import { previewGain } from "../../lib/audio/soundPrefs";
  import { formatBytes } from "../../lib/format";
  import { DESCRIPTION_MAX, NAME_MAX, UNPACKED_MAX_BYTES, modSlug } from "../../lib/mods/modFormat";
  import { offerPublication } from "../../lib/mods/modsTab";
  import { SOUND_GROUPS, packVersionBump, soundIdFromFileName } from "../../lib/mods/packStack";
  import {
    SOUND_IDS,
    checkModBytes,
    downloadArchive,
    draftArchive,
    draftSoundFromFile,
    installSoundPack,
    newPackId,
    previewDraftSound,
    readDraft,
    saveDraft,
  } from "../../lib/mods/soundPacks";
  import type { DraftSound, ModCheck, PackDraft } from "../../lib/mods/soundPacks";
  import { app, previewSoundFx } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { initial: PackDraft | null; onsaved: (notice: { lead: string; name: string; tail: string }) => void };

  let { initial, onsaved }: Props = $props();

  const AUTOSAVE_MS = 400;
  const ACCEPT = ".ogg,.opus,.webm,.m4a,.mp4,.mp3,.wav,audio/*";

  let draft = $state<PackDraft>(blank(""));
  let ready = $state(false);
  let busy = $state<"save" | "export" | "publish" | null>(null);
  let rowBusy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<{ lead: string; name: string; tail: string } | null>(null);
  let rowErrors = $state<Record<string, string>>({});
  let normalizePreview = $state(true);
  let confirmReset = $state(false);
  let dragOver = $state<string | null>(null);
  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  const assigned = $derived(new Map(draft.sounds.map((sound) => [sound.soundId, sound])));
  const total = $derived(draft.sounds.reduce((sum, sound) => sum + sound.size, 0));
  const nameIssue = $derived(textIssue(draft.name, NAME_MAX, true, "Le nom"));
  const authorIssue = $derived(textIssue(draft.author, NAME_MAX, true, "L'auteur"));
  const descriptionIssue = $derived(textIssue(draft.description, DESCRIPTION_MAX, false, "La description"));
  const blocking = $derived(
    nameIssue ?? authorIssue ?? descriptionIssue ?? (draft.sounds.length === 0 ? "Ajoutez au moins un son." : null) ??
      (total > UNPACKED_MAX_BYTES ? "Le pack dépasse 15 Mo de sons." : null),
  );

  function blank(author: string): PackDraft {
    return { id: "draft", modId: "", name: "", author, version: "1.0.0", description: "", editing: null, sounds: [] };
  }

  function textIssue(value: string, max: number, required: boolean, label: string): string | null {
    const trimmed = value.trim();
    if (required && trimmed === "") {
      return `${label} est obligatoire.`;
    }
    if ([...trimmed].length > max) {
      return `${label} dépasse ${max} caractères.`;
    }
    for (const char of trimmed) {
      const code = char.codePointAt(0) ?? 0;
      if (code <= 0x1f || code === 0x7f || char === "<" || char === ">") {
        return `${label} contient un caractère refusé (< > ou caractère de contrôle).`;
      }
    }
    return null;
  }

  onMount(() => {
    void (async () => {
      const author = $app.user?.username ?? "";
      draft = initial ?? (await readDraft()) ?? blank(author);
      ready = true;
    })();
  });

  onDestroy(() => {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
      void saveDraft($state.snapshot(draft) as PackDraft).catch(() => undefined);
    }
  });

  function persist(): void {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
    }
    saveTimer = setTimeout(() => {
      saveTimer = null;
      void saveDraft($state.snapshot(draft) as PackDraft).catch(() => {
        error = "Le brouillon n'a pas pu être enregistré : l'espace de stockage du navigateur est peut-être plein.";
      });
    }, AUTOSAVE_MS);
  }

  function patch(next: Partial<PackDraft>): void {
    draft = { ...draft, ...next };
    notice = null;
    persist();
  }

  function setSound(sound: DraftSound): void {
    patch({ sounds: [...draft.sounds.filter((entry) => entry.soundId !== sound.soundId), sound] });
  }

  function dropSound(soundId: string): void {
    patch({ sounds: draft.sounds.filter((entry) => entry.soundId !== soundId) });
  }

  async function assign(file: File, soundId: string): Promise<void> {
    rowBusy = soundId;
    rowErrors = Object.fromEntries(Object.entries(rowErrors).filter(([key]) => key !== soundId));
    const outcome = await draftSoundFromFile(file, soundId);
    rowBusy = null;
    if (typeof outcome === "string") {
      rowErrors = { ...rowErrors, [soundId]: outcome };
      return;
    }
    setSound(outcome);
  }

  function pickFor(event: Event, soundId: string): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file !== null) {
      void assign(file, soundId);
    }
  }

  async function assignMany(files: readonly File[]): Promise<void> {
    const unknown: string[] = [];
    for (const file of files) {
      const soundId = soundIdFromFileName(file.name, SOUND_IDS);
      if (soundId === null) {
        unknown.push(file.name);
        continue;
      }
      await assign(file, soundId);
    }
    error =
      unknown.length === 0
        ? null
        : `${unknown.slice(0, 3).join(", ")}${unknown.length > 3 ? "…" : ""} : nom de fichier sans identifiant de son. Déposez ces fichiers sur la ligne du son voulu, ou nommez-les comme « chat.message.ogg ».`;
  }

  function pickMany(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const files = Array.from(input.files ?? []);
    input.value = "";
    void assignMany(files);
  }

  function onDragOver(event: DragEvent, key: string): void {
    if (event.dataTransfer?.types.includes("Files")) {
      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
      dragOver = key;
    }
  }

  function onDrop(event: DragEvent, soundId: string | null): void {
    event.preventDefault();
    event.stopPropagation();
    dragOver = null;
    const files = Array.from(event.dataTransfer?.files ?? []);
    if (files.length === 0) {
      return;
    }
    if (soundId === null) {
      void assignMany(files);
    } else {
      void assign(files[0], soundId);
    }
  }

  function listen(soundId: string): void {
    const sound = assigned.get(soundId);
    const level = previewGain($app.soundfx, soundId as SoundId);
    if (sound === undefined) {
      void previewSoundFx(soundId as SoundId);
      return;
    }
    void previewDraftSound(sound, level, normalizePreview).then((played) => {
      if (!played) {
        rowErrors = { ...rowErrors, [soundId]: "Lecture impossible : vérifiez que le volume n'est pas à zéro." };
      }
    });
  }

  function finalDraft(): PackDraft {
    const snapshot = $state.snapshot(draft) as PackDraft;
    const modId = snapshot.modId !== "" ? snapshot.modId : `local.${modSlug(snapshot.name)}.${newPackId().slice(0, 6)}`;
    return {
      ...snapshot,
      modId,
      name: snapshot.name.trim(),
      author: snapshot.author.trim(),
      description: snapshot.description.trim(),
      version: snapshot.editing !== null ? packVersionBump(snapshot.version) : snapshot.version,
    };
  }

  async function build(): Promise<{ archive: Uint8Array; ready: PackDraft; check: Extract<ModCheck, { ok: true }> } | null> {
    const ready = finalDraft();
    const archive = await draftArchive(ready);
    const check = await checkModBytes(archive);
    if (!check.ok) {
      error = check.message;
      return null;
    }
    return { archive, ready, check };
  }

  async function save(): Promise<void> {
    if (blocking !== null || busy !== null) {
      return;
    }
    busy = "save";
    error = null;
    try {
      const built = await build();
      if (built === null) {
        return;
      }
      const outcome = await installSoundPack(built.check.mod, built.check.analysis, "creator");
      if (!outcome.ok) {
        error = outcome.error;
        return;
      }
      if (saveTimer !== null) {
        clearTimeout(saveTimer);
        saveTimer = null;
      }
      await saveDraft(null).catch(() => undefined);
      const saved = outcome.replaced !== null
        ? { lead: "« ", name: built.ready.name, tail: ` » mis à jour en version ${built.ready.version} et activé.` }
        : { lead: "« ", name: built.ready.name, tail: " » enregistré et activé en tête de liste." };
      draft = blank(built.ready.author);
      onsaved(saved);
    } catch {
      error = "Enregistrement impossible : l'espace de stockage du navigateur est peut-être plein.";
    } finally {
      busy = null;
    }
  }

  async function exportDraft(): Promise<void> {
    if (blocking !== null || busy !== null) {
      return;
    }
    busy = "export";
    error = null;
    try {
      const built = await build();
      if (built !== null) {
        patch({ modId: built.ready.modId });
        downloadArchive(built.archive, built.ready.name);
        notice = { lead: "« ", name: built.ready.name, tail: " » exporté : le fichier .rcordmod s'importe sur n'importe quel rcord." };
      }
    } catch {
      error = "Export impossible : un son du brouillon est illisible.";
    } finally {
      busy = null;
    }
  }

  async function publishDraft(): Promise<void> {
    if (blocking !== null || busy !== null) {
      return;
    }
    busy = "publish";
    error = null;
    try {
      const built = await build();
      if (built !== null) {
        patch({ modId: built.ready.modId });
        const ready = built.ready;
        offerPublication({
          kind: "soundpack",
          name: ready.name,
          manifestId: ready.modId,
          version: ready.version,
          build: (version) => draftArchive({ ...ready, version }),
        });
      }
    } catch {
      error = "Publication impossible : un son du brouillon est illisible.";
    } finally {
      busy = null;
    }
  }

  async function reset(): Promise<void> {
    confirmReset = false;
    draft = blank($app.user?.username ?? "");
    rowErrors = {};
    error = null;
    notice = null;
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    await saveDraft(null).catch(() => undefined);
  }
</script>

<fieldset class="ui-section" id="settings-anchor-pack-creator" data-testid="pack-creator" disabled={!ready}>
  <legend>{draft.editing !== null ? `Modifier « ${draft.name} »` : "Créer un pack de sons"}</legend>
  <p class="ui-hint">
    Choisissez un fichier pour chaque son à remplacer : Ogg, Opus, WebM, M4A, MP3 ou WAV, 1 Mo et 10 secondes au plus
    (2 Mo et 15 secondes pour la sonnerie d'appel). Le brouillon est gardé sur cet appareil, pour ce compte, jusqu'à l'enregistrement.
  </p>
  <div class="fields">
    <label class="ui-form-label">
      Nom du pack
      <input
        class="ui-field"
        type="text"
        maxlength={NAME_MAX}
        value={draft.name}
        aria-invalid={draft.name !== "" && nameIssue !== null}
        data-testid="pack-creator-name"
        oninput={(event) => patch({ name: (event.currentTarget as HTMLInputElement).value })}
      />
    </label>
    <label class="ui-form-label">
      Auteur
      <input
        class="ui-field"
        type="text"
        maxlength={NAME_MAX}
        value={draft.author}
        data-testid="pack-creator-author"
        oninput={(event) => patch({ author: (event.currentTarget as HTMLInputElement).value })}
      />
    </label>
  </div>
  <label class="ui-form-label">
    Description
    <textarea
      class="ui-field"
      rows="2"
      maxlength={DESCRIPTION_MAX}
      value={draft.description}
      data-testid="pack-creator-description"
      oninput={(event) => patch({ description: (event.currentTarget as HTMLTextAreaElement).value })}
    ></textarea>
  </label>

  <div
    class="dropzone"
    class:over={dragOver === "all"}
    role="group"
    aria-label="Déposer des fichiers audio nommés d'après les sons"
    data-testid="pack-creator-drop"
    ondragover={(event) => onDragOver(event, "all")}
    ondragleave={() => (dragOver = null)}
    ondrop={(event) => onDrop(event, null)}
  >
    <Icon name="upload" size={18} />
    <span class="grow">
      Glissez ici des fichiers nommés d'après les sons (par exemple « chat.message.ogg »), ou déposez un fichier sur la
      ligne d'un son.
    </span>
    <label class="button-secondary file">
      Choisir des fichiers
      <input type="file" accept={ACCEPT} multiple data-testid="pack-creator-files" onchange={pickMany} />
    </label>
  </div>

  <RcordSwitch
    label="Écouter avec le volume égalisé"
    hint="L'écoute applique le gain d'égalisation et le limiteur, comme pendant l'usage."
    checked={normalizePreview}
    testid="pack-creator-normalize"
    onchange={(on) => (normalizePreview = on)}
  />

  {#each SOUND_GROUPS as group (group.key)}
    {@const ids = SOUND_IDS.filter(group.match)}
    {@const count = ids.filter((id) => assigned.has(id)).length}
    <details class="group" data-testid={`pack-creator-group-${group.key}`} open={group.key === "chat" || count > 0}>
      <summary>
        {group.title}
        <span class="ui-hint num">{count > 0 ? `${count} remplacé${count > 1 ? "s" : ""} sur ${ids.length}` : `${ids.length} sons`}</span>
      </summary>
      <ul class="sounds">
        {#each ids as id (id)}
          {@const sound = assigned.get(id)}
          <li
            class="sound"
            class:over={dragOver === id}
            class:set={sound !== undefined}
            data-sound={id}
            ondragover={(event) => onDragOver(event, id)}
            ondragleave={() => (dragOver = null)}
            ondrop={(event) => onDrop(event, id)}
          >
            <span class="grow">
              <span class="label">{SOUND_LABELS[id as SoundId] ?? id}</span>
              <span class="ui-hint num">
                {#if rowBusy === id}
                  Vérification…
                {:else if sound !== undefined}
                  {sound.fileName} · {sound.duration.toFixed(1).replace(".", ",")} s · {formatBytes(sound.size)}
                {:else}
                  Son d'origine
                {/if}
              </span>
              {#if rowErrors[id]}
                <span class="row-error" role="alert" data-testid="pack-creator-row-error">{rowErrors[id]}</span>
              {/if}
            </span>
            <button type="button" class="button-quiet ui-compact" aria-label={`Écouter : ${SOUND_LABELS[id as SoundId] ?? id}`} data-testid={`pack-creator-listen-${id}`} onclick={() => listen(id)}>
              <Icon name="volume" size={14} />
              Écouter
            </button>
            <label class="button-ghost ui-compact file">
              {sound !== undefined ? "Remplacer" : "Choisir"}
              <input type="file" accept={ACCEPT} aria-label={`Fichier pour ${SOUND_LABELS[id as SoundId] ?? id}`} data-testid={`pack-creator-file-${id}`} onchange={(event) => pickFor(event, id)} />
            </label>
            {#if sound !== undefined}
              <button type="button" class="icon-text" aria-label={`Retirer le fichier de ${SOUND_LABELS[id as SoundId] ?? id}`} onclick={() => dropSound(id)}>
                <Icon name="close" size={14} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    </details>
  {/each}

  <div class="summary">
    <span class="ui-hint num" data-testid="pack-creator-total">
      {draft.sounds.length} son{draft.sounds.length > 1 ? "s" : ""} · {formatBytes(total)} sur 15 Mio
    </span>
    {#if blocking !== null && (draft.name !== "" || draft.sounds.length > 0)}
      <span class="ui-hint warn" data-testid="pack-creator-blocking">{blocking}</span>
    {/if}
  </div>
  {#if error}
    <p class="ui-alert danger" role="alert" data-testid="pack-creator-error">{error}</p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status" data-testid="pack-creator-notice">
      <span>{notice.lead}<bdi class="mod-text" data-testid="pack-creator-notice-name">{notice.name}</bdi>{notice.tail}</span>
    </p>
  {/if}
  <div class="ui-actions">
    <button type="button" class="button-primary" data-testid="pack-creator-save" disabled={blocking !== null || busy !== null} onclick={() => void save()}>
      {busy === "save" ? "Enregistrement…" : draft.editing !== null ? "Enregistrer les modifications" : "Enregistrer et activer"}
    </button>
    <button type="button" class="button-secondary" data-testid="pack-creator-export" disabled={blocking !== null || busy !== null} onclick={() => void exportDraft()}>
      <Icon name="download" size={14} />
      {busy === "export" ? "Export…" : "Exporter en .rcordmod"}
    </button>
    <button type="button" class="button-secondary" data-testid="pack-creator-publish" disabled={blocking !== null || busy !== null} onclick={() => void publishDraft()}>
      <Icon name="upload" size={14} />
      {busy === "publish" ? "Préparation…" : "Publier sur le Marketplace"}
    </button>
    {#if confirmReset}
      <button type="button" class="button-danger" data-testid="pack-creator-reset-confirm" onclick={() => void reset()}>Effacer le brouillon</button>
      <button type="button" class="button-ghost" onclick={() => (confirmReset = false)}>Annuler</button>
    {:else}
      <button type="button" class="button-ghost" data-testid="pack-creator-reset" disabled={draft.sounds.length === 0 && draft.name === ""} onclick={() => (confirmReset = true)}>
        {draft.editing !== null ? "Abandonner la modification" : "Effacer le brouillon"}
      </button>
    {/if}
  </div>
</fieldset>

<style>
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  fieldset:disabled {
    opacity: 0.6;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: var(--rcord-space-2);
  }
  textarea {
    resize: vertical;
  }
  .dropzone {
    display: flex;
    align-items: center;
    gap: var(--rcord-space-3);
    padding: var(--rcord-space-3);
    border: 1px dashed var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .dropzone.over,
  .sound.over {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-surface-inset);
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .file {
    position: relative;
    display: inline-flex;
    align-items: center;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .group summary {
    display: flex;
    align-items: baseline;
    gap: var(--rcord-space-2);
    padding: 4px 0;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
    cursor: pointer;
  }
  .group summary:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
    border-radius: var(--rcord-radius-sm);
  }
  .sounds {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 4px 0 8px;
    padding: 0;
    list-style: none;
  }
  .sound {
    display: flex;
    align-items: center;
    gap: var(--rcord-space-2);
    min-width: 0;
    padding: 4px 6px;
    border: 1px solid transparent;
    border-radius: var(--rcord-radius-sm);
  }
  .sound.set .label {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .sound button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  .label {
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-error,
  .warn {
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-sm);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .icon-text {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-sm);
    background-color: transparent;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .icon-text:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: var(--rcord-space-3);
  }
  @media (max-width: 767px) {
    .dropzone {
      flex-direction: column;
      align-items: flex-start;
    }
    .sound {
      flex-wrap: wrap;
    }
    .sound .grow {
      flex-basis: 100%;
    }
  }
</style>
