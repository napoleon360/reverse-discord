<script lang="ts">
  import { onMount } from "svelte";
  import { display } from "../../lib/displayPrefs";
  import { setDisplay } from "../../lib/displayPrefsEdit";
  import { ownName } from "../../lib/look";
  import { shownKeys } from "../../lib/modKeys";
  import { DESKTOP } from "../../lib/platform";
  import { SYSTEM, SYSTEM_LABELS } from "../../lib/system";
  import { LEGACY_CAPTURE_KEY, readLegacyCapture } from "../../lib/screenPicker";
  import { restartInSafeMode } from "../../lib/safeMode";
  import { app } from "../../lib/store";
  import { describeDevice } from "../../lib/useragent";
  import RcordSwitch from "../RcordSwitch.svelte";
  import EngineCapabilities from "./EngineCapabilities.svelte";

  type Row = { label: string; value: string };

  const CACHE_KEYS: readonly string[] = [ownName("rcord.appearance"), "rcord.inbox.seen", "rcord.pendingInvite"];
  const PREFERENCE_KEYS: readonly string[] = [
    ownName("rcord.display"),
    "rcord.streamer",
    "rcord.keybinds",
    "rcord.soundfx",
    "rcord.audio",
    "rcord.embeds",
    "rcord.memberList",
    "rcord.hideMuted",
    "rcord.userVolumes",
    "rcord.streamVolumes",
    "rcord.mutedVolumes",
    "rcord.notifications",
    LEGACY_CAPTURE_KEY,
  ];

  let storageBytes = $state(0);
  let cacheNames = $state<string[]>([]);
  let quota = $state<string>("inconnu");
  let notice = $state<string | null>(null);
  let confirmReset = $state(false);
  let copied = $state(false);
  let legacyCapture = $state(readLegacyCapture(readStored(LEGACY_CAPTURE_KEY)));

  const rows = $derived.by((): Row[] => [
    { label: "Application", value: DESKTOP ? `rcord pour ${SYSTEM_LABELS[SYSTEM]}` : "rcord dans le navigateur" },
    { label: "Navigateur", value: describeDevice(navigator.userAgent) },
    { label: "Serveur", value: $app.baseUrl === "" ? "même origine" : $app.baseUrl },
    { label: "Gateway", value: $app.gatewayStatus },
    { label: "Vocal", value: $app.voice.connected ? `connecté (${$app.voice.transport})` : "non connecté" },
    { label: "Langue", value: $display.locale },
    { label: "Mode développeur", value: $display.developer ? "activé" : "désactivé" },
    { label: "Stockage local de rcord", value: `${Math.ceil(storageBytes / 1024)} Kio` },
    { label: "Espace du navigateur", value: quota },
    { label: "Caches hors ligne", value: cacheNames.length === 0 ? "aucun" : cacheNames.join(", ") },
    { label: "Écran", value: `${window.innerWidth} × ${window.innerHeight} à ${window.devicePixelRatio} ppp` },
  ]);

  onMount(() => {
    void measure();
  });

  function readStored(key: string): string | null {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }

  function pickLegacyCapture(on: boolean): void {
    legacyCapture = on;
    try {
      if (on) {
        localStorage.setItem(LEGACY_CAPTURE_KEY, "1");
      } else {
        localStorage.removeItem(LEGACY_CAPTURE_KEY);
      }
    } catch {
      return;
    }
  }

  function localBytes(): number {
    let total = 0;
    try {
      for (let index = 0; index < localStorage.length; index += 1) {
        const key = localStorage.key(index);
        if (key !== null && key.startsWith("rcord.")) {
          total += (key.length + (localStorage.getItem(key)?.length ?? 0)) * 2;
        }
      }
    } catch {
      return total;
    }
    return total;
  }

  async function measure(): Promise<void> {
    storageBytes = localBytes();
    cacheNames = typeof caches === "undefined" ? [] : await caches.keys().catch(() => []);
    const estimate = await navigator.storage?.estimate?.().catch(() => null);
    if (estimate !== null && estimate !== undefined && estimate.usage !== undefined) {
      quota = `${Math.ceil(estimate.usage / 1024 / 1024)} Mio utilisés${
        estimate.quota === undefined ? "" : ` sur ${Math.round(estimate.quota / 1024 / 1024)} Mio`
      }`;
    }
  }

  async function copyDiagnostic(): Promise<void> {
    const text = rows.map((row) => `${row.label} : ${row.value}`).join("\n");
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      notice = "Le presse-papiers a refusé la copie.";
    }
  }

  function forget(keys: readonly string[]): void {
    for (const key of keys) {
      try {
        localStorage.removeItem(key);
      } catch {
        return;
      }
    }
  }

  async function clearCache(): Promise<void> {
    forget(CACHE_KEYS);
    if (typeof caches !== "undefined") {
      const names = await caches.keys().catch(() => []);
      await Promise.all(names.map((name) => caches.delete(name).catch(() => false)));
    }
    sessionStorage.clear();
    await measure();
    notice = "Cache local vidé : il se reconstruit depuis le serveur au prochain chargement.";
  }

  function resetPreferences(): void {
    forget(PREFERENCE_KEYS);
    window.location.reload();
  }
</script>

<div class="pane" data-testid="settings-panel-advanced">
  <fieldset class="ui-section first">
    <legend>Mode développeur</legend>
    <RcordSwitch
      label="Mode développeur"
      hint="Ajoute « Copier l'identifiant » aux menus du clic droit des membres, salons, messages et serveurs, et l'état du groupe MLS à l'onglet Connexion du salon vocal."
      checked={$display.developer}
      testid="developer-mode"
      onchange={(on) => setDisplay({ developer: on })}
    />
  </fieldset>
  {#if DESKTOP && SYSTEM === "windows"}
    <fieldset class="ui-section">
      <legend>Partage d'écran</legend>
      <RcordSwitch
        label="Capture de compatibilité (GDI)"
        hint="Remplace Windows Graphics Capture par l'ancienne copie GDI, plus lente (vers 40 i/s en 1080p) : à n'activer que si un partage reste noir ou figé."
        checked={legacyCapture}
        testid="legacy-capture"
        onchange={pickLegacyCapture}
      />
    </fieldset>
  {/if}
  <fieldset class="ui-section">
    <legend>Diagnostic du client</legend>
    <dl class="diagnostic" data-testid="client-diagnostic">
      {#each rows as row (row.label)}
        <div>
          <dt>{row.label}</dt>
          <dd data-rcord-sensitive={row.label === "Serveur" ? "personal" : undefined}>{row.value}</dd>
        </div>
      {/each}
    </dl>
    <div class="ui-actions">
      <button type="button" class="button-secondary" data-testid="diagnostic-copy" onclick={() => void copyDiagnostic()}>
        {copied ? "Diagnostic copié" : "Copier le diagnostic"}
      </button>
      <button type="button" class="button-ghost" onclick={() => void measure()}>Actualiser</button>
    </div>
  </fieldset>
  <EngineCapabilities />
  <fieldset class="ui-section">
    <legend>Données locales</legend>
    <p class="ui-hint">
      Vider le cache efface les copies hors ligne et les caches de l'interface ; votre session, vos brouillons,
      vos messages en attente et votre CSS personnalisé sont conservés.
    </p>
    <div class="ui-actions">
      <button type="button" class="button-secondary" data-testid="cache-clear" onclick={() => void clearCache()}>
        Vider le cache local
      </button>
      {#if confirmReset}
        <button type="button" class="button-danger" data-testid="prefs-reset-confirm" onclick={resetPreferences}>
          Confirmer et recharger
        </button>
        <button type="button" class="button-ghost" onclick={() => (confirmReset = false)}>Annuler</button>
      {:else}
        <button type="button" class="button-ghost" data-testid="prefs-reset" onclick={() => (confirmReset = true)}>
          Réinitialiser les préférences de cet appareil
        </button>
      {/if}
    </div>
    {#if notice}
      <p class="ui-alert success" role="status" data-testid="advanced-notice">{notice}</p>
    {/if}
  </fieldset>
  <fieldset class="ui-section" id="settings-anchor-safe-restart">
    <legend>Mode sans échec</legend>
    <p class="ui-hint">
      Recharge rcord sans thème, CSS personnalisé, image de fond ni pack de sons, pour retrouver une interface lisible
      et corriger ou supprimer le mod en cause. Rien n'est effacé. Même effet que l'adresse ?safemode=1 ou {shownKeys("Ctrl+Maj+F12")}.
    </p>
    <div class="ui-actions">
      <button type="button" class="button-secondary" data-testid="advanced-safe-restart" onclick={restartInSafeMode}>
        Redémarrer en mode sans échec
      </button>
    </div>
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .diagnostic {
    display: grid;
    gap: 1px;
    margin: 0;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-border-subtle);
  }
  .diagnostic div {
    display: grid;
    grid-template-columns: minmax(140px, 0.4fr) 1fr;
    gap: var(--rcord-space-3);
    padding: 8px 12px;
    background-color: var(--rcord-surface-inset);
  }
  dt {
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  dd {
    margin: 0;
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
</style>
