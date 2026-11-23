<script lang="ts">
  import {
    CLIP_DURATIONS,
    CLIP_QUALITIES,
    REPLAY_SECONDS,
    addGame,
    loadActivity,
    removeGame,
    storeActivity,
  } from "../../lib/activityPrefs";
  import type { ActivityPrefs, ClipDuration, ClipQuality, ReplaySeconds } from "../../lib/activityPrefs";
  import { DESKTOP } from "../../lib/platform";
  import ServerSettings from "../ServerSettings.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { part: "privacy" | "games" | "overlay" | "clips" };

  type Running = { name: string; executable: string };

  let { part }: Props = $props();

  let prefs = $state<ActivityPrefs>(loadActivity());
  let gameName = $state("");
  let gameError = $state<string | null>(null);
  let running = $state<Running[] | null>(null);
  let scanning = $state(false);

  function update(next: ActivityPrefs): void {
    prefs = storeActivity(next);
  }

  function gameId(): string {
    const bytes = new Uint8Array(6);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  }

  function register(name: string, executable: string | null): void {
    const outcome = addGame(prefs, name, executable, gameId(), Date.now());
    if (outcome.ok) {
      update(outcome.prefs);
      gameError = null;
      gameName = "";
    } else {
      gameError = outcome.error;
    }
  }

  function submitGame(event: SubmitEvent): void {
    event.preventDefault();
    register(gameName, null);
  }

  async function scan(): Promise<void> {
    scanning = true;
    try {
      const capture = await import("../../lib/desktopCapture");
      const sources = await capture.listCaptureSources();
      const seen = new Map<string, Running>();
      for (const source of sources.windows) {
        const executable = source.app_name.toLowerCase();
        if (executable.endsWith(".exe") && !seen.has(executable)) {
          seen.set(executable, { name: source.title === "" ? source.app_name : source.title, executable });
        }
      }
      running = [...seen.values()];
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
        hint="Le jeu ou l'application détectée pourra apparaître dans votre statut. Désactivé, rien n'est jamais envoyé au serveur."
        checked={prefs.shareActivity}
        testid="activity-share"
        onchange={(on) => update({ ...prefs, shareActivity: on })}
      />
      <RcordSwitch
        label="Partager l'activité sur les serveurs"
        hint="Sinon, seuls vos amis la verront."
        checked={prefs.shareInGuilds}
        disabled={!prefs.shareActivity}
        testid="activity-share-guilds"
        onchange={(on) => update({ ...prefs, shareInGuilds: on })}
      />
      <p class="ui-hint" data-testid="activity-status">
        rcord ne détecte encore aucune activité : ce choix est enregistré sur cet appareil et sera respecté dès que la
        détection d'activité arrivera.
      </p>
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
                <span class="ui-hint">{game.executable ?? "ajouté à la main"}</span>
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
          placeholder="Nom du jeu"
          aria-label="Nom du jeu à ajouter"
          bind:value={gameName}
          data-testid="game-name"
        />
        <button type="submit" class="button-primary" data-testid="game-add">Ajouter</button>
      </form>
      {#if gameError}
        <p class="ui-alert warning" role="status">{gameError}</p>
      {/if}
    </fieldset>
    {#if DESKTOP}
      <fieldset class="ui-section">
        <legend>Applications en cours</legend>
        <div class="ui-actions">
          <button type="button" class="button-secondary" disabled={scanning} onclick={() => void scan()}>
            {scanning ? "Recherche…" : "Lister les fenêtres ouvertes"}
          </button>
        </div>
        {#if running !== null}
          {#if running.length === 0}
            <p class="ui-empty">Aucune application à fenêtre trouvée.</p>
          {:else}
            <ul class="list">
              {#each running as entry (entry.executable)}
                <li class="ui-row">
                  <span class="grow">
                    <strong>{entry.name}</strong>
                    <span class="ui-hint">{entry.executable}</span>
                  </span>
                  <button type="button" class="button-ghost ui-compact" onclick={() => register(entry.name, entry.executable)}>
                    Enregistrer
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      </fieldset>
    {/if}
  </div>
{:else if part === "overlay"}
  <div class="pane" data-testid="settings-panel-game-overlay">
    <ServerSettings part="overlay" />
  </div>
{:else}
  <div class="pane" data-testid="settings-panel-clips">
    <fieldset class="ui-section first">
      <legend>Clips</legend>
      <RcordSwitch
        label="Préparer l'enregistrement de clips"
        checked={prefs.clips.enabled}
        testid="clips-enabled"
        onchange={(on) => update({ ...prefs, clips: { ...prefs.clips, enabled: on } })}
      />
      <label class="ui-form-label">
        Durée d'un clip
        <RcordSelect
          testid="clips-duration"
          disabled={!prefs.clips.enabled}
          value={prefs.clips.duration}
          options={CLIP_DURATIONS.map((seconds) => ({
            value: seconds as ClipDuration,
            label: seconds < 60 ? `${seconds} secondes` : `${seconds / 60} minute${seconds >= 120 ? "s" : ""}`,
          }))}
          onchange={(value) => update({ ...prefs, clips: { ...prefs.clips, duration: value } })}
        />
      </label>
      <label class="ui-form-label">
        Qualité
        <RcordSelect
          testid="clips-quality"
          disabled={!prefs.clips.enabled}
          value={prefs.clips.quality}
          options={CLIP_QUALITIES.map((quality) => ({ value: quality as ClipQuality, label: quality.replace("p", "p · ") + " i/s" }))}
          onchange={(value) => update({ ...prefs, clips: { ...prefs.clips, quality: value } })}
        />
      </label>
      <RcordSwitch
        label="Inclure la voix du salon"
        checked={prefs.clips.includeVoice}
        disabled={!prefs.clips.enabled}
        testid="clips-voice"
        onchange={(on) => update({ ...prefs, clips: { ...prefs.clips, includeVoice: on } })}
      />
    </fieldset>
    <fieldset class="ui-section">
      <legend>Replay vocal</legend>
      <RcordSwitch
        label="Préparer le replay vocal"
        hint="Garder en mémoire les dernières secondes d'un appel, sur cet appareil seulement."
        checked={prefs.replay.enabled}
        testid="replay-enabled"
        onchange={(on) => update({ ...prefs, replay: { ...prefs.replay, enabled: on } })}
      />
      <label class="ui-form-label">
        Durée gardée
        <RcordSelect
          testid="replay-seconds"
          disabled={!prefs.replay.enabled}
          value={prefs.replay.seconds}
          options={REPLAY_SECONDS.map((seconds) => ({ value: seconds as ReplaySeconds, label: `${seconds} secondes` }))}
          onchange={(value) => update({ ...prefs, replay: { ...prefs.replay, seconds: value } })}
        />
      </label>
      <RcordSwitch
        label="Inclure les autres participants"
        checked={prefs.replay.includeOthers}
        disabled={!prefs.replay.enabled}
        testid="replay-others"
        onchange={(on) => update({ ...prefs, replay: { ...prefs.replay, includeOthers: on } })}
      />
    </fieldset>
    <p class="ui-hint" data-testid="clips-status">
      Ces choix sont enregistrés sur cet appareil ; l'enregistrement des clips et du replay vocal arrive avec les
      prochains jalons et les respectera sans réglage supplémentaire.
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
    gap: 8px;
  }
</style>
