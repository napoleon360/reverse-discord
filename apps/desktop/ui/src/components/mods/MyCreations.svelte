<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { get } from "svelte/store";
  import type { Id } from "../../lib/api";
  import { formatDate } from "../../lib/format";
  import { ownName } from "../../lib/look";
  import {
    CLASS_LABEL,
    MARKET_VIEW_KEY,
    NOTES_MAX,
    STATUS_LABEL,
    SUMMARY_MAX,
    fetchMine,
    installsText,
    marketError,
    marketPolicy,
    publishArchive,
    starsText,
    textIssue,
    withdrawMod,
  } from "../../lib/mods/marketplace";
  import type { MarketPolicy, MarketStatus, MyMod } from "../../lib/mods/marketplace";
  import { closeStoredView } from "../../lib/mods/marketGuard";
  import { modsTab, publishOffer } from "../../lib/mods/modsTab";
  import type { PublishOffer } from "../../lib/mods/modsTab";
  import { packVersionBump } from "../../lib/mods/packStack";
  import { checkPublishable, loadPacks, packArchive, packState } from "../../lib/mods/soundPacks";
  import { themeArchive, themeModId } from "../../lib/mods/themeMods";
  import { app } from "../../lib/store";
  import { loadStudio, studio } from "../../lib/themeStudio";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";

  type Props = { safe: boolean };

  let { safe }: Props = $props();

  type Origin = "local" | "file";
  type Notice = { lead: string; name: string; tail: string };

  const ARCHIVE_MAX = 16 * 1024 * 1024;
  const VERSION_PATTERN = /^\d{1,4}\.\d{1,4}\.\d{1,4}$/;
  const TONE: Readonly<Record<MarketStatus, string>> = { pending_review: "warning", approved: "success", rejected: "danger", revoked: "danger" };

  let policy = $state<MarketPolicy | null>(null);
  let mods = $state<MyMod[] | null>(null);
  let loadError = $state<string | null>(null);
  let origin = $state<Origin>("local");
  let choice = $state("");
  let offer = $state<PublishOffer | null>(null);
  let file = $state<{ name: string; bytes: Uint8Array } | null>(null);
  let version = $state("1.0.0");
  let summary = $state("");
  let notes = $state("");
  let busy = $state<"publish" | Id | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<Notice | null>(null);
  let confirmId = $state<Id | null>(null);
  let formEl = $state<HTMLFormElement | null>(null);
  let offline = $state(typeof navigator !== "undefined" && !navigator.onLine);

  const themes = $derived($studio.themes);
  const packs = $derived($packState.packs);
  const choices = $derived([
    ...(offer === null ? [] : [{ value: "offer", label: `${offer.kind === "theme" ? "Thème" : "Pack de sons"} : ${offer.name} (brouillon du créateur)` }]),
    ...themes.map((theme) => ({ value: `theme:${theme.id}`, label: `Thème : ${theme.name}` })),
    ...packs.map((pack) => ({ value: `soundpack:${pack.id}`, label: `Pack de sons : ${pack.name}` })),
  ]);
  const selected = $derived(source(choice));
  const existing = $derived(selected === null || mods === null ? null : (mods.find((mod) => mod.manifest_id === selected.manifestId) ?? null));
  const summaryIssue = $derived(textIssue(summary, SUMMARY_MAX, existing === null && origin === "local", false));
  const notesIssue = $derived(textIssue(notes, NOTES_MAX, false, true));
  const versionIssue = $derived(origin === "local" && !VERSION_PATTERN.test(version.trim()) ? "Format attendu : 1.2.3." : null);
  const blocking = $derived(
    origin === "local"
      ? selected === null
        ? "Choisissez un thème ou un pack de sons."
        : (versionIssue ?? summaryIssue ?? notesIssue)
      : file === null
        ? "Choisissez un fichier .rcordmod."
        : (textIssue(summary, SUMMARY_MAX, false, false) ?? notesIssue),
  );

  type Source = { kind: "theme" | "soundpack"; name: string; manifestId: string; version: string; build: (version: string) => Promise<Uint8Array> };

  function source(value: string): Source | null {
    if (value === "offer") {
      return offer;
    }
    const [kind, id] = value.split(":");
    if (kind === "theme") {
      const theme = themes.find((entry) => entry.id === id);
      if (theme === undefined) {
        return null;
      }
      return {
        kind: "theme",
        name: theme.name,
        manifestId: themeModId(theme),
        version: theme.origin?.version ?? "1.0.0",
        build: (next) => themeArchive(theme, $app.user?.username ?? "", next),
      };
    }
    if (kind === "soundpack") {
      const pack = packs.find((entry) => entry.id === id);
      if (pack === undefined) {
        return null;
      }
      return { kind: "soundpack", name: pack.name, manifestId: pack.modId, version: pack.version, build: (next) => packArchive(pack, next) };
    }
    return null;
  }

  function suggestedVersion(picked: Source | null): string {
    if (picked === null) {
      return "1.0.0";
    }
    const published = mods?.find((mod) => mod.manifest_id === picked.manifestId);
    const latest = published?.versions.map((entry) => entry.version).sort(compareVersions).at(-1) ?? null;
    return latest === null ? picked.version : packVersionBump(latest);
  }

  function compareVersions(left: string, right: string): number {
    const a = left.split(".").map(Number);
    const b = right.split(".").map(Number);
    for (let index = 0; index < 3; index += 1) {
      if ((a[index] ?? 0) !== (b[index] ?? 0)) {
        return (a[index] ?? 0) - (b[index] ?? 0);
      }
    }
    return 0;
  }

  function pick(value: string): void {
    choice = value;
    version = suggestedVersion(source(value));
    error = null;
  }

  function pickFile(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const picked = input.files?.[0] ?? null;
    input.value = "";
    error = null;
    if (picked === null) {
      return;
    }
    if (!/\.rcordmod$/i.test(picked.name)) {
      error = `${picked.name} : seuls les fichiers .rcordmod sont acceptés.`;
      return;
    }
    if (picked.size > ARCHIVE_MAX) {
      error = `${picked.name} dépasse 16 Mo.`;
      return;
    }
    void picked.arrayBuffer().then(
      (buffer) => (file = { name: picked.name, bytes: new Uint8Array(buffer) }),
      () => (error = "Le fichier n'a pas pu être lu."),
    );
  }

  async function load(): Promise<void> {
    loadError = null;
    try {
      const [fetchedPolicy, fetchedMods] = await Promise.all([marketPolicy(), fetchMine()]);
      policy = fetchedPolicy;
      mods = fetchedMods;
      if (selected !== null) {
        version = suggestedVersion(selected);
      }
    } catch (failure) {
      loadError = marketError(failure, "Vos créations n'ont pas pu être chargées.");
    }
  }

  async function publish(): Promise<void> {
    if (blocking !== null || busy !== null) {
      return;
    }
    busy = "publish";
    error = null;
    notice = null;
    try {
      const archive = origin === "local" && selected !== null ? await selected.build(version.trim()) : (file?.bytes ?? null);
      if (archive === null) {
        return;
      }
      if (archive.length > ARCHIVE_MAX) {
        error = "L'archive dépasse 16 Mo.";
        return;
      }
      const check = await checkPublishable(archive);
      if (!check.ok) {
        error = `Archive refusée par la vérification de rcord : ${check.message}`;
        return;
      }
      const target = mods?.find((mod) => mod.manifest_id === check.mod.manifest.id) ?? null;
      if (target === null && summary.trim() === "") {
        error = "Ajoutez un résumé : il est obligatoire pour un premier envoi.";
        return;
      }
      const sent = await publishArchive(archive, summary, notes, target?.id ?? null);
      const fresh = sent.versions.find((entry) => entry.version === check.mod.manifest.version);
      const waiting = fresh?.status === "pending_review";
      notice = {
        lead: "« ",
        name: check.mod.manifest.name,
        tail: waiting
          ? ` » version ${check.mod.manifest.version} envoyée : elle attend la revue de l'administration.`
          : ` » version ${check.mod.manifest.version} publiée sur le Marketplace.`,
      };
      summary = "";
      notes = "";
      file = null;
      if (choice === "offer") {
        publishOffer.set(null);
        offer = null;
        choice = "";
      }
      mods = await fetchMine();
      version = suggestedVersion(selected);
    } catch (failure) {
      error = marketError(failure, "La publication a échoué : réessayez dans un instant.");
    } finally {
      busy = null;
    }
  }

  async function withdraw(mod: MyMod): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = mod.id;
    error = null;
    notice = null;
    try {
      await withdrawMod(mod.id);
      closeStoredView([mod.id]);
      confirmId = null;
      mods = (mods ?? []).filter((entry) => entry.id !== mod.id);
      notice = { lead: "« ", name: mod.name, tail: " » est retiré du Marketplace. Les appareils qui l'ont installé le gardent." };
    } catch (failure) {
      error = marketError(failure, "Le retrait a échoué.");
    } finally {
      busy = null;
    }
  }

  async function newVersion(mod: MyMod): Promise<void> {
    const local =
      mod.class === "theme"
        ? themes.find((theme) => themeModId(theme) === mod.manifest_id)
        : mod.class === "soundpack"
          ? packs.find((pack) => pack.modId === mod.manifest_id)
          : undefined;
    if (local !== undefined) {
      origin = "local";
      pick(`${mod.class}:${local.id}`);
    } else {
      origin = "file";
      file = null;
    }
    summary = "";
    await tick();
    formEl?.scrollIntoView({ block: "start" });
    formEl?.querySelector<HTMLElement>("select, input, button, textarea, [role='combobox']")?.focus();
  }

  function show(mod: MyMod): void {
    try {
      sessionStorage.setItem(ownName(MARKET_VIEW_KEY), JSON.stringify({ q: "", kind: null, verifiedOnly: false, sort: "popular", open: mod.id }));
    } catch {
      return;
    }
    modsTab.set("market");
  }

  function lastReason(mod: MyMod): string | null {
    return [...mod.versions].reverse().find((entry) => entry.status === "rejected" && entry.review_reason !== undefined)?.review_reason ?? null;
  }

  function onOnline(): void {
    offline = false;
    if (mods === null) {
      void load();
    }
  }

  function onOffline(): void {
    offline = true;
  }

  const unsubscribe = publishOffer.subscribe((next) => {
    offer = next;
    if (next !== null) {
      origin = "local";
      choice = "offer";
      version = next.version;
    }
  });

  onMount(() => {
    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);
    void loadStudio();
    void loadPacks();
    void load();
    if (get(publishOffer) !== null) {
      void tick().then(() => formEl?.scrollIntoView({ block: "start" }));
    }
  });

  onDestroy(() => {
    unsubscribe();
    window.removeEventListener("online", onOnline);
    window.removeEventListener("offline", onOffline);
  });
</script>

<section class="ui-section creations" id="settings-anchor-my-creations" aria-labelledby="creations-title" data-testid="my-creations">
  <h3 class="title" id="creations-title">Mes créations</h3>
  {#if offline}
    <p class="ui-alert warning" role="status">Vous êtes hors ligne : la publication reprendra dès le retour de la connexion.</p>
  {/if}
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="creations-notice">
      <span>{notice.lead}<bdi class="mod-text">{notice.name}</bdi>{notice.tail}</span>
    </p>
  {/if}
  {#if error !== null}
    <p class="ui-alert danger" role="alert" data-testid="creations-error">{error}</p>
  {/if}
  {#if loadError !== null}
    <div class="ui-alert danger row-alert" role="alert" data-testid="creations-load-error">
      <span>{loadError}</span>
      <button type="button" class="button-secondary ui-compact" onclick={() => void load()}>Réessayer</button>
    </div>
  {:else if policy === null || mods === null}
    <p class="ui-hint" role="status" data-testid="creations-loading">Chargement de vos créations…</p>
  {:else}
    {#if !policy.enabled}
      <p class="ui-empty" data-testid="creations-closed">
        Le Marketplace est désactivé sur cette instance : vous ne pouvez rien publier, mais vous pouvez retirer vos créations.
      </p>
    {:else}
      <form class="publish" bind:this={formEl} onsubmit={(event) => { event.preventDefault(); void publish(); }} data-testid="creations-form" aria-labelledby="creations-form-title">
        <h4 id="creations-form-title">Publier sur le Marketplace</h4>
        <p class="ui-hint">
          {policy.require_approval
            ? "Sur cette instance, chaque publication passe par une revue de l'administration."
            : "Les thèmes et packs de sons sont publiés dès que le serveur a vérifié l'archive."}
          Les plugins JavaScript passent toujours par une revue de leur code. Quota : {policy.mods_per_user} mods au plus et
          {policy.publish_per_day} envois par jour. Seul ce que vous publiez ici quitte votre appareil.
        </p>
        <div class="ui-tabs origin" role="group" aria-label="Origine de la publication">
          <button type="button" class="ui-tab" aria-pressed={origin === "local"} data-testid="creations-origin-local" onclick={() => (origin = "local")}>
            Thème ou pack de ce compte sur cet appareil
          </button>
          <button type="button" class="ui-tab" aria-pressed={origin === "file"} data-testid="creations-origin-file" onclick={() => (origin = "file")}>
            Fichier .rcordmod
          </button>
        </div>
        {#if origin === "local"}
          {#if choices.length === 0}
            <p class="ui-empty">Aucun thème ni pack de sons pour ce compte sur cet appareil : créez-en un dans les onglets précédents.</p>
          {:else}
            <RcordSelect
              label="Création à publier"
              testid="creations-choice"
              value={choice}
              placeholder="Choisissez un thème ou un pack de sons"
              options={choices}
              onchange={pick}
            />
            <label class="ui-form-label">
              Version
              <input class="ui-field num" type="text" maxlength="14" bind:value={version} data-testid="creations-version" />
            </label>
            {#if versionIssue !== null}
              <p class="ui-hint warn">{versionIssue}</p>
            {/if}
            {#if existing !== null}
              <p class="ui-hint" data-testid="creations-existing">
                Nouvelle version de « <bdi class="mod-text">{existing.name}</bdi> » : elle doit porter un numéro plus grand que {existing.version ?? "la précédente"}.
              </p>
            {/if}
          {/if}
        {:else}
          <label class="button-secondary file" class:disabled={safe}>
            <Icon name="upload" size={14} />
            {file === null ? "Choisir un fichier .rcordmod" : file.name}
            <input type="file" accept=".rcordmod,application/zip" disabled={safe} aria-label="Choisir un fichier .rcordmod à publier" data-testid="creations-file" onchange={pickFile} />
          </label>
          <p class="ui-hint">Un plugin JavaScript se publie par fichier : sa version vient de son manifest.json.</p>
        {/if}
        <label class="ui-form-label">
          Résumé affiché dans le catalogue {origin === "file" ? "(obligatoire pour un premier envoi)" : existing === null ? "(obligatoire)" : "(facultatif pour une nouvelle version)"}
          <input class="ui-field" type="text" maxlength={SUMMARY_MAX} bind:value={summary} data-testid="creations-summary" />
        </label>
        <p class="ui-hint num">{Array.from(summary.trim()).length} / {SUMMARY_MAX}</p>
        <label class="ui-form-label">
          Notes de version (facultatif)
          <textarea class="ui-field" rows="3" maxlength={NOTES_MAX} bind:value={notes} data-testid="creations-notes"></textarea>
        </label>
        <div class="ui-actions">
          <button type="submit" class="button-primary" data-testid="creations-publish" disabled={blocking !== null || busy !== null || offline}>
            <Icon name="upload" size={14} />
            {busy === "publish" ? "Vérification et envoi…" : "Publier"}
          </button>
          {#if blocking !== null}
            <span class="ui-hint warn" data-testid="creations-blocking">{blocking}</span>
          {/if}
        </div>
      </form>
    {/if}

    <h4 class="list-title">Vos publications</h4>
    {#if mods.length === 0}
      <p class="ui-empty" data-testid="creations-empty">Vous n'avez encore rien publié sur ce Marketplace.</p>
    {:else}
      <ul class="mods" data-testid="creations-list">
        {#each mods as mod (mod.id)}
          {@const reason = mod.status === "revoked" ? (mod.revoked_reason ?? null) : lastReason(mod)}
          <li class="mod" data-testid="creations-item" data-status={mod.status}>
            <div class="ui-row head">
              <span class="grow">
                <bdi class="name">{mod.name}</bdi>
                <span class="ui-hint num">
                  {CLASS_LABEL[mod.class]}{mod.version !== null ? ` · v${mod.version}` : ""} · {starsText(mod.rating_average, mod.rating_count)} · {installsText(mod.installs)}
                </span>
              </span>
              <span class={`ui-badge ${TONE[mod.status]}`} data-testid="creations-status">{STATUS_LABEL[mod.status]}</span>
              {#if mod.verified}
                <span class="ui-badge success"><Icon name="verified" size={12} />Vérifié</span>
              {/if}
            </div>
            {#if reason !== null}
              <p class="reason" data-testid="creations-reason">
                {mod.status === "revoked" ? "Motif de la révocation" : "Motif du refus"} : {reason}
              </p>
            {/if}
            {#if mod.open_reports > 0}
              <p class="ui-hint" data-testid="creations-reports">
                {mod.open_reports} signalement{mod.open_reports > 1 ? "s" : ""} en cours d'examen par l'administration.
              </p>
            {/if}
            <ul class="versions" aria-label={`Versions du mod ${mod.id}`}>
              {#each mod.versions as entry (entry.id)}
                <li>
                  <span class="num">v{entry.version}</span>
                  <span class={`ui-badge ${TONE[entry.status]}`}>{STATUS_LABEL[entry.status]}</span>
                  <span class="ui-hint num">{formatDate(entry.created_at)}</span>
                  {#if entry.status === "rejected" && entry.review_reason !== undefined}
                    <span class="ui-hint">· {entry.review_reason}</span>
                  {/if}
                </li>
              {/each}
            </ul>
            {#if confirmId === mod.id && mod.status !== "revoked"}
              <p class="ui-hint" role="status" data-testid="creations-withdraw-hint">
                {mod.version_id !== null
                  ? "Les appareils qui l'ont installé le garderont. Ce mod restera compté dans votre quota et son identifiant restera réservé, pour que l'administration puisse encore le révoquer."
                  : "Ce mod n'a jamais été public : il sera effacé avec ses versions et libérera sa place dans votre quota."}
              </p>
            {/if}
            <div class="ui-actions">
              {#if mod.status === "approved"}
                <button type="button" class="button-ghost ui-compact" data-testid="creations-show" onclick={() => show(mod)}>Voir sur le Marketplace</button>
              {/if}
              {#if mod.status !== "revoked" && policy.enabled}
                <button type="button" class="button-ghost ui-compact" data-testid="creations-new-version" onclick={() => void newVersion(mod)}>Publier une nouvelle version</button>
              {/if}
              {#if mod.status !== "revoked"}
                {#if confirmId === mod.id}
                  <button type="button" class="button-danger ui-compact" data-testid="creations-withdraw-confirm" disabled={busy !== null} onclick={() => void withdraw(mod)}>
                    {busy === mod.id ? "Retrait…" : "Confirmer le retrait"}
                  </button>
                  <button type="button" class="button-ghost ui-compact" onclick={() => (confirmId = null)}>Annuler</button>
                {:else}
                  <button type="button" class="button-ghost ui-compact danger" data-testid="creations-withdraw" onclick={() => (confirmId = mod.id)}>
                    <Icon name="trash" size={14} />
                    Retirer du Marketplace
                  </button>
                {/if}
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>

<style>
  .creations {
    gap: 12px;
  }
  .title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .publish {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  h4 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .origin {
    padding: 0;
    border-bottom: 0;
  }
  .file {
    position: relative;
    align-self: flex-start;
    max-width: 100%;
    overflow: hidden;
    overflow-wrap: anywhere;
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
  .file.disabled {
    opacity: var(--rcord-state-disabled-opacity);
  }
  .mods,
  .versions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .mod {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .head {
    flex-wrap: wrap;
    min-width: 0;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
    overflow-wrap: anywhere;
  }
  .versions li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .reason {
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-raised);
    overflow-wrap: anywhere;
  }
  .warn {
    color: var(--rcord-text-warning);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .row-alert {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
</style>
