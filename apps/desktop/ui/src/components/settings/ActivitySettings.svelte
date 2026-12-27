<script lang="ts">
  import {
    CLIP_DURATIONS,
    CLIP_QUALITIES,
    MEDIA_FILTERS,
    MOMENT_PAUSES,
    MOMENT_SENSITIVITIES,
    addGame,
    loadActivity,
    onActivityPrefs,
    presetChoices,
    removeGame,
    storeActivity,
  } from "../../lib/activityPrefs";
  import type {
    ActivityPrefs,
    ClipDuration,
    ClipPrefs,
    ClipQuality,
    MediaFilter,
    MomentPause,
    MomentSensitivity,
    SessionPrefs,
  } from "../../lib/activityPrefs";
  import { activityLabel } from "../../lib/richPresence";
  import { detectedActivity, gameSessionState } from "../../lib/desktopState";
  import { DESKTOP } from "../../lib/platform";
  import { replayPrefs, setReplayPrefs } from "../../lib/voiceExtras";
  import { app } from "../../lib/store";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSlider from "../RcordSlider.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { part: "privacy" | "games" | "overlay" | "clips" };

  type Running = { name: string; executable: string; path: string | null };

  const FILTER_LABELS: Record<MediaFilter, string> = {
    spotify: "Spotify uniquement",
    all: "Tous les lecteurs médias",
  };

  const SENSITIVITY_LABELS: Record<MomentSensitivity, string> = {
    low: "Faible : seulement les grands éclats",
    medium: "Moyenne",
    high: "Élevée : dès deux voix ensemble",
  };

  const PAUSE_LABELS: Record<MomentPause, string> = {
    30: "30 secondes",
    60: "1 minute",
    120: "2 minutes",
    300: "5 minutes",
  };

  const loadClipList = () => import("../ClipList.svelte");

  let { part }: Props = $props();

  let prefs = $state<ActivityPrefs>(loadActivity());
  let gameName = $state("");
  let gameExecutable = $state("");
  let gameError = $state<string | null>(null);
  let preset = $state("");
  let running = $state<Running[] | null>(null);
  let scanning = $state(false);

  const presets = $derived(presetChoices(prefs));
  const sent = $derived(
    !prefs.shareActivity || $app.selfStatus === "offline" ? [] : $detectedActivity.activities.map(activityLabel),
  );

  function update(next: ActivityPrefs): void {
    prefs = storeActivity(next);
  }

  $effect(() => onActivityPrefs((next) => (prefs = next)));

  function clips(patch: Partial<ClipPrefs>): void {
    update({ ...prefs, clips: { ...prefs.clips, ...patch } });
  }

  function session(patch: Partial<SessionPrefs>): void {
    update({ ...prefs, session: { ...prefs.session, ...patch } });
  }

  function gameId(): string {
    const bytes = new Uint8Array(6);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  }

  function register(name: string, executable: string | null): boolean {
    const outcome = addGame(prefs, name, executable, gameId(), Date.now());
    if (outcome.ok) {
      update(outcome.prefs);
      gameError = null;
      return true;
    }
    gameError = outcome.error;
    return false;
  }

  function submitGame(event: SubmitEvent): void {
    event.preventDefault();
    const executable = gameExecutable.trim();
    if (executable !== "" && !/^[\p{L}\p{N} ._()-]{1,80}\.exe$/iu.test(executable)) {
      gameError = "L'exécutable doit finir par .exe (par exemple eldenring.exe).";
      return;
    }
    if (register(gameName, executable === "" ? null : executable)) {
      gameName = "";
      gameExecutable = "";
    }
  }

  function addPreset(): void {
    const chosen = presets.find((entry) => entry.executable === preset);
    if (chosen !== undefined && register(chosen.name, chosen.executable)) {
      preset = "";
    }
  }

  async function scan(): Promise<void> {
    scanning = true;
    try {
      const bridge = await import("../../lib/desktopBridge");
      running = await bridge.listRunningApps();
    } catch {
      running = [];
    }
    scanning = false;
  }
</script>

{#if part === "privacy"}
  <div class="pane" data-testid="settings-panel-activity-privacy">
    <fieldset class="ui-section first">
      <legend>Confidentialité de l'activité</legend>
      <RcordSwitch
        label="Partager mon activité en cours"
        hint="Le jeu ou la musique détectés apparaissent dans votre statut. Désactivé, rien n'est jamais envoyé au serveur."
        checked={prefs.shareActivity}
        testid="activity-share"
        onchange={(on) => update({ ...prefs, shareActivity: on })}
      />
      <RcordSwitch
        label="Partager l'activité sur les serveurs"
        hint="Les membres de vos serveurs et le bot officiel de l'instance la verront. Sinon, seuls vos amis la verront. L'écoute Spotify d'un compte relié suit son propre réglage, dans Connexions."
        checked={prefs.shareInGuilds}
        disabled={!prefs.shareActivity}
        testid="activity-share-guilds"
        onchange={(on) => update({ ...prefs, shareInGuilds: on })}
      />
      <p class="ui-hint">
        En mode Invisible, aucune activité n'est envoyée et le serveur efface celles qu'il connaissait.
      </p>
    </fieldset>
    <fieldset class="ui-section">
      <legend>Détection sur cet appareil</legend>
      {#if DESKTOP}
        <RcordSwitch
          label="Détecter les jeux enregistrés"
          hint="Toutes les 5 secondes, rcord compare la liste des processus Windows à vos jeux enregistrés, sans injection ni lecture de leur mémoire."
          checked={prefs.detectGames}
          testid="activity-detect-games"
          onchange={(on) => update({ ...prefs, detectGames: on })}
        />
        <RcordSwitch
          label="Détecter la musique et les vidéos en cours"
          hint="Spotify, YouTube Music, Apple Music, VLC ou le navigateur, par les contrôles multimédias de Windows ; aucun compte ni clé tierce."
          checked={prefs.detectMedia}
          testid="activity-detect-media"
          onchange={(on) => update({ ...prefs, detectMedia: on })}
        />
        <label class="ui-form-label">
          Lecteurs pris en compte
          <RcordSelect
            testid="activity-media-filter"
            disabled={!prefs.detectMedia}
            value={prefs.mediaFilter}
            options={MEDIA_FILTERS.map((filter) => ({ value: filter, label: FILTER_LABELS[filter] }))}
            onchange={(value) => update({ ...prefs, mediaFilter: value })}
          />
        </label>
        <div class="preview" data-testid="activity-preview">
          <span class="ui-hint">Détecté maintenant</span>
          <strong>
            {[
              $detectedActivity.game === null ? null : `Jeu : ${$detectedActivity.game.name}`,
              $detectedActivity.media === null
                ? null
                : `${$detectedActivity.media.playing ? "Lecture" : "En pause"} : ${$detectedActivity.media.title}${$detectedActivity.media.artist ? ` — ${$detectedActivity.media.artist}` : ""} (${$detectedActivity.media.app})`,
            ]
              .filter((entry) => entry !== null)
              .join(" · ") || "Rien pour l'instant"}
          </strong>
          <span class="ui-hint" data-testid="activity-sent">
            {sent.length === 0 ? "Rien n'est envoyé au serveur." : `Envoyé : ${sent.join(", ")}`}
          </span>
        </div>
      {:else}
        <p class="ui-hint" data-testid="activity-status">
          La détection des jeux et de la musique n'existe que dans l'application de bureau Windows. Votre statut
          personnalisé, lui, se règle partout depuis votre avatar en bas à gauche.
        </p>
      {/if}
    </fieldset>
  </div>
{:else if part === "games"}
  <div class="pane" data-testid="settings-panel-games">
    <fieldset class="ui-section first">
      <legend>Jeux enregistrés</legend>
      {#if prefs.games.length === 0}
        <p class="ui-empty" data-testid="games-empty">Aucun jeu enregistré.</p>
      {:else}
        <ul class="list" data-testid="games-list">
          {#each prefs.games as game (game.id)}
            <li class="ui-row" data-testid="game-item">
              <span class="grow">
                <strong>{game.name}</strong>
                <span class="ui-hint">{game.executable ?? "sans exécutable : jamais détecté"}</span>
              </span>
              <button type="button" class="button-ghost ui-compact" onclick={() => update(removeGame(prefs, game.id))}>
                Retirer
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      <form class="add" onsubmit={submitGame}>
        <input
          class="ui-field"
          type="text"
          maxlength="64"
          placeholder="Nom affiché"
          aria-label="Nom du jeu à ajouter"
          bind:value={gameName}
          data-testid="game-name"
        />
        <input
          class="ui-field"
          type="text"
          maxlength="84"
          placeholder="jeu.exe"
          aria-label="Exécutable du jeu"
          bind:value={gameExecutable}
          data-testid="game-executable"
        />
        <button type="submit" class="button-primary" data-testid="game-add">Ajouter</button>
      </form>
      {#if presets.length > 0}
        <div class="add">
          <RcordSelect
            testid="game-preset"
            label="Jeux courants"
            value={preset}
            options={[
              { value: "", label: "Jeux courants…" },
              ...presets.map((entry) => ({ value: entry.executable, label: entry.name })),
            ]}
            onchange={(value) => (preset = value)}
          />
          <button type="button" class="button-secondary" disabled={preset === ""} onclick={addPreset} data-testid="game-preset-add">
            Ajouter
          </button>
        </div>
      {/if}
      {#if gameError}
        <p class="ui-alert warning" role="status">{gameError}</p>
      {/if}
    </fieldset>
    {#if DESKTOP}
      <fieldset class="ui-section">
        <legend>Applications en cours</legend>
        <div class="ui-actions">
          <button type="button" class="button-secondary" disabled={scanning} onclick={() => void scan()} data-testid="games-scan">
            {scanning ? "Recherche…" : "Lister les applications ouvertes"}
          </button>
        </div>
        {#if running !== null}
          {#if running.length === 0}
            <p class="ui-empty">Aucune application à fenêtre trouvée.</p>
          {:else}
            <ul class="list" data-testid="running-apps">
              {#each running as entry (entry.executable)}
                <li class="ui-row">
                  <span class="grow">
                    <strong>{entry.name}</strong>
                    <span class="ui-hint" title={entry.path ?? undefined}>{entry.executable}</span>
                  </span>
                  {#if prefs.games.some((game) => game.executable === entry.executable)}
                    <span class="ui-hint">Déjà enregistré</span>
                  {:else}
                    <button type="button" class="button-ghost ui-compact" onclick={() => register(entry.name, entry.executable)}>
                      Enregistrer
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      </fieldset>
    {/if}
    <fieldset class="ui-section" data-testid="game-session-settings">
      <legend>Session de jeu</legend>
      <RcordSwitch
        label="Activer la Session de jeu automatique"
        hint={DESKTOP
          ? "Quand un jeu enregistré démarre, rcord applique les réglages ci-dessous, puis rétablit exactement les précédents à sa fermeture."
          : "Disponible dans l'application de bureau Windows, qui détecte le lancement de vos jeux."}
        checked={prefs.session.enabled}
        testid="game-session-enabled"
        onchange={(on) => session({ enabled: on })}
      />
      <RcordSwitch
        label="Passer en Ne pas déranger"
        hint="Vos amis proches peuvent toujours vous joindre. Rien ne change si vous êtes Invisible."
        checked={prefs.session.dnd}
        disabled={!prefs.session.enabled}
        testid="game-session-dnd"
        onchange={(on) => session({ dnd: on })}
      />
      <RcordSwitch
        label="Afficher le mini-overlay vocal pendant un appel"
        hint="Fenêtre séparée au premier plan, sans aucune injection dans le jeu."
        checked={prefs.session.overlay}
        disabled={!prefs.session.enabled}
        testid="game-session-overlay"
        onchange={(on) => session({ overlay: on })}
      />
      <RcordSwitch
        label="Baisser les effets sonores"
        checked={prefs.session.lowerSounds}
        disabled={!prefs.session.enabled}
        testid="game-session-sounds"
        onchange={(on) => session({ lowerSounds: on })}
      />
      <RcordSlider
        label="Volume des effets pendant la session"
        min={0}
        max={100}
        step={5}
        value={prefs.session.soundVolume}
        disabled={!prefs.session.enabled || !prefs.session.lowerSounds}
        testid="game-session-volume"
        format={(value) => `${value} %`}
        onchange={(value) => session({ soundVolume: value })}
      />
      <RcordSwitch
        label="Basculer en appuyer-pour-parler"
        checked={prefs.session.pushToTalk}
        disabled={!prefs.session.enabled}
        testid="game-session-ptt"
        onchange={(on) => session({ pushToTalk: on })}
      />
      <p class="ui-hint" data-testid="game-session-state">
        {#if $gameSessionState}
          Session en cours : {$gameSessionState.game}{$gameSessionState.summary.length > 0
            ? ` — ${$gameSessionState.summary.join(" · ")}`
            : ""}
        {:else}
          Aucune session en cours.
        {/if}
      </p>
    </fieldset>
  </div>
{:else if part === "overlay"}
  <div class="pane" data-testid="settings-panel-game-overlay">
    {#await import("./OverlaySettings.svelte")}
      <p class="ui-hint">Chargement des réglages de l'overlay…</p>
    {:then loaded}
      <loaded.default />
    {:catch}
      <p class="ui-alert danger" role="alert">Les réglages de l'overlay n'ont pas pu être chargés.</p>
    {/await}
  </div>
{:else}
  <div class="pane" data-testid="settings-panel-clips">
    <fieldset class="ui-section first">
      <legend>Clips vidéo</legend>
      <RcordSwitch
        label="Activer les clips"
        hint="Les dernières secondes de la fenêtre que vous partagez depuis rcord pour Windows, ou du partage que vous regardez si son auteur l'autorise, sont gardées dans la mémoire de cet appareil. Un écran entier ou un partage de navigateur, qui peut montrer quelqu'un d'autre, n'est jamais gardé. Rien n'est envoyé tant que vous n'envoyez pas un clip vous-même, et tout est effacé à la déconnexion."
        checked={prefs.clips.enabled}
        testid="clips-enabled"
        onchange={(on) => clips({ enabled: on })}
      />
      <label class="ui-form-label">
        Durée d'un clip
        <RcordSelect
          testid="clips-duration"
          disabled={!prefs.clips.enabled}
          value={prefs.clips.duration}
          options={CLIP_DURATIONS.map((seconds) => ({
            value: seconds as ClipDuration,
            label: `${seconds} secondes`,
          }))}
          onchange={(value) => clips({ duration: value })}
        />
      </label>
      <label class="ui-form-label">
        Qualité
        <RcordSelect
          testid="clips-quality"
          disabled={!prefs.clips.enabled}
          value={prefs.clips.quality}
          options={CLIP_QUALITIES.map((quality) => ({ value: quality as ClipQuality, label: quality.replace("p", "p · ") + " i/s" }))}
          onchange={(value) => clips({ quality: value })}
        />
      </label>
      <RcordSwitch
        label="Inclure les voix du salon"
        hint="Seulement les voix des personnes qui ont activé le Replay vocal, et seulement si vous l'avez activé aussi."
        checked={prefs.clips.includeVoice}
        disabled={!prefs.clips.enabled}
        testid="clips-voice"
        onchange={(on) => clips({ includeVoice: on })}
      />
      <RcordSwitch
        label="Autoriser les clips de mon partage"
        hint="Désactivé par défaut. Les personnes qui regardent pourront garder un extrait de la fenêtre de jeu ou de logiciel que vous partagez depuis rcord pour Windows. Un écran entier ou un partage de navigateur, qui peut montrer quelqu'un d'autre, n'est jamais concerné. Si vous retirez cet accord, votre partage disparaît aussitôt de leurs tampons et de leurs clips pas encore envoyés."
        checked={prefs.clips.allowMine}
        testid="clips-allow-mine"
        onchange={(on) => clips({ allowMine: on })}
      />
    </fieldset>
    <fieldset class="ui-section">
      <legend>Auto-Clips</legend>
      <RcordSwitch
        label="Repérer les moments forts"
        hint="Cet appareil écoute le volume des voix accordées (plusieurs voix ensemble, rires, éclats) et vous propose un clip. Aucune parole n'est transcrite ni envoyée."
        checked={prefs.clips.auto.enabled}
        disabled={!prefs.clips.enabled}
        testid="clips-auto"
        onchange={(on) => clips({ auto: { ...prefs.clips.auto, enabled: on } })}
      />
      <label class="ui-form-label">
        Sensibilité
        <RcordSelect
          testid="clips-auto-sensitivity"
          disabled={!prefs.clips.enabled || !prefs.clips.auto.enabled}
          value={prefs.clips.auto.sensitivity}
          options={MOMENT_SENSITIVITIES.map((value) => ({ value, label: SENSITIVITY_LABELS[value] }))}
          onchange={(value) => clips({ auto: { ...prefs.clips.auto, sensitivity: value } })}
        />
      </label>
      <label class="ui-form-label">
        Délai minimal entre deux propositions
        <RcordSelect
          testid="clips-auto-pause"
          disabled={!prefs.clips.enabled || !prefs.clips.auto.enabled}
          value={prefs.clips.auto.pause}
          options={MOMENT_PAUSES.map((value) => ({ value, label: PAUSE_LABELS[value] }))}
          onchange={(value) => clips({ auto: { ...prefs.clips.auto, pause: value } })}
        />
      </label>
    </fieldset>
    <fieldset class="ui-section">
      <legend>Clips récents</legend>
      {#await loadClipList() then loaded}
        <loaded.default />
      {:catch}
        <p class="ui-hint" role="status">Clips récents indisponibles hors ligne.</p>
      {/await}
      <p class="ui-hint">Les six derniers clips au plus restent ici, jusqu'à la fermeture de rcord ou à votre déconnexion. Quand vous quittez le vocal, les voix et les partages des autres en sont effacés : enregistrez ou envoyez-les avant.</p>
    </fieldset>
    <fieldset class="ui-section">
      <legend>Replay vocal (30 secondes)</legend>
      {#if $replayPrefs.renew === true}
        <p class="ui-alert warning" role="status" data-testid="replay-renew">
          Cet accord couvre désormais aussi les clips vidéo, jusqu'à 60 secondes. Il a été remis à zéro : redonnez-le si vous
          le souhaitez.
        </p>
      {/if}
      <RcordSwitch
        label="Activer le Replay vocal dans les salons"
        hint="Désactivé par défaut. Une fois activé, vos paroles peuvent être gardées dans la mémoire des participants qui l'ont aussi activé, 30 secondes pour le Replay et jusqu'à 60 secondes pour leurs clips vidéo, et vous gardez les leurs. Rien ne part vers le serveur tant que personne ne partage."
        checked={$replayPrefs.enabled}
        testid="replay-enabled"
        onchange={(on) => setReplayPrefs({ enabled: on })}
      />
      {#if Object.keys($replayPrefs.channels).length > 0}
        <ul class="list" data-testid="replay-channel-overrides">
          {#each Object.entries($replayPrefs.channels) as [channelId, wanted] (channelId)}
            <li class="override">
              <span class="grow">
                <strong>{$app.channelIndex.find((entry) => entry.id === channelId)?.name ?? $app.dms.find((entry) => entry.id === channelId)?.name ?? "Salon"}</strong>
                <span class="ui-hint">{wanted ? "Replay toujours actif ici" : "Replay jamais actif ici"}</span>
              </span>
              <button type="button" class="button-quiet" onclick={() => setReplayPrefs({ channel: { id: channelId, wanted: null } })}>
                Suivre le réglage général
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </fieldset>
    <p class="ui-hint" data-testid="clips-status">
      Le badge « Replay actif » du dock vocal prévient tout le monde dès qu'un participant garde un tampon ; retirer son
      accord efface aussitôt sa voix de tous les tampons et des clips pas encore envoyés.
    </p>
  </div>
{/if}

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .override {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--rcord-text-strong);
  }
  .add {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .add > :global(*) {
    flex: 1 1 140px;
  }
  .add > button {
    flex: 0 0 auto;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 8px;
    color: var(--rcord-text-strong);
  }
</style>
