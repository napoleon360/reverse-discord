<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    CSS_BUDGET_BYTES,
    RADIUS_MAX,
    RADIUS_MIN,
    WALLPAPER_MAX_BYTES,
    addTheme,
    cssBytes,
    guidedActive,
    moveTheme,
    renameTheme,
    replaceThemeCss,
    sanitizeUserCss,
    themeFileName,
    themeName,
    toggleTheme,
    totalBytes,
  } from "../../lib/customTheme";
  import type { CssIssue, Density, GuidedTheme, UserTheme } from "../../lib/customTheme";
  import { shownKeys } from "../../lib/modKeys";
  import { NOTICE_AFTER } from "../../lib/mods/guardLoop";
  import { effectText, nextText, troubleText } from "../../lib/mods/guardNotice";
  import { checkBeforeImport, checkMods, guardView, holdNotice, watchMods } from "../../lib/mods/guardWatch";
  import { reloadPacks } from "../../lib/mods/packLink";
  import { MODS_TABS, modsTab, offerPublication } from "../../lib/mods/modsTab";
  import { blockedFor, marketRegistry } from "../../lib/mods/marketRegistry";
  import type { ModsTab } from "../../lib/mods/modsTab";
  import type { VerifiedMod } from "../../lib/mods/modFormat";
  import type { PackDraft, SoundAnalysis } from "../../lib/mods/soundPacks";
  import { SAFE_MODE_EVENT, enterSafeMode, restartInSafeMode, secretBehind } from "../../lib/safeMode";
  import { app } from "../../lib/store";
  import {
    GUIDED_UNSAVED,
    changeThemes,
    deleteTheme,
    dropWallpaper,
    exportTheme,
    patchGuided as keepGuided,
    loadStudio,
    markSafeMode,
    newThemeId,
    resetGuided,
    resumeCustomCss,
    storeWallpaper,
    studio,
  } from "../../lib/themeStudio";
  import RcordSelect from "../RcordSelect.svelte";
  import Icon from "../Icon.svelte";
  import RcordSlider from "../RcordSlider.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type ColorKey = "accent" | "backgroundMain" | "backgroundSidebar" | "backgroundPanels";

  const COLORS: ReadonlyArray<{ key: ColorKey; label: string; fallback: string }> = [
    { key: "accent", label: "Couleur d'accentuation", fallback: "#6366f1" },
    { key: "backgroundMain", label: "Fond principal", fallback: "#1d212a" },
    { key: "backgroundSidebar", label: "Barre latérale", fallback: "#171a21" },
    { key: "backgroundPanels", label: "Panneaux et cartes", fallback: "#252a36" },
  ];
  const FONTS: readonly string[] = [
    "Segoe UI",
    "Segoe UI Variable Text",
    "Inter",
    "Arial",
    "Calibri",
    "Verdana",
    "Tahoma",
    "Trebuchet MS",
    "Georgia",
    "Cascadia Code",
    "Consolas",
  ];
  const DENSITIES: ReadonlyArray<{ value: Density; label: string }> = [
    { value: "compact", label: "Compacte" },
    { value: "default", label: "Standard" },
    { value: "spacious", label: "Aérée" },
  ];
  const EDIT_APPLY_MS = 200;
  const SAVE_FAILED = "Enregistrement impossible : l'espace de stockage du navigateur est peut-être plein.";

  type Props = { ongo?: (section: "voice", anchor: string) => void };

  let { ongo }: Props = $props();

  let editingId = $state<string | null>(null);
  let editorText = $state("");
  let editorError = $state<string | null>(null);
  let importNotice = $state<string | null>(null);
  let importError = $state<string | null>(null);
  let guidedError = $state<string | null>(null);
  let wallpaperError = $state<string | null>(null);
  let wallpaperBusy = $state(false);
  let applyTimer: ReturnType<typeof setTimeout> | null = null;
  let pending = $state<{ mod: VerifiedMod; analysis: Map<string, SoundAnalysis>; replacing: string | null; unverified: boolean } | null>(null);
  let modBusy = $state(false);
  let modChecking = $state(false);
  let modError = $state<string | null>(null);
  let modNotice = $state<{ lead: string; name: string; tail: string } | null>(null);
  let consentError = $state<string | null>(null);
  let creatorDraft = $state<PackDraft | null>(null);
  let creatorKey = $state(0);
  let exportingId = $state<string | null>(null);

  const loadPacksPanel = () => import("../mods/SoundPacksPanel.svelte");
  const loadPluginsPanel = () => import("../plugins/PluginsPanel.svelte");
  const loadCreator = () => import("../mods/SoundPackCreator.svelte");
  const loadConsent = () => import("../mods/ModConsentModal.svelte");
  const loadMarket = () => import("../mods/MarketplacePanel.svelte");
  const loadCreations = () => import("../mods/MyCreations.svelte");

  const themes = $derived($studio.themes);
  const guided = $derived($studio.guided);
  const used = $derived(totalBytes(themes));
  const usedPercent = $derived(Math.min(100, Math.round((used / CSS_BUDGET_BYTES) * 100)));
  const editing = $derived(themes.find((theme) => theme.id === editingId) ?? null);
  const editorIssues = $derived<CssIssue[]>(editingId === null ? [] : sanitizeUserCss(editorText).issues);
  const behind = secretBehind();

  function onSafeMode(event: Event): void {
    const detail = (event as CustomEvent<{ on: boolean }>).detail;
    markSafeMode(detail.on);
  }

  function selectTab(next: ModsTab): void {
    modsTab.set(next);
    modError = null;
  }

  function onTabKey(event: KeyboardEvent): void {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") {
      return;
    }
    event.preventDefault();
    const index = MODS_TABS.findIndex((tab) => tab.id === $modsTab);
    const next = MODS_TABS[(index + (event.key === "ArrowRight" ? 1 : MODS_TABS.length - 1)) % MODS_TABS.length];
    selectTab(next.id);
    document.getElementById(`mods-tab-${next.id}`)?.focus();
  }

  async function resumeAll(): Promise<void> {
    await resumeCustomCss();
    await reloadPacks();
  }

  async function checkMod(file: File): Promise<void> {
    if (modChecking || modBusy) {
      return;
    }
    modError = null;
    modNotice = null;
    if (!/\.rcordmod$/i.test(file.name)) {
      modError = `${file.name} : seuls les fichiers .rcordmod sont acceptés ici.`;
      return;
    }
    modChecking = true;
    try {
      const packs = await import("../../lib/mods/soundPacks");
      const fresh = await checkBeforeImport();
      const check = await packs.checkModFile(file);
      if (!check.ok) {
        modError = `${file.name} refusé : ${check.message}`;
        return;
      }
      let replacing: string | null = null;
      if (check.mod.manifest.class === "theme") {
        const { replacedTheme } = await import("../../lib/mods/themeMods");
        replacing = replacedTheme(themes, check.mod.manifest.id)?.name ?? null;
      } else {
        await packs.loadPacks();
        const { get } = await import("svelte/store");
        replacing = get(packs.packState).packs.find((pack) => pack.modId === check.mod.manifest.id)?.name ?? null;
      }
      consentError = null;
      pending = { mod: check.mod, analysis: check.analysis, replacing, unverified: !fresh };
    } catch {
      modError = "La vérification du mod a échoué : rechargez la page puis réessayez.";
    } finally {
      modChecking = false;
    }
  }

  async function installTheme(mod: VerifiedMod): Promise<string | null> {
    const { installThemeMod } = await import("../../lib/mods/themeMods");
    const outcome = await installThemeMod(mod);
    return outcome.ok ? null : outcome.error;
  }

  function saveChange(change: Parameters<typeof changeThemes>[0]): Promise<string | null> {
    return changeThemes(change).catch(() => SAVE_FAILED);
  }

  async function edit(change: Parameters<typeof changeThemes>[0]): Promise<void> {
    importError = await saveChange(change);
  }

  function toggleUserTheme(theme: UserTheme, on: boolean): void {
    const block = blockedFor($marketRegistry, "theme", theme.id);
    if (on && block !== null) {
      importError = `Ce thème a été révoqué par l'administration de l'instance et reste désactivé. Motif : ${block.reason}`;
      return;
    }
    void edit((list) => toggleTheme(list, theme.id, on));
  }

  async function rename(theme: UserTheme, field: HTMLInputElement): Promise<void> {
    const name = field.value;
    await edit((list) => renameTheme(list, theme.id, name));
    if (field.value === name) {
      field.value = themes.find((entry) => entry.id === theme.id)?.name ?? name;
    }
  }

  async function publishTheme(theme: UserTheme): Promise<void> {
    importError = null;
    const { themeArchive, themeModId } = await import("../../lib/mods/themeMods");
    offerPublication({
      kind: "theme",
      name: theme.name,
      manifestId: themeModId(theme),
      version: theme.origin?.version ?? "1.0.0",
      build: (version) => themeArchive(theme, $app.user?.username ?? "", version),
    });
  }

  async function confirmMod(): Promise<void> {
    if (pending === null || modBusy) {
      return;
    }
    modBusy = true;
    consentError = null;
    const { mod, analysis } = pending;
    try {
      if (mod.manifest.class === "theme") {
        const failure = await installTheme(mod);
        if (failure !== null) {
          consentError = failure;
          return;
        }
        modsTab.set("appearance");
        modNotice = { lead: "Thème « ", name: mod.manifest.name, tail: " » installé et activé." };
      } else {
        const { installSoundPack } = await import("../../lib/mods/soundPacks");
        const outcome = await installSoundPack(mod, analysis, "import");
        if (!outcome.ok) {
          consentError = outcome.error;
          return;
        }
        modsTab.set("sounds");
        modNotice = { lead: "Pack de sons « ", name: mod.manifest.name, tail: " » installé et activé en tête de liste." };
      }
      pending = null;
    } catch {
      consentError = "L'installation a échoué : l'espace de stockage du navigateur est peut-être plein.";
    } finally {
      modBusy = false;
    }
  }

  function pickMod(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file !== null) {
      void checkMod(file);
    }
  }

  async function exportThemeMod(theme: UserTheme): Promise<void> {
    if (exportingId !== null) {
      return;
    }
    exportingId = theme.id;
    importError = null;
    try {
      const [{ themeArchive }, packs] = await Promise.all([import("../../lib/mods/themeMods"), import("../../lib/mods/soundPacks")]);
      const archive = await themeArchive(theme, $app.user?.username ?? "");
      const check = await packs.checkModBytes(archive);
      if (!check.ok) {
        importError = `Ce thème ne peut pas être exporté en .rcordmod : ${check.message}`;
        return;
      }
      packs.downloadArchive(archive, theme.name);
    } catch {
      importError = "L'export de ce thème en .rcordmod a échoué.";
    } finally {
      exportingId = null;
    }
  }

  function editPack(draft: PackDraft | null): void {
    if (draft === null) {
      modError = "Ce pack ne peut pas être modifié : un de ses sons est illisible dans la base locale.";
      return;
    }
    creatorDraft = draft;
    creatorKey += 1;
    requestAnimationFrame(() => document.getElementById("settings-anchor-pack-creator")?.scrollIntoView({ block: "start" }));
  }

  function packSaved(notice: { lead: string; name: string; tail: string }): void {
    modNotice = notice;
    creatorDraft = null;
    creatorKey += 1;
    document.getElementById("settings-anchor-sound-packs")?.scrollIntoView({ block: "start" });
  }

  onMount(() => {
    void loadStudio();
    window.addEventListener(SAFE_MODE_EVENT, onSafeMode);
    watchMods("settings");
    holdNotice(true);
  });

  onDestroy(() => {
    holdNotice(false);
    window.removeEventListener(SAFE_MODE_EVENT, onSafeMode);
    if (applyTimer !== null) {
      clearTimeout(applyTimer);
      flushEditor();
    }
  });

  function patchGuided(patch: Partial<GuidedTheme>): void {
    guidedError = keepGuided(patch) ? null : GUIDED_UNSAVED;
  }

  function colorValue(key: ColorKey, fallback: string): string {
    return guided[key] ?? fallback;
  }

  async function importFiles(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const files = Array.from(input.files ?? []);
    input.value = "";
    importError = null;
    importNotice = null;
    const read: { name: string; theme: UserTheme }[] = [];
    for (const file of files) {
      if (!/\.css$/i.test(file.name)) {
        importError = `${file.name} : seuls les fichiers .css sont acceptés.`;
        continue;
      }
      if (file.size > CSS_BUDGET_BYTES) {
        importError = `${file.name} dépasse le plafond de 256 Ko.`;
        continue;
      }
      read.push({ name: file.name, theme: { id: newThemeId(), name: themeName(file.name), enabled: true, css: await file.text(), updatedAt: Date.now() } });
    }
    if (read.length === 0) {
      return;
    }
    let added = 0;
    let blocked = 0;
    const failure = await saveChange((list) =>
      read.reduce((kept, { name, theme }) => {
        const outcome = addTheme(kept, theme);
        if (!outcome.ok) {
          importError = `${name} : ${outcome.error}`;
          return kept;
        }
        added += 1;
        blocked += sanitizeUserCss(theme.css).issues.length;
        return outcome.themes;
      }, list),
    );
    if (failure !== null) {
      importError = failure;
    } else if (added > 0) {
      importNotice = `${added} thème${added > 1 ? "s" : ""} importé${added > 1 ? "s" : ""}${
        blocked > 0 ? ` : ${blocked} règle${blocked > 1 ? "s" : ""} bloquée${blocked > 1 ? "s" : ""} par la sécurité` : ""
      }.`;
    }
  }

  async function createTheme(): Promise<void> {
    const created: UserTheme = {
      id: newThemeId(),
      name: `Mon thème ${themes.length + 1}`,
      enabled: true,
      css: ":root {\n  --rcord-brand: #8b5cf6;\n}\n",
      updatedAt: Date.now(),
    };
    await edit((list) => addTheme(list, created));
    if (importError === null) {
      openEditor(created);
    }
  }

  function openEditor(theme: UserTheme): void {
    flushEditor();
    editingId = theme.id;
    editorText = theme.css;
    editorError = null;
  }

  function flushEditor(): void {
    if (applyTimer !== null) {
      clearTimeout(applyTimer);
      applyTimer = null;
    }
    if (editingId === null) {
      return;
    }
    const current = themes.find((theme) => theme.id === editingId);
    if (current === undefined || current.css === editorText) {
      return;
    }
    const [id, css] = [editingId, editorText];
    void saveChange((list) => replaceThemeCss(list, id, css, Date.now())).then((refusal) => {
      if (editingId === id) {
        editorError = refusal;
      }
    });
  }

  function onEdit(): void {
    if (applyTimer !== null) {
      clearTimeout(applyTimer);
    }
    applyTimer = setTimeout(flushEditor, EDIT_APPLY_MS);
  }

  function closeEditor(): void {
    flushEditor();
    editingId = null;
  }

  async function remove(theme: UserTheme): Promise<void> {
    if (editingId === theme.id) {
      editingId = null;
    }
    importError = await deleteTheme(theme.id).then(
      () => null,
      () => SAVE_FAILED,
    );
  }

  async function pickWallpaper(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null) {
      return;
    }
    wallpaperBusy = true;
    wallpaperError = await storeWallpaper(file).catch(() => SAVE_FAILED);
    wallpaperBusy = false;
  }

  async function removeWallpaper(): Promise<void> {
    wallpaperError = await dropWallpaper().then(
      () => null,
      () => SAVE_FAILED,
    );
  }
</script>

<div class="pane" data-testid="settings-panel-custom-css">
  <section class="safety" class:on={$studio.safeMode} id="settings-anchor-safe-mode" data-testid="css-safety">
    <div class="grow">
      <strong>{$studio.safeMode ? "Mode sans échec actif" : "Personnalisation 100 % locale, propre à ce compte"}</strong>
      <span>
        {#if $studio.safeMode}
          Thèmes, CSS personnalisé, personnalisation guidée, image de fond, packs de sons et plugins JavaScript sont
          désactivés. Vous pouvez corriger ou supprimer un mod ci-dessous sans qu'il s'applique, puis réactiver.
        {:else}
          Rien de ce qui est réglé ici n'est envoyé au serveur ni visible par les autres, et les autres comptes de cet
          appareil gardent leur propre personnalisation. Thèmes et packs de sons
          n'exécutent aucun code ; un plugin JavaScript ne tourne qu'après votre accord, isolé, sans réseau ni accès à vos
          messages. Votre personnalisation est en pause tant qu'un écran sensible est affiché : saisie d'un mot de passe
          ou d'un code (connexion, « Mon compte », Panneau Admin), secret montré à l'écran (conversation secrète, clés,
          codes, jeton d'un robot), décision à prendre (accord donné à un mod, lien masqué à ouvrir, robot à ajouter, identité
          demandée par une activité). En cas d'écran illisible : {shownKeys("Ctrl+Maj+F12")}, le bouton « Mode sans
          échec » en bas à gauche ou l'adresse ?safemode=1.
        {/if}
      </span>
    </div>
    <div class="safety-actions">
      {#if $studio.safeMode}
        <button type="button" class="button-primary" data-testid="safe-mode-resume" onclick={() => void resumeAll()}>
          Réactiver la personnalisation
        </button>
      {:else}
        <button type="button" class="button-secondary" data-testid="safe-mode-enter" onclick={() => enterSafeMode("settings")}>
          Mode sans échec
        </button>
      {/if}
      <button type="button" class="button-ghost" data-testid="safe-mode-restart" onclick={restartInSafeMode}>
        Redémarrer en mode sans échec
      </button>
    </div>
  </section>
  {#if $guardView.trouble !== null && $guardView.failures >= NOTICE_AFTER}
    <div class="ui-alert warning" data-testid="mods-check-failed" data-trouble={$guardView.trouble}>
      <span class="grow">
        <span role="status">{troubleText($guardView.trouble)} {effectText(true, true)}</span>
        <span data-testid="mods-check-next">{$guardView.phase === "checking" ? "Nouvel essai en cours…" : nextText($guardView.nextAt)}</span>
      </span>
      {#if $guardView.trouble === "version"}
        <button type="button" class="button-secondary ui-compact" data-testid="mods-check-reload" onclick={() => window.location.reload()}>Recharger la page</button>
      {:else}
        <button type="button" class="button-secondary ui-compact" data-testid="mods-check-retry" disabled={$guardView.phase === "checking"} onclick={() => void checkMods()}>
          {$guardView.phase === "checking" ? "Vérification…" : "Réessayer"}
        </button>
      {/if}
    </div>
  {/if}
  {#if $studio.loaded && !$studio.safeMode && !$studio.applied && (themes.some((theme) => theme.enabled) || guidedActive(guided))}
    <p class="ui-alert danger" role="alert" data-testid="css-rejected">
      Le navigateur a refusé le CSS compilé lors de la vérification finale : il n'est pas appliqué. Retirez la dernière
      modification ou désactivez un thème.
    </p>
  {/if}

  {#if behind && !$studio.safeMode}
    <p class="ui-alert" data-testid="theme-paused">
      Une conversation secrète est ouverte derrière les paramètres : vos thèmes et votre personnalisation sont en pause.
      Quittez-la pour les voir s'appliquer ; vos réglages sont enregistrés normalement.
    </p>
  {/if}

  <div class="ui-tabs" role="tablist" aria-label="Personnalisation et modding" data-testid="mods-tabs">
    {#each MODS_TABS as tab (tab.id)}
      <button
        type="button"
        class="ui-tab"
        role="tab"
        id={`mods-tab-${tab.id}`}
        aria-selected={$modsTab === tab.id}
        aria-controls="mods-panel"
        tabindex={$modsTab === tab.id ? 0 : -1}
        data-testid={`mods-tab-${tab.id}`}
        onclick={() => selectTab(tab.id)}
        onkeydown={onTabKey}
      >
        {tab.label}
      </button>
    {/each}
  </div>
  {#if modNotice}
    <p class="ui-alert success" role="status" data-testid="mod-notice">
      <span>{modNotice.lead}<bdi class="mod-text" data-testid="mod-notice-name">{modNotice.name}</bdi>{modNotice.tail}</span>
    </p>
  {/if}
  {#if modError}
    <p class="ui-alert warning" role="alert" data-testid="mod-error">{modError}</p>
  {/if}

  <div class="tab-panel" id="mods-panel" role="tabpanel" aria-labelledby={`mods-tab-${$modsTab}`}>
  {#if $modsTab === "appearance"}
  <fieldset class="ui-section" id="settings-anchor-guided">
    <legend>Personnalisation guidée</legend>
    <div class="colors">
      {#each COLORS as color (color.key)}
        <div class="color">
          <label class="color-pick">
            <input
              type="color"
              value={colorValue(color.key, color.fallback)}
              data-testid={`guided-${color.key}`}
              onchange={(event) => patchGuided({ [color.key]: (event.currentTarget as HTMLInputElement).value })}
            />
            <span>{color.label}</span>
          </label>
          <button
            type="button"
            class="button-ghost ui-compact"
            disabled={guided[color.key] === null}
            onclick={() => patchGuided({ [color.key]: null })}
          >
            Thème
          </button>
        </div>
      {/each}
    </div>
    <label class="ui-form-label">
      Police locale
      <RcordSelect
        testid="guided-font"
        value={guided.font ?? ""}
        options={[{ value: "", label: "Police du thème" }, ...FONTS.map((font) => ({ value: font, label: font }))]}
        onchange={(value) => patchGuided({ font: value === "" ? null : value })}
      />
    </label>
    <RcordSlider
      label="Rayon des coins"
      testid="guided-radius"
      min={RADIUS_MIN}
      max={RADIUS_MAX}
      value={guided.radius ?? 8}
      marks={[0, 4, 8, 12, 16, 20]}
      format={(value) => `${value} px`}
      onchange={(value) => patchGuided({ radius: value })}
    />
    <label class="ui-form-label">
      Densité de l'interface
      <RcordSelect
        testid="guided-density"
        value={guided.density}
        options={DENSITIES}
        onchange={(value) => patchGuided({ density: value })}
      />
    </label>
    <RcordSlider
      label="Opacité des cartes"
      testid="guided-opacity"
      min={40}
      max={100}
      step={5}
      value={guided.cardOpacity}
      format={(value) => `${value} %`}
      onchange={(value) => patchGuided({ cardOpacity: value })}
    />
    <RcordSlider
      label="Flou derrière les cartes"
      testid="guided-blur"
      min={0}
      max={24}
      value={guided.cardBlur}
      format={(value) => `${value} px`}
      onchange={(value) => patchGuided({ cardBlur: value })}
    />
    <div class="ui-actions">
      <button type="button" class="button-ghost" data-testid="guided-reset" onclick={() => (guidedError = resetGuided() ? null : GUIDED_UNSAVED)}>
        Réinitialiser la personnalisation guidée
      </button>
    </div>
    {#if guidedError}
      <p class="ui-alert warning" role="status" data-testid="guided-error">{guidedError}</p>
    {/if}
  </fieldset>

  <fieldset class="ui-section" id="settings-anchor-wallpaper" disabled={wallpaperBusy}>
    <legend>Image de fond</legend>
    <div class="ui-actions">
      <label class="button-primary file">
        {wallpaperBusy ? "Enregistrement…" : "Choisir une image"}
        <input type="file" accept="image/png,image/jpeg,image/webp" data-testid="wallpaper-input" onchange={(event) => void pickWallpaper(event)} />
      </label>
      {#if $studio.wallpaperName !== null}
        <span class="ui-hint" data-testid="wallpaper-name">{$studio.wallpaperName}</span>
        <button type="button" class="button-ghost" data-testid="wallpaper-remove" onclick={() => void removeWallpaper()}>Retirer</button>
      {/if}
    </div>
    <p class="ui-hint">
      PNG, JPEG ou WebP de {Math.round(WALLPAPER_MAX_BYTES / 1024 / 1024)} Mo au plus, gardée dans la base locale du
      navigateur (IndexedDB), pour ce compte seulement. L'opacité des cartes règle aussi la transparence des fonds au-dessus de l'image.
    </p>
    {#if wallpaperError}
      <p class="ui-alert warning" role="status" data-testid="wallpaper-error">{wallpaperError}</p>
    {/if}
  </fieldset>

  <fieldset class="ui-section" id="settings-anchor-themes">
    <legend>Thèmes CSS</legend>
    <div class="budget">
      <div class="ui-meter" role="progressbar" aria-label="Plafond du CSS personnalisé" aria-valuemin="0" aria-valuemax="100" aria-valuenow={usedPercent}>
        <span style:width={`${usedPercent}%`}></span>
      </div>
      <span class="ui-hint" data-testid="css-budget">{Math.ceil(used / 1024)} Ko sur 256 Ko</span>
    </div>
    <div class="ui-actions">
      <label class="button-primary file">
        Importer des fichiers .css
        <input type="file" accept=".css,text/css" multiple data-testid="css-import-input" onchange={(event) => void importFiles(event)} />
      </label>
      <label class="button-secondary file" class:busy={modChecking}>
        {modChecking ? "Vérification…" : "Importer un thème .rcordmod"}
        <input type="file" accept=".rcordmod,application/zip" disabled={modChecking} data-testid="theme-mod-import" onchange={pickMod} />
      </label>
      <button type="button" class="button-secondary" data-testid="css-new-theme" onclick={() => void createTheme()}>
        Nouveau thème
      </button>
    </div>
    {#if importNotice}
      <p class="ui-alert success" role="status" data-testid="css-import-notice">{importNotice}</p>
    {/if}
    {#if importError}
      <p class="ui-alert warning" role="status" data-testid="css-import-error">{importError}</p>
    {/if}
    {#if themes.length === 0}
      <p class="ui-empty">Aucun thème importé.</p>
    {:else}
      <ul class="themes" data-testid="css-theme-list">
        {#each themes as theme, index (theme.id)}
          <li class="ui-row theme" class:editing={theme.id === editingId} data-testid="css-theme-item" data-theme-name={theme.name}>
            <RcordSwitch
              bare
              label={`Activer le thème ${theme.origin?.modId ?? `n° ${index + 1} de la liste`}`}
              bind:checked={() => theme.enabled, (on) => toggleUserTheme(theme, on)}
              testid="css-theme-toggle"
            />
            <span class="grow">
              <input
                class="name"
                type="text"
                value={theme.name}
                maxlength="64"
                aria-label="Nom du thème"
                onchange={(event) => void rename(theme, event.currentTarget as HTMLInputElement)}
              />
              <span class="ui-hint">{Math.ceil(cssBytes(theme.css) / 1024)} Ko</span>
              {#if blockedFor($marketRegistry, "theme", theme.id) !== null}
                <span class="ui-badge danger" data-testid="css-theme-revoked">Révoqué</span>
              {/if}
            </span>
            <button type="button" class="icon-text" aria-label="Monter" disabled={index === 0} onclick={() => void edit((list) => moveTheme(list, theme.id, -1))}><Icon name="arrow-up" size={16} /></button>
            <button type="button" class="icon-text" aria-label="Descendre" disabled={index === themes.length - 1} onclick={() => void edit((list) => moveTheme(list, theme.id, 1))}><Icon name="arrow-down" size={16} /></button>
            <button type="button" class="button-ghost ui-compact" data-testid="css-theme-edit" onclick={() => (theme.id === editingId ? closeEditor() : openEditor(theme))}>
              {theme.id === editingId ? "Fermer" : "Éditer"}
            </button>
            <button type="button" class="button-ghost ui-compact" onclick={() => exportTheme(theme, themeFileName(theme.name))}>Exporter .css</button>
            <button type="button" class="button-ghost ui-compact" data-testid="theme-mod-export" disabled={exportingId !== null} onclick={() => void exportThemeMod(theme)}>
              {exportingId === theme.id ? "Export…" : "Exporter .rcordmod"}
            </button>
            <button type="button" class="button-ghost ui-compact" data-testid="theme-publish" onclick={() => void publishTheme(theme)}>
              Publier sur le Marketplace
            </button>
            <button type="button" class="button-ghost ui-compact danger" onclick={() => void remove(theme)}>Supprimer</button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if editing !== null}
      <div class="editor">
        <label class="ui-form-label">
          <span>Édition en direct : « <bdi class="mod-text" data-testid="css-editing-name">{editing.name}</bdi> »</span>
          <textarea
            class="code"
            spellcheck="false"
            autocapitalize="off"
            rows="14"
            bind:value={editorText}
            oninput={onEdit}
            data-testid="css-theme-editor"
          ></textarea>
        </label>
        {#if editorError}
          <p class="ui-alert danger" role="alert">{editorError}</p>
        {/if}
        {#if editorIssues.length > 0}
          <ul class="issues" data-testid="css-issues" aria-live="polite">
            {#each editorIssues.slice(0, 12) as issue, index (index)}
              <li data-kind={issue.kind}>
                <strong>Ligne {issue.line}</strong> — {issue.message}
                {#if issue.excerpt !== ""}
                  <code>{issue.excerpt}</code>
                {/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="ui-hint" data-testid="css-issues-none">Aucune règle bloquée : tout ce CSS s'applique.</p>
        {/if}
      </div>
    {/if}
    <p class="ui-hint">
      Les thèmes surchargent les jetons --rcord-* (par exemple --rcord-bg-primary, --rcord-brand, --rcord-radius-md)
      ou n'importe quel sélecteur. Sont bloqués : @import, url() hors images intégrées data: et fragments #, les
      schémas javascript: et vbscript:, expression(), behavior, -moz-binding, les @font-face externes et les sélecteurs
      visant des mots de passe, jetons ou codes, ainsi que toute règle qui vise une zone protégée (connexion, sudo,
      passkeys, code QR, conversation secrète) ou un z-index de la plage réservée à rcord (2 000 000 000 et plus).
      L'accrochage du défilement (scroll-snap-type) reste sans effet. Plafond : 256 Ko pour tous les thèmes réunis.
      Un thème .rcordmod passe par les mêmes contrôles et ne peut contenir que du CSS et un aperçu.
    </p>
  </fieldset>
  {:else if $modsTab === "market"}
    {#await loadMarket()}
      <p class="ui-hint" role="status">Chargement du Marketplace…</p>
    {:then loaded}
      <loaded.default safe={$studio.safeMode} />
    {:catch}
      <p class="ui-alert warning" role="status" data-testid="lazy-offline">Marketplace indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {:else if $modsTab === "creations"}
    {#await loadCreations()}
      <p class="ui-hint" role="status">Chargement de vos créations…</p>
    {:then loaded}
      <loaded.default safe={$studio.safeMode} />
    {:catch}
      <p class="ui-alert warning" role="status" data-testid="lazy-offline">Vos créations sont indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {:else if $modsTab === "plugins"}
    {#await loadPluginsPanel()}
      <p class="ui-hint" role="status">Chargement des plugins…</p>
    {:then loaded}
      <loaded.default safe={$studio.safeMode} />
    {:catch}
      <p class="ui-alert warning" role="status" data-testid="lazy-offline">Plugins indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {:else}
    {#await loadPacksPanel()}
      <p class="ui-hint" role="status">Chargement des packs de sons…</p>
    {:then loaded}
      <loaded.default
        safe={$studio.safeMode}
        importing={modChecking}
        onimport={(file: File) => void checkMod(file)}
        onedit={(draft: PackDraft | null) => editPack(draft)}
        onsounds={ongo === undefined ? undefined : () => ongo("voice", "sounds")}
      />
    {:catch}
      <p class="ui-alert warning" role="status" data-testid="lazy-offline">Packs de sons indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
    {#await loadCreator()}
      <p class="ui-hint" role="status">Chargement du créateur de packs…</p>
    {:then loaded}
      {#key creatorKey}
        <loaded.default initial={creatorDraft} onsaved={packSaved} />
      {/key}
    {:catch}
      <p class="ui-alert warning" role="status">Créateur de packs indisponible hors ligne : reconnectez-vous puis réessayez.</p>
    {/await}
  {/if}
  </div>
  {#if pending !== null}
    {#await loadConsent() then loaded}
      <loaded.default
        mod={pending.mod}
        analysis={pending.analysis}
        replacing={pending.replacing}
        unverified={pending.unverified && !$guardView.verified}
        busy={modBusy}
        error={consentError}
        onconfirm={() => void confirmMod()}
        oncancel={() => (pending = null)}
      />
    {:catch}
      <p class="ui-alert warning" role="alert">Fenêtre de confirmation indisponible hors ligne : l'installation est annulée.</p>
    {/await}
  {/if}
</div>

<style>
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .safety {
    display: flex;
    align-items: center;
    gap: var(--rcord-space-3);
    padding: var(--rcord-space-3);
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-inset);
  }
  .safety-actions {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .tab-panel {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .file.busy {
    opacity: var(--rcord-state-disabled-opacity);
  }
  @media (max-width: 767px) {
    .safety {
      flex-direction: column;
      align-items: stretch;
    }
  }
  .safety.on {
    border-color: var(--rcord-warning);
    background-color: var(--rcord-bg-warning-soft);
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .grow strong {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
  }
  fieldset:disabled {
    opacity: 0.6;
  }
  .colors {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--rcord-space-2);
  }
  .color {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--rcord-space-2);
    padding: 6px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .color-pick {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-medium);
  }
  .color-pick input {
    width: 2rem;
    height: 1.75rem;
    padding: 0;
    border: 0;
    background: transparent;
  }
  .file {
    position: relative;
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
  .budget {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .themes {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .theme {
    flex-wrap: wrap;
  }
  .theme .grow {
    flex-basis: calc(100% - 10.5rem);
  }
  .theme.editing {
    border-color: var(--rcord-brand);
  }
  .name {
    min-width: 0;
    padding: 2px 4px;
    border: 1px solid transparent;
    border-radius: var(--rcord-radius-sm);
    background: transparent;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .name:hover,
  .name:focus-visible {
    border-color: var(--rcord-border-muted);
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
  .icon-text:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: default;
  }
  .danger {
    color: var(--rcord-text-danger);
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--rcord-space-2);
  }
  .code {
    box-sizing: border-box;
    width: 100%;
    min-height: 14rem;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-md);
    line-height: 1.5;
    resize: vertical;
    tab-size: 2;
  }
  .code:focus-visible {
    border-color: var(--rcord-brand);
    outline: none;
  }
  .issues {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 8px 12px;
    border: 1px solid var(--rcord-warning);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    list-style: none;
  }
  .issues code {
    display: block;
    margin-top: 2px;
    color: var(--rcord-text-muted);
    font-family: var(--rcord-font-mono);
    overflow-wrap: anywhere;
  }
</style>
