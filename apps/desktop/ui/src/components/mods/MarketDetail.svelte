<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { get } from "svelte/store";
  import { ApiError } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { SOUND_LABELS } from "../../lib/audio/soundCatalog";
  import type { SoundId } from "../../lib/audio/soundManifest";
  import { previewGain } from "../../lib/audio/soundPrefs";
  import { removeTheme } from "../../lib/customTheme";
  import { formatBytes, formatDate } from "../../lib/format";
  import {
    CLASS_LABEL,
    REASON_MAX,
    REVIEW_MAX,
    REVOKED_CODE,
    downloadMod,
    fetchDetail,
    fetchModFile,
    fetchRatings,
    forgetInstall,
    installsText,
    marketError,
    rateMod,
    recordInstall,
    reportMod,
    starsText,
    textIssue,
    unrateMod,
  } from "../../lib/mods/marketplace";
  import type { MarketDetail, MarketFile, MarketMod, MarketPolicy, MarketRating } from "../../lib/mods/marketplace";
  import { blockedFor, currentRegistry, forgetLocal, installedFor, marketRegistry, recordInstalled, revokedHash } from "../../lib/mods/marketRegistry";
  import { REVOKED_COPY } from "../../lib/mods/marketText";
  import type { VerifiedMod } from "../../lib/mods/modFormat";
  import { checkModBytes, installSoundPack, loadPacks, packState, previewRemoteSound, removePack } from "../../lib/mods/soundPacks";
  import type { SoundAnalysis } from "../../lib/mods/soundPacks";
  import { REVOKED_TWIN, installThemeMod, replacedTheme, trialStand } from "../../lib/mods/themeMods";
  import { LEVEL_TEXT, acceptPending, addedPermissions, freshGrant, homonymOf, permissionInfo, planUpdate } from "../../lib/plugins/permissions";
  import type { GrantState } from "../../lib/plugins/permissions";
  import { PLUGIN_GONE, capacityIssue, deletePlugin, loadPlugins, patchPlugin, savePlugin, storedPlugins } from "../../lib/plugins/pluginStore";
  import type { PluginMeta } from "../../lib/plugins/pluginStore";
  import { bootPlugins, syncPlugins } from "../../lib/plugins/runtime";
  import { app } from "../../lib/store";
  import { secretBehind } from "../../lib/safeMode";
  import { changeThemes, endTrial, loadStudio, studio } from "../../lib/themeStudio";
  import { focusTrap } from "../../lib/a11y";
  import Icon from "../Icon.svelte";

  type Props = {
    modId: Id;
    policy: MarketPolicy;
    safe: boolean;
    onback: () => void;
    onchanged: (mod: MarketMod) => void;
    ongone: (id: Id) => void;
  };

  type Notice = { lead: string; name: string; tail: string };
  type Declarative = { mod: VerifiedMod; analysis: Map<string, SoundAnalysis>; replacing: string | null };
  type PluginOffer = { mod: VerifiedMod; archive: Uint8Array; mode: "install" | "update" | "consent"; added: string[]; homonym: string | null };

  let { modId, policy, safe, onback, onchanged, ongone }: Props = $props();

  let detail = $state<MarketDetail | null>(null);
  let loadError = $state<string | null>(null);
  let unavailable = $state(false);
  let busy = $state<"install" | "uninstall" | "try" | "rate" | "report" | "code" | "more" | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<Notice | null>(null);
  let declarative = $state<Declarative | null>(null);
  let pluginOffer = $state<PluginOffer | null>(null);
  let consentBusy = $state(false);
  let consentError = $state<string | null>(null);
  let code = $state<string | null>(null);
  let codeError = $state<string | null>(null);
  let preview = $state<string | null>(null);
  let listening = $state<string | null>(null);
  let confirmRemove = $state(false);
  let stars = $state(0);
  let review = $state("");
  let reportOpen = $state(false);
  let reportReason = $state("");
  let ratings = $state<MarketRating[]>([]);
  let ratingsDone = $state(false);
  let headingEl = $state<HTMLHeadingElement | null>(null);
  let reportField = $state<HTMLTextAreaElement | null>(null);
  let reportOpener: HTMLElement | null = null;
  const sounds = new Map<string, ArrayBuffer>();
  const stand = trialStand();

  const loadConsent = () => import("./ModConsentModal.svelte");
  const loadPluginConsent = () => import("../plugins/PluginConsentModal.svelte");

  const me = $derived($app.user?.id ?? null);
  const mine = $derived(detail !== null && me === detail.author.id);
  const installed = $derived(detail === null ? null : installedFor($marketRegistry, detail.id));
  const updatable = $derived(installed !== null && detail !== null && detail.sha256 !== null && installed.sha256 !== detail.sha256);
  const blocked = $derived(installed === null ? null : blockedFor($marketRegistry, installed.kind, installed.localId));
  const trial = $derived($studio.trial);
  const revoked = $derived(detail !== null && detail.sha256 !== null && $marketRegistry.revokedHashes.includes(detail.sha256));
  const reviewIssue = $derived(textIssue(review, REVIEW_MAX, false, true));
  const reportIssue = $derived(textIssue(reportReason, REASON_MAX, true, true));
  const codeFile = $derived(detail?.code_path == null ? null : (detail.files.find((file) => file.path === detail?.code_path) ?? null));
  const canRate = $derived(detail !== null && !mine && (detail.installed || installed !== null));

  function fail(failure: unknown, fallback: string): void {
    error = marketError(failure, fallback);
  }

  async function load(): Promise<void> {
    loadError = null;
    try {
      const fetched = await fetchDetail(modId);
      detail = fetched;
      ratings = fetched.ratings;
      ratingsDone = fetched.ratings.length < 20;
      stars = fetched.my_rating?.stars ?? 0;
      review = fetched.my_rating?.review ?? "";
      onchanged(fetched);
      void showPreview(fetched);
      await tick();
      headingEl?.focus();
    } catch (failure) {
      loadError = marketError(failure, "La fiche de ce mod n'a pas pu être chargée.");
      if (failure instanceof ApiError && (failure.status === 404 || failure.code === REVOKED_CODE)) {
        unavailable = true;
        ongone(modId);
      }
    }
  }

  async function showPreview(fetched: MarketDetail): Promise<void> {
    const file = fetched.files.find((entry) => entry.path === fetched.preview_path);
    if (file === undefined || fetched.version_id === null) {
      return;
    }
    try {
      const bytes = await fetchModFile(fetched.id, fetched.version_id, file);
      const type = file.path.endsWith(".png") ? "image/png" : file.path.endsWith(".webp") ? "image/webp" : "image/jpeg";
      preview = URL.createObjectURL(new Blob([bytes as Uint8Array<ArrayBuffer>], { type }));
    } catch {
      preview = null;
    }
  }

  async function listen(sound: { id: string; path: string }): Promise<void> {
    if (detail === null || listening !== null) {
      return;
    }
    const file = detail.files.find((entry) => entry.path === sound.path);
    if (file === undefined) {
      return;
    }
    listening = sound.id;
    error = null;
    try {
      let bytes = sounds.get(file.path);
      if (bytes === undefined) {
        const fetched = await fetchModFile(detail.id, detail.version_id, file);
        bytes = fetched.slice().buffer;
        sounds.set(file.path, bytes);
      }
      const level = previewGain(get(app).soundfx, (sound.id in SOUND_LABELS ? sound.id : "chat.message") as SoundId);
      if (!(await previewRemoteSound(bytes.slice(0), level))) {
        error = "Ce son ne peut pas être lu : vérifiez le volume des sons de rcord dans Voix et audio.";
      }
    } catch (failure) {
      fail(failure, "L'extrait n'a pas pu être chargé.");
    } finally {
      listening = null;
    }
  }

  async function inspect(file: MarketFile): Promise<void> {
    if (detail === null || busy !== null) {
      return;
    }
    if (code !== null) {
      code = null;
      return;
    }
    busy = "code";
    codeError = null;
    try {
      code = new TextDecoder("utf-8", { fatal: false }).decode(await fetchModFile(detail.id, detail.version_id, file));
    } catch (failure) {
      codeError = marketError(failure, "Le code de ce plugin n'a pas pu être chargé.");
    } finally {
      busy = null;
    }
  }

  async function fetchVerified(): Promise<{ mod: VerifiedMod; archive: Uint8Array; analysis: Map<string, SoundAnalysis> } | null> {
    if (detail === null || detail.version_id === null || detail.sha256 === null) {
      return null;
    }
    const archive = await downloadMod(detail.id, detail.version_id, detail.sha256);
    const check = await checkModBytes(archive, detail.class === "plugin");
    if (!check.ok) {
      error = `Archive refusée par la vérification de rcord : ${check.message}`;
      return null;
    }
    if (check.mod.manifest.id !== detail.manifest_id || check.mod.manifest.class !== detail.class || check.mod.sha256 !== detail.sha256) {
      error = "L'archive reçue ne correspond pas à la fiche de ce mod : l'installation est annulée.";
      return null;
    }
    return { mod: check.mod, archive, analysis: check.analysis };
  }

  async function install(): Promise<void> {
    if (detail === null || busy !== null) {
      return;
    }
    busy = "install";
    error = null;
    notice = null;
    try {
      const fetched = await fetchVerified();
      if (fetched === null) {
        return;
      }
      if (detail.class === "plugin") {
        await offerPlugin(fetched.mod, fetched.archive);
      } else {
        await offerDeclarative(fetched.mod, fetched.analysis);
      }
    } catch (failure) {
      fail(failure, "Le téléchargement a échoué : réessayez dans un instant.");
    } finally {
      busy = null;
    }
  }

  async function offerDeclarative(mod: VerifiedMod, analysis: Map<string, SoundAnalysis>): Promise<void> {
    let replacing: string | null = null;
    if (mod.manifest.class === "theme") {
      await loadStudio();
      replacing = replacedTheme(get(studio).themes, mod.manifest.id)?.name ?? null;
    } else {
      await loadPacks();
      replacing = get(packState).packs.find((pack) => pack.modId === mod.manifest.id)?.name ?? null;
    }
    consentError = null;
    declarative = { mod, analysis, replacing };
  }

  async function offerPlugin(mod: VerifiedMod, archive: Uint8Array): Promise<void> {
    await loadPlugins(true);
    const plugins = storedPlugins();
    const existing = plugins.find((plugin) => plugin.id === mod.manifest.id) ?? null;
    const capacity = capacityIssue(plugins, { id: mod.manifest.id, size: mod.bytes });
    if (capacity !== null) {
      error = capacity;
      return;
    }
    if (existing !== null && blockedFor(currentRegistry(), "plugin", existing.id) !== null) {
      error = REVOKED_TWIN;
      return;
    }
    const homonym = homonymOf(plugins, mod.manifest.id, mod.manifest.name);
    if (existing === null) {
      consentError = null;
      pluginOffer = { mod, archive, mode: "install", added: [], homonym };
      return;
    }
    const added = addedPermissions(existing.permissions, mod.manifest.permissions);
    if (added.length === 0) {
      consentError = null;
      pluginOffer = { mod, archive, mode: "update", added: [], homonym };
      return;
    }
    await savePlugin(pluginMeta(mod, existing, planUpdate(existing, mod.manifest.permissions)), archive, (held) => planUpdate(held, mod.manifest.permissions));
    await syncPlugins(true);
    consentError = null;
    pluginOffer = { mod, archive, mode: "consent", added, homonym };
  }

  function pluginMeta(mod: VerifiedMod, existing: PluginMeta | null, grants: GrantState): PluginMeta {
    return {
      ...grants,
      id: mod.manifest.id,
      name: mod.manifest.name,
      version: mod.manifest.version,
      author: mod.manifest.author,
      description: mod.manifest.description,
      sha256: mod.sha256,
      size: mod.bytes,
      source: "rcordmod",
      installedAt: existing?.installedAt ?? Date.now(),
      updatedAt: Date.now(),
    };
  }

  async function remember(localId: string, mod: VerifiedMod): Promise<void> {
    if (detail === null || detail.version_id === null) {
      return;
    }
    recordInstalled({
      modId: detail.id,
      manifestId: detail.manifest_id,
      kind: detail.class,
      localId,
      versionId: detail.version_id,
      version: mod.manifest.version,
      sha256: mod.sha256,
      name: mod.manifest.name,
      installedAt: Date.now(),
    });
    try {
      await recordInstall(detail.id, detail.version_id);
      if (!detail.installed) {
        detail = { ...detail, installed: true, installs: detail.installs + 1 };
        onchanged(detail);
      }
    } catch {
      return;
    }
  }

  async function confirmDeclarative(): Promise<void> {
    if (declarative === null || consentBusy) {
      return;
    }
    consentBusy = true;
    consentError = null;
    const { mod, analysis } = declarative;
    const updating = installed !== null;
    try {
      let localId: string | null = null;
      if (mod.manifest.class === "theme") {
        const outcome = await installThemeMod(mod);
        if (!outcome.ok) {
          consentError = outcome.error;
          return;
        }
        localId = outcome.id;
      } else {
        const outcome = await installSoundPack(mod, analysis, "import");
        if (!outcome.ok) {
          consentError = outcome.error;
          return;
        }
        localId = get(packState).packs.find((pack) => pack.modId === mod.manifest.id && pack.sha256 === mod.sha256)?.id ?? null;
      }
      if (localId !== null) {
        await remember(localId, mod);
      }
      declarative = null;
      notice = {
        lead: mod.manifest.class === "theme" ? "Thème « " : "Pack de sons « ",
        name: mod.manifest.name,
        tail: updating ? ` » mis à jour en version ${mod.manifest.version}.` : " » installé et activé sur cet appareil.",
      };
    } catch {
      consentError = "L'installation a échoué : l'espace de stockage du navigateur est peut-être plein.";
    } finally {
      consentBusy = false;
    }
  }

  async function confirmPlugin(): Promise<void> {
    if (pluginOffer === null || consentBusy) {
      return;
    }
    consentBusy = true;
    consentError = null;
    const { mod, archive, mode } = pluginOffer;
    if (revokedHash(mod.sha256)) {
      consentError = REVOKED_COPY;
      consentBusy = false;
      return;
    }
    try {
      await loadPlugins(true);
      const existing = storedPlugins().find((plugin) => plugin.id === mod.manifest.id) ?? null;
      if (mode === "install" || existing === null) {
        await savePlugin(pluginMeta(mod, null, freshGrant(mod.manifest.permissions)), archive);
      } else if (mode === "update") {
        await savePlugin(pluginMeta(mod, existing, planUpdate(existing, mod.manifest.permissions)), archive, (held) => planUpdate(held, mod.manifest.permissions));
      } else if ((await patchPlugin(existing.id, (held) => acceptPending(held, mod.manifest.permissions))) === null) {
        consentError = PLUGIN_GONE;
        return;
      }
      bootPlugins();
      await syncPlugins(true);
      if (revokedHash(mod.sha256)) {
        consentError = REVOKED_COPY;
        return;
      }
      await remember(mod.manifest.id, mod);
      pluginOffer = null;
      notice = {
        lead: "Plugin « ",
        name: mod.manifest.name,
        tail: mode === "install" ? " » installé et activé dans son bac à sable." : ` » mis à jour en version ${mod.manifest.version}.`,
      };
    } catch {
      consentError = "L'installation a échoué : l'espace de stockage du navigateur est peut-être plein.";
    } finally {
      consentBusy = false;
    }
  }

  async function cancelPlugin(): Promise<void> {
    if (pluginOffer?.mode === "consent") {
      notice = { lead: "Plugin « ", name: pluginOffer.mod.manifest.name, tail: " » mis à jour mais en pause : acceptez ses nouvelles permissions dans l'onglet des plugins." };
    }
    pluginOffer = null;
  }

  async function uninstall(): Promise<void> {
    if (detail === null || installed === null || busy !== null) {
      return;
    }
    busy = "uninstall";
    error = null;
    notice = null;
    const entry = installed;
    try {
      if (entry.kind === "theme") {
        await changeThemes((themes) => removeTheme(themes, entry.localId));
      } else if (entry.kind === "soundpack") {
        await loadPacks();
        await removePack(entry.localId);
      } else {
        await deletePlugin(entry.localId);
        await syncPlugins(true);
      }
      forgetLocal(entry.kind, entry.localId);
      confirmRemove = false;
      await forgetInstall(entry.modId).catch(() => undefined);
      detail = { ...detail, installed: false, installs: Math.max(0, detail.installs - 1) };
      onchanged(detail);
      notice = { lead: "« ", name: entry.name, tail: " » est désinstallé de cet appareil." };
    } catch {
      error = "La désinstallation a échoué : rechargez la page puis réessayez.";
    } finally {
      busy = null;
    }
  }

  async function tryTheme(): Promise<void> {
    if (detail === null || busy !== null) {
      return;
    }
    busy = "try";
    error = null;
    try {
      if ((await stand.begin(async () => (await fetchVerified())?.mod ?? null)) === "refused") {
        error = "Ce thème ne peut pas être essayé : le navigateur a refusé son CSS.";
      }
    } catch (failure) {
      fail(failure, "L'essai du thème a échoué.");
    } finally {
      busy = null;
    }
  }

  function keepTrial(tried: VerifiedMod): void {
    endTrial();
    consentError = null;
    void offerDeclarative(tried, new Map());
  }

  async function rate(): Promise<void> {
    if (detail === null || busy !== null || stars < 1 || reviewIssue !== null) {
      return;
    }
    busy = "rate";
    error = null;
    try {
      detail = await rateMod(detail.id, stars, review);
      ratings = detail.ratings;
      onchanged(detail);
      notice = { lead: "Votre avis sur « ", name: detail.name, tail: " » est publié." };
    } catch (failure) {
      fail(failure, "Votre avis n'a pas pu être enregistré.");
    } finally {
      busy = null;
    }
  }

  async function unrate(): Promise<void> {
    if (detail === null || busy !== null) {
      return;
    }
    busy = "rate";
    error = null;
    try {
      detail = await unrateMod(detail.id);
      ratings = detail.ratings;
      stars = 0;
      review = "";
      onchanged(detail);
      notice = { lead: "Votre avis sur « ", name: detail.name, tail: " » est retiré." };
    } catch (failure) {
      fail(failure, "Votre avis n'a pas pu être retiré.");
    } finally {
      busy = null;
    }
  }

  async function moreRatings(): Promise<void> {
    if (detail === null || busy !== null) {
      return;
    }
    busy = "more";
    try {
      const page = await fetchRatings(detail.id, ratings.length);
      ratings = [...ratings, ...page.filter((entry) => !ratings.some((known) => known.user.id === entry.user.id))];
      ratingsDone = page.length < 20;
    } catch (failure) {
      fail(failure, "Les avis suivants n'ont pas pu être chargés.");
    } finally {
      busy = null;
    }
  }

  function openReport(event: MouseEvent): void {
    reportOpener = event.currentTarget as HTMLElement;
    reportReason = "";
    reportOpen = true;
    void tick().then(() => reportField?.focus());
  }

  function closeReport(): void {
    reportOpen = false;
    reportOpener?.focus();
  }

  async function sendReport(): Promise<void> {
    if (detail === null || busy !== null || reportIssue !== null) {
      return;
    }
    busy = "report";
    error = null;
    try {
      await reportMod(detail.id, reportReason);
      detail = { ...detail, reported: true };
      reportOpen = false;
      notice = { lead: "Signalement de « ", name: detail.name, tail: " » transmis à l'administration de l'instance. Merci." };
      reportOpener?.focus();
    } catch (failure) {
      fail(failure, "Le signalement n'a pas pu être envoyé.");
    } finally {
      busy = null;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key !== "Escape") {
      return;
    }
    if (reportOpen && busy !== "report") {
      event.preventDefault();
      event.stopImmediatePropagation();
      closeReport();
    } else if (trial !== null && declarative === null) {
      event.preventDefault();
      event.stopImmediatePropagation();
      endTrial();
    }
  }

  onMount(() => {
    void load();
  });

  onDestroy(() => {
    stand.leave();
    if (preview !== null) {
      URL.revokeObjectURL(preview);
    }
  });

</script>

<svelte:window onkeydowncapture={onKey} />

<div class="detail" data-testid="market-detail">
  <div class="ui-actions top">
    <button type="button" class="button-ghost ui-compact" data-testid="market-back" onclick={onback}>
      <Icon name="arrow-left" size={14} />
      Retour au catalogue
    </button>
  </div>
  {#if loadError !== null}
    <div class="ui-alert danger" role="alert" data-testid="market-detail-error">
      <span>{loadError}</span>
      {#if !unavailable}
        <button type="button" class="button-secondary ui-compact" onclick={() => void load()}>Réessayer</button>
      {/if}
    </div>
  {:else if detail === null}
    <p class="ui-hint" role="status" data-testid="market-detail-loading">Chargement de la fiche…</p>
  {:else}
    <header class="head">
      <span class="mark" aria-hidden="true">
        <Icon name={detail.class === "theme" ? "layout" : detail.class === "soundpack" ? "volume" : "file"} size={22} />
      </span>
      <div class="titles">
        <h4 class="name" tabindex="-1" bind:this={headingEl} data-testid="market-detail-name"><bdi>{detail.name}</bdi></h4>
        <p class="byline">
          {CLASS_LABEL[detail.class]}{detail.version !== null ? ` · version ${detail.version}` : ""} · par
          <bdi class="mod-text" data-testid="market-detail-author">{detail.author.username}</bdi>
        </p>
        <div class="badges">
          {#if detail.verified}
            <span class="ui-badge success" data-testid="market-detail-verified"><Icon name="verified" size={12} />Vérifié par l'administration</span>
          {/if}
          {#if detail.class === "plugin"}
            <span class="ui-badge warning">JavaScript isolé</span>
          {:else}
            <span class="ui-badge">Déclaratif : aucun code exécuté</span>
          {/if}
          {#if detail.featured}
            <span class="ui-badge accent">Sélection de l'instance</span>
          {/if}
        </div>
        <p class="meta num">{starsText(detail.rating_average, detail.rating_count)} · {installsText(detail.installs)}</p>
      </div>
    </header>

    {#if notice !== null}
      <p class="ui-alert success" role="status" data-testid="market-notice">
        <span>{notice.lead}<bdi class="mod-text">{notice.name}</bdi>{notice.tail}</span>
      </p>
    {/if}
    {#if error !== null}
      <p class="ui-alert danger" role="alert" data-testid="market-detail-action-error">{error}</p>
    {/if}
    {#if blocked !== null}
      <p class="ui-alert danger" role="alert" data-testid="market-detail-blocked">
        Ce mod a été révoqué par l'administration : il reste désactivé sur cet appareil. Motif : {blocked.reason}
      </p>
    {:else if revoked}
      <p class="ui-alert danger" role="alert" data-testid="market-detail-revoked">{REVOKED_COPY}</p>
    {/if}

    <div class="ui-actions actions">
      {#if safe}
        <p class="ui-hint" data-testid="market-safe">Mode sans échec : l'installation reprendra après la réactivation de la personnalisation.</p>
      {:else if installed === null}
        <button type="button" class="button-primary" data-testid="market-install" disabled={busy !== null || detail.version_id === null || revoked} onclick={() => void install()}>
          <Icon name="download" size={14} />
          {busy === "install" ? "Vérification…" : "Installer"}
        </button>
        {#if detail.class === "theme"}
          <button type="button" class="button-secondary" data-testid="market-try" disabled={busy !== null || trial !== null || revoked} onclick={() => void tryTheme()}>
            <Icon name="eye" size={14} />
            {busy === "try" ? "Préparation…" : "Essayer sur l'interface"}
          </button>
        {/if}
      {:else}
        {#if updatable}
          <button type="button" class="button-primary" data-testid="market-update" disabled={busy !== null || blocked !== null || revoked} onclick={() => void install()}>
            <Icon name="refresh" size={14} />
            {busy === "install" ? "Vérification…" : `Mettre à jour en ${detail.version}`}
          </button>
        {:else}
          <span class="ui-badge success" data-testid="market-installed">Installé · version {installed.version}</span>
        {/if}
        {#if confirmRemove}
          <button type="button" class="button-danger" data-testid="market-uninstall-confirm" disabled={busy !== null} onclick={() => void uninstall()}>
            {busy === "uninstall" ? "Désinstallation…" : "Confirmer la désinstallation"}
          </button>
          <button type="button" class="button-ghost" onclick={() => (confirmRemove = false)}>Annuler</button>
        {:else}
          <button type="button" class="button-ghost danger" data-testid="market-uninstall" disabled={busy !== null} onclick={() => (confirmRemove = true)}>
            <Icon name="trash" size={14} />
            Désinstaller
          </button>
        {/if}
      {/if}
      {#if !mine}
        <button
          type="button"
          class="button-ghost"
          data-testid="market-report"
          disabled={detail.reported || busy !== null}
          aria-haspopup="dialog"
          onclick={openReport}
        >
          <Icon name="flag" size={14} />
          {detail.reported ? "Déjà signalé" : "Signaler"}
        </button>
      {/if}
    </div>

    {#if trial !== null}
      <div class="trial ui-glass" role="region" aria-label="Essai du thème" data-rcord-protected="market-trial" data-testid="market-trial">
        <span class="trial-text">Essai de « <bdi class="mod-text">{trial.manifest.name}</bdi> » : {secretBehind() ? "une conversation secrète est ouverte derrière les paramètres, quittez-la pour voir le thème." : "rien n'est enregistré tant que vous ne le gardez pas."}</span>
        <div class="ui-actions">
          <button type="button" class="button-primary ui-compact" data-testid="market-trial-keep" onclick={() => keepTrial(trial)}>Garder ce thème</button>
          <button type="button" class="button-secondary ui-compact" data-testid="market-trial-cancel" onclick={endTrial}>Annuler l'essai (Échap)</button>
        </div>
      </div>
    {/if}

    {#if detail.summary !== ""}
      <p class="summary" data-testid="market-detail-summary"><bdi>{detail.summary}</bdi></p>
    {/if}
    {#if preview !== null}
      <img class="preview" src={preview} alt={`Aperçu fourni par l'auteur de ${detail.name}`} data-testid="market-preview" />
    {/if}
    {#if detail.description !== ""}
      <section class="about" aria-labelledby="market-about">
        <h5 id="market-about">Description fournie par l'auteur</h5>
        <p class="description" data-testid="market-detail-description"><bdi>{detail.description}</bdi></p>
      </section>
    {/if}

    <section class="block" aria-labelledby="market-perms">
      <h5 id="market-perms">Permissions</h5>
      {#if detail.permissions.length === 0}
        <p class="ui-hint">Aucune : ce mod {detail.class === "plugin" ? "ne demande aucune permission" : "est déclaratif et n'exécute aucun code"}.</p>
      {:else}
        <ul class="perms" data-testid="market-permissions">
          {#each detail.permissions as permission (permission)}
            {@const info = permissionInfo(permission)}
            <li>
              <strong>{info.title}</strong>
              <span class="ui-hint">{LEVEL_TEXT[info.level]} · {info.detail}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if detail.class === "plugin" && codeFile !== null}
      <section class="block" aria-labelledby="market-code">
        <h5 id="market-code">Code source</h5>
        <p class="ui-hint">
          Lisez le code avant d'installer : il tournera dans un bac à sable isolé, sans réseau, avec les seules permissions listées
          ci-dessus. Fichier {codeFile.path}, {formatBytes(codeFile.size)}.
        </p>
        <div class="ui-actions">
          <button type="button" class="button-secondary" data-testid="market-inspect" aria-expanded={code !== null} aria-controls="market-code-text" disabled={busy === "code"} onclick={() => void inspect(codeFile)}>
            <Icon name="file" size={14} />
            {busy === "code" ? "Chargement…" : code !== null ? "Masquer le code" : "Inspecter le code"}
          </button>
        </div>
        {#if codeError !== null}
          <p class="ui-alert danger" role="alert">{codeError}</p>
        {/if}
        {#if code !== null}
          <textarea class="code" id="market-code-text" readonly rows="16" spellcheck="false" aria-label={`Code source de ${detail.name}`} data-testid="market-code" value={code}></textarea>
        {/if}
      </section>
    {/if}

    {#if detail.class === "soundpack" && detail.sounds.length > 0}
      <section class="block" aria-labelledby="market-sounds">
        <h5 id="market-sounds">Sons remplacés</h5>
        <p class="ui-hint">Écoutez chaque son avant d'installer : la lecture passe par le limiteur de rcord, au volume de vos réglages.</p>
        <ul class="sounds" data-testid="market-sounds">
          {#each detail.sounds as sound (sound.id)}
            <li>
              <span class="grow">{SOUND_LABELS[sound.id as SoundId] ?? sound.id}</span>
              <span class="ui-hint num">{(sound.duration_ms / 1000).toFixed(1).replace(".", ",")} s</span>
              <button
                type="button"
                class="button-quiet ui-compact"
                aria-label={`Écouter : ${SOUND_LABELS[sound.id as SoundId] ?? sound.id}`}
                data-testid={`market-listen-${sound.id}`}
                disabled={listening !== null}
                onclick={() => void listen(sound)}
              >
                <Icon name="volume" size={14} />
                {listening === sound.id ? "Lecture…" : "Écouter"}
              </button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section class="block" aria-labelledby="market-versions">
      <h5 id="market-versions">Versions</h5>
      <ul class="versions" data-testid="market-versions">
        {#each detail.versions as version (version.id)}
          <li>
            <div class="ui-row">
              <strong class="num">v{version.version}</strong>
              <span class="ui-hint num">{formatDate(version.created_at)} · {formatBytes(version.size)}</span>
              {#if version.id === detail.version_id}
                <span class="ui-badge">Actuelle</span>
              {/if}
            </div>
            <code class="hash" data-testid="market-version-sha">SHA-256 {version.sha256}</code>
            {#if version.release_notes !== ""}
              <p class="notes"><bdi>{version.release_notes}</bdi></p>
            {/if}
          </li>
        {/each}
      </ul>
    </section>

    <section class="block" aria-labelledby="market-ratings">
      <h5 id="market-ratings">Avis</h5>
      {#if canRate}
        <form class="rate" onsubmit={(event) => { event.preventDefault(); void rate(); }} data-testid="market-rate-form">
          <fieldset class="stars">
            <legend>Votre note</legend>
            {#each [1, 2, 3, 4, 5] as value (value)}
              <label class="star" class:on={stars >= value}>
                <input class="sr-only" type="radio" name="market-stars" value={value} checked={stars === value} data-testid={`market-star-${value}`} onchange={() => (stars = value)} />
                <Icon name="star" size={18} />
                <span class="sr-only">{value} étoile{value > 1 ? "s" : ""} sur 5</span>
              </label>
            {/each}
          </fieldset>
          <label class="ui-form-label">
            Commentaire (facultatif)
            <textarea class="ui-field" rows="3" maxlength={REVIEW_MAX} bind:value={review} data-testid="market-review"></textarea>
          </label>
          {#if reviewIssue !== null}
            <p class="ui-hint warn">{reviewIssue}</p>
          {/if}
          <div class="ui-actions">
            <button type="submit" class="button-primary ui-compact" data-testid="market-rate" disabled={busy !== null || stars < 1 || reviewIssue !== null}>
              {busy === "rate" ? "Envoi…" : detail.my_rating !== null ? "Modifier mon avis" : "Publier mon avis"}
            </button>
            {#if detail.my_rating !== null}
              <button type="button" class="button-ghost ui-compact" data-testid="market-unrate" disabled={busy !== null} onclick={() => void unrate()}>Retirer mon avis</button>
            {/if}
          </div>
        </form>
      {:else if mine}
        <p class="ui-hint">Vous ne pouvez pas noter votre propre création.</p>
      {:else}
        <p class="ui-hint">Installez ce mod pour pouvoir le noter.</p>
      {/if}
      {#if ratings.length === 0}
        <p class="ui-empty" data-testid="market-ratings-empty">Aucun avis pour l'instant.</p>
      {:else}
        <ul class="ratings" data-testid="market-ratings">
          {#each ratings as rating (rating.user.id)}
            <li>
              <div class="ui-row">
                <span class="rating-stars" role="img" aria-label={`${rating.stars} sur 5`}>
                  {#each [1, 2, 3, 4, 5] as value (value)}
                    <span class:lit={rating.stars >= value}><Icon name="star" size={12} /></span>
                  {/each}
                </span>
                <bdi class="mod-text">{rating.user.username}</bdi>
                <span class="ui-hint num">{formatDate(rating.updated_at)}</span>
              </div>
              {#if rating.review !== ""}
                <p class="review"><bdi>{rating.review}</bdi></p>
              {/if}
            </li>
          {/each}
        </ul>
        {#if !ratingsDone}
          <button type="button" class="button-ghost ui-compact" disabled={busy !== null} onclick={() => void moreRatings()}>
            {busy === "more" ? "Chargement…" : "Afficher plus d'avis"}
          </button>
        {/if}
      {/if}
    </section>
  {/if}
</div>

{#if reportOpen && detail !== null}
  <div class="ui-overlay">
    <button type="button" class="ui-backdrop" aria-label="Annuler le signalement" tabindex="-1" onclick={() => busy !== "report" && closeReport()}></button>
    <div
      class="ui-dialog report"
      role="dialog"
      aria-modal="true"
      aria-labelledby="market-report-title"
      data-testid="market-report-dialog"
      use:focusTrap
    >
      <form class="report-form" onsubmit={(event) => { event.preventDefault(); void sendReport(); }}>
      <div class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name="flag" size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id="market-report-title">Signaler « <bdi class="mod-text">{detail.name}</bdi> »</h2>
          <p class="ui-dialog-subtitle">Le signalement est transmis à l'administration de l'instance, avec votre nom d'utilisateur.</p>
        </div>
      </div>
      <div class="ui-dialog-body">
        <label class="ui-form-label">
          Motif (obligatoire)
          <textarea class="ui-field" rows="4" maxlength={REASON_MAX} bind:this={reportField} bind:value={reportReason} data-testid="market-report-reason"></textarea>
        </label>
        <p class="ui-hint num">{Array.from(reportReason.trim()).length} / {REASON_MAX}</p>
        {#if reportReason !== "" && reportIssue !== null}
          <p class="ui-hint warn">{reportIssue}</p>
        {/if}
        {#if error !== null}
          <p class="ui-alert danger" role="alert">{error}</p>
        {/if}
      </div>
      <footer class="ui-dialog-foot">
        <button type="button" class="button-quiet" disabled={busy === "report"} onclick={closeReport}>Annuler</button>
        <button type="submit" class="button-danger" data-testid="market-report-send" disabled={busy !== null || reportIssue !== null}>
          {busy === "report" ? "Envoi…" : "Envoyer le signalement"}
        </button>
      </footer>
      </form>
    </div>
  </div>
{/if}

{#if declarative !== null}
  {#await loadConsent() then loaded}
    <loaded.default
      mod={declarative.mod}
      analysis={declarative.analysis}
      replacing={declarative.replacing}
      busy={consentBusy}
      error={consentError}
      onconfirm={() => void confirmDeclarative()}
      oncancel={() => (declarative = null)}
    />
  {:catch}
    <p class="ui-alert warning" role="alert">Fenêtre de confirmation indisponible hors ligne : l'installation est annulée.</p>
  {/await}
{/if}

{#if pluginOffer !== null}
  {#await loadPluginConsent() then loaded}
    <loaded.default
      mod={pluginOffer.mod}
      mode={pluginOffer.mode}
      added={pluginOffer.added}
      homonym={pluginOffer.homonym}
      busy={consentBusy}
      error={consentError}
      onconfirm={() => void confirmPlugin()}
      oncancel={() => void cancelPlugin()}
    />
  {:catch}
    <p class="ui-alert warning" role="alert">Fenêtre de consentement indisponible hors ligne : l'installation est annulée.</p>
  {/await}
{/if}

<style>
  .detail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .top {
    justify-content: flex-start;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
  }
  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .titles {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .name {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-semibold);
    overflow-wrap: anywhere;
  }
  .name:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .byline,
  .meta {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .actions {
    flex-wrap: wrap;
  }
  .summary {
    margin: 0;
    color: var(--rcord-text-normal);
    overflow-wrap: anywhere;
  }
  .preview {
    display: block;
    max-width: 100%;
    max-height: 240px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    object-fit: contain;
    align-self: flex-start;
  }
  .about,
  .block {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  h5 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .description,
  .notes,
  .review {
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .perms,
  .sounds,
  .versions,
  .ratings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .perms li,
  .versions li,
  .ratings li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .sounds li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .hash {
    color: var(--rcord-text-muted);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    overflow-wrap: anywhere;
    user-select: all;
  }
  .code {
    width: 100%;
    min-height: 200px;
    padding: 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    box-sizing: border-box;
    resize: vertical;
  }
  .trial {
    position: sticky;
    bottom: 8px;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-strong);
    border-radius: var(--rcord-radius-md);
  }
  .trial-text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .rate {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .stars {
    display: flex;
    align-items: center;
    gap: 2px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .stars legend {
    float: left;
    margin-right: 8px;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .star {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .star.on,
  .rating-stars .lit {
    color: var(--rcord-text-warning);
  }
  .star:hover {
    background-color: var(--rcord-bg-hover);
  }
  .star:focus-within {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .rating-stars {
    display: inline-flex;
    color: var(--rcord-text-muted);
  }
  .warn {
    color: var(--rcord-text-warning);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .report {
    width: min(480px, 100%);
  }
  .report-form {
    display: contents;
  }
  .report .ui-dialog-title {
    white-space: normal;
  }
  .ui-alert {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  @media (max-width: 767px) {
    .actions :global(button) {
      flex: 1 1 auto;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .trial {
      transition: none;
    }
  }
</style>
