<script lang="ts">
  import { onMount } from "svelte";
  import { serverAddressIssue } from "../lib/api";
  import type { OverlayPrefs } from "../lib/desktopBridge";
  import { desktopShortcuts } from "../lib/desktopState";
  import { keybinds } from "../lib/keybinds";
  import { comboLabel } from "../lib/keyCombos";
  import { DESKTOP } from "../lib/platform";
  import { SYSTEM } from "../lib/system";
  import { keyLabel } from "../lib/pushToTalk";
  import { app, voiceInput } from "../lib/store";
  import { switchServer } from "../lib/guildActions";
  import RcordSwitch from "./RcordSwitch.svelte";
  import DesktopSessions from "./settings/DesktopSessions.svelte";

  type Props = { part: "server" | "desktop" | "overlay" };

  let { part }: Props = $props();

  let draft = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let autostart = $state<boolean | null>(null);
  let autostartBusy = $state(false);
  let autostartError = $state<string | null>(null);
  let closeToTray = $state<boolean | null>(null);
  let trayError = $state<string | null>(null);
  let overlay = $state<OverlayPrefs | null>(null);
  let overlayBusy = $state(false);
  let overlayError = $state<string | null>(null);

  const draftIssue = $derived(draft.trim() === "" ? null : serverAddressIssue(draft));
  const pttKey = $derived($app.settings.ui.ptt_key);
  const pttEnabled = $derived(voiceInput($app).pushToTalk);
  const muteLabel = $derived(comboLabel($keybinds.global["toggle-mute"], keyLabel));
  const deafenLabel = $derived(comboLabel($keybinds.global["toggle-deafen"], keyLabel));

  onMount(() => {
    draft = $app.baseUrl;
    if (DESKTOP && part === "desktop") {
      void readAutostart();
      void readTray();
    }
    if (DESKTOP && part !== "server") {
      void readOverlay();
    }
  });

  async function readOverlay(): Promise<void> {
    try {
      const bridge = await import("../lib/desktopBridge");
      overlay = await bridge.overlaySettings();
    } catch {
      overlayError = "Les réglages du mini-overlay vocal n'ont pas pu être lus.";
    }
  }

  async function changeOverlay(setting: "enabled" | "locked", wanted: boolean): Promise<void> {
    overlayBusy = true;
    overlayError = null;
    try {
      const bridge = await import("../lib/desktopBridge");
      overlay = setting === "enabled" ? await bridge.setOverlayEnabled(wanted) : await bridge.setOverlayLocked(wanted);
    } catch {
      overlayError = "Le mini-overlay vocal n'a pas pu être modifié.";
    }
    overlayBusy = false;
  }

  async function readAutostart(): Promise<void> {
    try {
      const bridge = await import("../lib/desktopBridge");
      autostart = await bridge.autostartEnabled();
    } catch {
      autostartError = "L'état du démarrage avec Windows n'a pas pu être lu.";
    }
  }

  async function toggleAutostart(wanted: boolean): Promise<void> {
    autostartBusy = true;
    autostartError = null;
    try {
      const bridge = await import("../lib/desktopBridge");
      autostart = await bridge.setAutostart(wanted);
    } catch {
      autostartError = "Le démarrage avec Windows n'a pas pu être modifié.";
      autostart = !wanted;
    }
    autostartBusy = false;
  }

  async function readTray(): Promise<void> {
    try {
      const bridge = await import("../lib/desktopBridge");
      closeToTray = (await bridge.desktopPrefs()).closeToTray;
    } catch {
      trayError = "Le réglage de la zone de notification n'a pas pu être lu.";
    }
  }

  async function toggleTray(wanted: boolean): Promise<void> {
    trayError = null;
    try {
      const bridge = await import("../lib/desktopBridge");
      closeToTray = (await bridge.setCloseToTray(wanted)).closeToTray;
    } catch {
      trayError = "Le réglage de la zone de notification n'a pas pu être enregistré.";
      closeToTray = !wanted;
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    if (draftIssue !== null) {
      error = draftIssue;
      return;
    }
    busy = true;
    error = await switchServer(draft);
    busy = false;
  }
</script>

{#if part === "server"}
<form onsubmit={submit}>
  <fieldset class="ui-section" disabled={busy}>
    <legend>Serveur</legend>
    <p class="ui-hint" data-testid="server-current">
      Connecté à {$app.baseUrl}. Changer de serveur vous déconnecte de celui-ci ; l'adresse choisie reste
      mémorisée sur ce poste. Seules les adresses https:// sont acceptées (http:// seulement pour
      localhost et 127.0.0.1).
    </p>
    <label class="ui-form-label">
      Adresse du serveur
      <input
        class="ui-field"
        type="url"
        bind:value={draft}
        placeholder="https://pi.tailnet.ts.net"
        autocomplete="url"
        autocapitalize="off"
        spellcheck="false"
        required
        aria-invalid={draftIssue !== null}
        aria-describedby={draftIssue !== null ? "server-url-issue" : undefined}
        data-testid="server-url"
      />
    </label>
    {#if draftIssue !== null}
      <p class="ui-alert warning" id="server-url-issue" role="status" data-testid="server-url-issue">
        {draftIssue}
      </p>
    {/if}
    <div class="ui-actions">
      <button type="submit" class="button-primary" disabled={draftIssue !== null} data-testid="server-switch">
        {busy ? "Vérification…" : "Changer de serveur"}
      </button>
    </div>
    {#if error}
      <p class="ui-alert danger" role="alert" data-testid="server-error">{error}</p>
    {/if}
  </fieldset>
</form>
{/if}

{#snippet overlaySection(first: boolean)}
  <fieldset class="ui-section" class:first data-testid="overlay-settings">
    <legend>Mini-overlay vocal</legend>
    <RcordSwitch
      label="Afficher le mini-overlay pendant un appel"
      hint="Les participants s'affichent dans une petite fenêtre en haut à gauche, au-dessus des jeux."
      checked={overlay?.enabled === true}
      disabled={overlay === null || overlayBusy}
      testid="overlay-enabled"
      onchange={(wanted) => void changeOverlay("enabled", wanted)}
    />
    <RcordSwitch
      label="Verrouiller l'overlay"
      hint="Les clics le traversent vers le jeu ; déverrouillez-le pour le déplacer à la souris."
      checked={overlay?.locked !== false}
      disabled={overlay === null || overlayBusy || !overlay.enabled}
      testid="overlay-locked"
      onchange={(wanted) => void changeOverlay("locked", wanted)}
    />
    <p class="ui-hint">
      L'overlay est une fenêtre Windows séparée, toujours au premier plan, qui ne prend jamais le focus une
      fois verrouillée. Rien n'est injecté dans le jeu (ni DirectX ni Vulkan) : il reste compatible avec les
      anticheats comme Vanguard, Easy Anti-Cheat ou BattlEye. Il ne passe pas au-dessus d'un jeu en plein écran
      exclusif : choisissez dans le jeu le mode « fenêtré sans bordure ».
    </p>
    {#if overlayError}
      <p class="ui-alert danger" role="alert">{overlayError}</p>
    {/if}
  </fieldset>
{/snippet}

{#if DESKTOP && part === "desktop" && SYSTEM !== "windows"}
  <p class="ui-hint" data-testid="desktop-other-system">
    Les réglages de bureau de rcord n'existent pour l'instant que sous Windows.
  </p>
{:else if DESKTOP && part === "desktop"}
  <fieldset class="ui-section first" data-testid="desktop-settings">
    <legend>Application de bureau</legend>
    <RcordSwitch
      label="Lancer rcord au démarrage de Windows"
      hint="L'application démarre réduite dans la zone de notification."
      checked={autostart === true}
      disabled={autostart === null || autostartBusy}
      testid="desktop-autostart"
      onchange={(wanted) => void toggleAutostart(wanted)}
    />
    {#if autostartError}
      <p class="ui-alert danger" role="alert">{autostartError}</p>
    {/if}
  </fieldset>
  <fieldset class="ui-section" data-testid="desktop-tray">
    <legend>Zone de notification</legend>
    <RcordSwitch
      label="Réduire dans la zone de notification à la fermeture"
      hint="Désactivé, fermer la fenêtre quitte rcord et met fin à l'appel en cours."
      checked={closeToTray !== false}
      disabled={closeToTray === null}
      testid="desktop-close-to-tray"
      onchange={(wanted) => void toggleTray(wanted)}
    />
    {#if trayError}
      <p class="ui-alert danger" role="alert">{trayError}</p>
    {/if}
  </fieldset>
  <fieldset class="ui-section" data-testid="desktop-shortcuts">
    <legend>Raccourcis globaux</legend>
    <p class="ui-hint">
      Pendant un appel, quand rcord n'est pas au premier plan, l'appuyer-pour-parler
      {pttEnabled ? `(${keyLabel(pttKey)})` : "(désactivé)"}, {muteLabel} (couper ou rétablir le micro) et
      {deafenLabel} (sourdine) marchent dans tout Windows. Ces touches sont alors réservées à rcord : changez-les
      dans Paramètres, Raccourcis clavier.
    </p>
    {#if $desktopShortcuts.pushToTalk}
      <p class="ui-alert warning" role="status" data-testid="desktop-ptt-error">{$desktopShortcuts.pushToTalk}</p>
    {/if}
    {#if $desktopShortcuts.toggleMute}
      <p class="ui-alert warning" role="status">{$desktopShortcuts.toggleMute}</p>
    {/if}
    {#if $desktopShortcuts.toggleDeafen}
      <p class="ui-alert warning" role="status">{$desktopShortcuts.toggleDeafen}</p>
    {/if}
  </fieldset>
  <DesktopSessions />
  {@render overlaySection(false)}
{:else if DESKTOP && part === "overlay"}
  {@render overlaySection(true)}
{:else if part === "overlay"}
  <fieldset class="ui-section first" data-testid="overlay-settings">
    <legend>Mini-overlay vocal</legend>
    <p class="ui-hint" data-testid="overlay-desktop-only">
      Le mini-overlay vocal est une fenêtre de l'application de bureau Windows : installez rcord pour Windows
      pour afficher vos participants au-dessus de vos jeux. Rien n'est injecté dans le jeu.
    </p>
  </fieldset>
{/if}
