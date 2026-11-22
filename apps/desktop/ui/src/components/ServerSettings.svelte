<script lang="ts">
  import { onMount } from "svelte";
  import { serverAddressIssue } from "../lib/api";
  import { desktopShortcuts } from "../lib/desktopState";
  import { DESKTOP, DESKTOP_MUTE_SHORTCUT } from "../lib/platform";
  import { keyLabel } from "../lib/pushToTalk";
  import { app, switchServer, voiceInput } from "../lib/store";
  import type { OverlayPrefs } from "../lib/desktopBridge";

  type Props = { part: "server" | "desktop" };

  let { part }: Props = $props();

  let draft = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let autostart = $state<boolean | null>(null);
  let autostartBusy = $state(false);
  let autostartError = $state<string | null>(null);
  let overlay = $state<OverlayPrefs | null>(null);
  let overlayBusy = $state(false);
  let overlayError = $state<string | null>(null);

  const draftIssue = $derived(draft.trim() === "" ? null : serverAddressIssue(draft));
  const pttKey = $derived($app.settings.ui.ptt_key);
  const pttEnabled = $derived(voiceInput($app).pushToTalk);

  onMount(() => {
    draft = $app.baseUrl;
    if (DESKTOP) {
      void readAutostart();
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

  async function changeOverlay(setting: "enabled" | "locked", event: Event): Promise<void> {
    const wanted = (event.currentTarget as HTMLInputElement).checked;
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

  async function toggleAutostart(event: Event): Promise<void> {
    const wanted = (event.currentTarget as HTMLInputElement).checked;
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

{#if DESKTOP && part === "desktop"}
  <fieldset class="ui-section" data-testid="desktop-settings">
    <legend>Application de bureau</legend>
    <label class="ui-choice check">
      <input
        type="checkbox"
        checked={autostart === true}
        disabled={autostart === null || autostartBusy}
        data-testid="desktop-autostart"
        onchange={(event) => void toggleAutostart(event)}
      />
      Lancer rcord au démarrage de Windows, réduit dans la zone de notification
    </label>
    {#if autostartError}
      <p class="ui-alert danger" role="alert">{autostartError}</p>
    {/if}
    <p class="ui-hint">
      Pendant un appel, quand rcord n'est pas au premier plan, l'appuyer-pour-parler
      {pttEnabled ? `(${keyLabel(pttKey)})` : "(désactivé)"} et {DESKTOP_MUTE_SHORTCUT} (couper ou rétablir le
      micro) marchent dans tout Windows. Ces touches sont alors réservées à rcord : les autres
      applications ne les reçoivent plus. Préférez une touche que vous ne tapez pas, comme F13 à F24,
      Pause ou une touche du pavé numérique.
    </p>
    {#if $desktopShortcuts.pushToTalk}
      <p class="ui-alert warning" role="status" data-testid="desktop-ptt-error">{$desktopShortcuts.pushToTalk}</p>
    {/if}
    {#if $desktopShortcuts.toggleMute}
      <p class="ui-alert warning" role="status">{$desktopShortcuts.toggleMute}</p>
    {/if}
  </fieldset>
  <fieldset class="ui-section" data-testid="overlay-settings">
    <legend>Mini-overlay vocal</legend>
    <label class="ui-choice check">
      <input
        type="checkbox"
        checked={overlay?.enabled === true}
        disabled={overlay === null || overlayBusy}
        data-testid="overlay-enabled"
        onchange={(event) => void changeOverlay("enabled", event)}
      />
      Pendant un appel, afficher les participants dans une petite fenêtre en haut à gauche, au-dessus des jeux
    </label>
    <label class="ui-choice check">
      <input
        type="checkbox"
        checked={overlay?.locked !== false}
        disabled={overlay === null || overlayBusy || !overlay.enabled}
        data-testid="overlay-locked"
        onchange={(event) => void changeOverlay("locked", event)}
      />
      Verrouiller l'overlay : les clics le traversent vers le jeu (décochez pour le déplacer à la souris)
    </label>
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

{/if}
