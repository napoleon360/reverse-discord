<script lang="ts">
  import { get } from "svelte/store";
  import { DESKTOP } from "../../lib/platform";
  import { updateSettings } from "../../lib/store";
  import { STREAMER_REASONS, setStreamerPrefs, streamer, streamerPrefs, type StreamerPrefs } from "../../lib/streamerMode";
  import { streamerSync } from "../../lib/streamerSync";
  import RcordSwitch from "../RcordSwitch.svelte";

  const prefs = $derived($streamerPrefs);

  function chooseSynced(patch: Partial<StreamerPrefs>): void {
    setStreamerPrefs(patch);
    updateSettings({ ui: { streamer_mode: streamerSync(get(streamerPrefs)) } });
  }
</script>

<div class="pane" data-testid="settings-panel-streamer">
  <div class="status" class:live={$streamer.active} data-testid="streamer-status" data-active={$streamer.active}>
    <span class="dot" aria-hidden="true"></span>
    {#if $streamer.active && $streamer.reason !== null}
      Mode streamer actif : {STREAMER_REASONS[$streamer.reason]}.
    {:else}
      Mode streamer inactif.
    {/if}
  </div>
  <fieldset class="ui-section first">
    <legend>Activation</legend>
    <RcordSwitch
      label="Activer le mode streamer"
      hint="Reste actif jusqu'à ce que vous le coupiez, sur tous vos appareils et dans les notifications poussées."
      checked={prefs.enabled}
      testid="streamer-enabled"
      onchange={(on) => chooseSynced({ enabled: on })}
    />
    <RcordSwitch
      label="L'activer pendant un partage d'écran"
      hint="Dès que vous partagez votre écran dans un salon vocal ou un appel, sur cet appareil seulement."
      checked={prefs.autoScreenShare}
      testid="streamer-auto-screen"
      onchange={(on) => setStreamerPrefs({ autoScreenShare: on })}
    />
    <RcordSwitch
      label="L'activer quand OBS ou un logiciel de diffusion est ouvert"
      hint={DESKTOP
        ? "rcord vérifie toutes les 15 secondes si OBS, Streamlabs, XSplit, Twitch Studio ou PRISM tourne sur ce PC, sur cet appareil seulement."
        : "Détection disponible dans l'application de bureau Windows seulement."}
      checked={prefs.autoObs}
      disabled={!DESKTOP}
      testid="streamer-auto-obs"
      onchange={(on) => setStreamerPrefs({ autoObs: on })}
    />
  </fieldset>
  <fieldset class="ui-section">
    <legend>Pendant le mode streamer</legend>
    <RcordSwitch
      label="Masquer les liens et codes d'invitation"
      checked={prefs.hideInvites}
      testid="streamer-hide-invites"
      onchange={(on) => chooseSynced({ hideInvites: on })}
    />
    <RcordSwitch
      label="Masquer les informations personnelles"
      hint="Adresses des sessions, adresse du serveur, secret et codes de la double authentification."
      checked={prefs.hidePersonal}
      testid="streamer-hide-personal"
      onchange={(on) => chooseSynced({ hidePersonal: on })}
    />
    <RcordSwitch
      label="Couper les notifications du bureau"
      checked={prefs.muteNotifications}
      testid="streamer-mute-notifications"
      onchange={(on) => chooseSynced({ muteNotifications: on })}
    />
    <RcordSwitch
      label="Couper les sons"
      hint="Effets sonores, sonneries, carillons et lecture vocale des messages."
      checked={prefs.muteSounds}
      testid="streamer-mute-sounds"
      onchange={(on) => chooseSynced({ muteSounds: on })}
    />
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: var(--rcord-space-3);
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-normal);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .status.live {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background-color: var(--rcord-status-offline);
  }
  .status.live .dot {
    background-color: var(--rcord-danger);
    box-shadow: 0 0 0 4px var(--rcord-glow-coral);
  }
</style>
