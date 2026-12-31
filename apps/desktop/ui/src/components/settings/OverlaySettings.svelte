<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { OverlayPrefs, OverlayPrefsPatch } from "../../lib/desktopBridge";
  import { comboFromKey } from "../../lib/customKeybinds";
  import { avatarPicture, displayName, initials } from "../../lib/format";
  import { motion } from "../../lib/avatarMotion";
  import { shownKeys } from "../../lib/modKeys";
  import { overlayRoster } from "../../lib/overlayModel";
  import { DESKTOP } from "../../lib/platform";
  import { app, findUser } from "../../lib/store";
  import {
    DEFAULT_LOCK_SHORTCUT,
    DEFAULT_NOTIFICATIONS,
    DEFAULT_VOICE,
    DEFAULT_WIDGETS,
    OVERLAY_MAX_USERS,
    lockShortcutIssue,
    readNotifications,
    readVoice,
    readWidgets,
    shortcutLabel,
    toneOf,
    visibleRows,
  } from "../../overlay/view";
  import type {
    AvatarSize,
    NameMode,
    OverlayNotifications,
    OverlayRow,
    OverlayWidgets,
    ShortcutIssue,
    UserMode,
    VoiceWidget,
  } from "../../overlay/view";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSlider from "../RcordSlider.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Section = "overview" | "widgets" | "voice" | "notifications";

  const SECTIONS: ReadonlyArray<{ id: Section; label: string }> = [
    { id: "overview", label: "Vue d'ensemble" },
    { id: "widgets", label: "Widgets" },
    { id: "voice", label: "Widget vocal" },
    { id: "notifications", label: "Notifications" },
  ];
  const WIDGETS: ReadonlyArray<{ key: keyof OverlayWidgets; label: string; hint: string }> = [
    { key: "voice", label: "Vocal", hint: "Les participants du salon, avec l'anneau de parole." },
    { key: "quick_actions", label: "Actions rapides", hint: "Boutons micro et sourdine, cliquables dans l'overlay." },
    { key: "notifications", label: "Notifications", hint: "Messages, Go Live et activités, quelques secondes." },
    { key: "activity", label: "Activité", hint: "Le jeu ou le média détecté sur ce poste." },
    { key: "video", label: "Vidéo", hint: "Qui a sa caméra allumée dans le salon." },
    { key: "streams", label: "Streams", hint: "Qui partage son écran dans le salon." },
  ];
  const NOTICES: ReadonlyArray<{ key: keyof OverlayNotifications; label: string; hint: string }> = [
    { key: "messages", label: "Messages", hint: "Messages privés et mentions, selon vos règles de notification." },
    { key: "welcome", label: "Bienvenue", hint: "Rappel du raccourci de verrouillage en entrant dans un salon." },
    { key: "go_live", label: "Go Live", hint: "Quand quelqu'un de votre salon lance un partage d'écran." },
    { key: "game_activity", label: "Activité de jeu", hint: "Quand un ami se met à jouer." },
    { key: "playing", label: "Joue à", hint: "Quand rcord détecte que vous lancez un jeu." },
  ];
  const AVATAR_OPTIONS: ReadonlyArray<{ value: AvatarSize; label: string }> = [
    { value: "large", label: "Grande" },
    { value: "small", label: "Petite" },
  ];
  const NAME_OPTIONS: ReadonlyArray<{ value: NameMode; label: string }> = [
    { value: "always", label: "Toujours" },
    { value: "speaking", label: "Seulement en parlant" },
    { value: "never", label: "Jamais" },
  ];
  const USER_OPTIONS: ReadonlyArray<{ value: UserMode; label: string }> = [
    { value: "always", label: "Toujours" },
    { value: "speaking", label: "Seulement en parlant" },
  ];
  const ISSUES: Readonly<Record<ShortcutIssue, string>> = {
    invalid: "Cette combinaison n'est pas valide.",
    "modifier-only": shownKeys("Une touche de modification seule (Maj, Ctrl, Alt, Win) ne peut pas servir de raccourci : ajoutez une autre touche."),
    "needs-modifier": shownKeys("Ajoutez Ctrl, Alt ou Win : une touche seule gênerait la saisie dans vos jeux (sauf F1 à F24 et le pavé numérique)."),
    reserved: "Cette touche est réservée (Échap, Tab, Entrée, Espace, Retour arrière).",
  };
  const MODIFIER_KEYS: Readonly<Record<string, string>> = { Shift: "Shift", Control: "Ctrl", Alt: "Alt", Meta: "Meta" };
  const SAMPLE: readonly OverlayRow[] = [
    { id: "1", name: "Vous", avatar: null, speaking: false, muted: false, deafened: false, whispering: false, streaming: false, video: false },
    { id: "2", name: "Alex", avatar: null, speaking: true, muted: false, deafened: false, whispering: false, streaming: true, video: false },
    { id: "3", name: "Sam", avatar: null, speaking: false, muted: true, deafened: false, whispering: false, streaming: false, video: true },
    { id: "4", name: "Lou", avatar: null, speaking: false, muted: false, deafened: true, whispering: false, streaming: false, video: false },
  ];
  const PULSE_MS = 1_400;

  let section = $state<Section>("overview");
  let enabled = $state(false);
  let locked = $state(true);
  let shortcut = $state<string | null>(DEFAULT_LOCK_SHORTCUT);
  let clickable = $state(true);
  let widgets = $state<OverlayWidgets>({ ...DEFAULT_WIDGETS });
  let voice = $state<VoiceWidget>({ ...DEFAULT_VOICE });
  let notices = $state<OverlayNotifications>({ ...DEFAULT_NOTIFICATIONS });
  let problem = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let warning = $state<string | null>(null);
  let recording = $state(false);
  let pendingModifier: string | null = null;
  let busy = $state(false);
  let pulse = $state(true);
  let timer: ReturnType<typeof setInterval> | null = null;

  const live = $derived.by((): OverlayRow[] => {
    const state = $app;
    const label = (userId: string) => ({
      name: state.memberProfiles[userId]?.nick ?? displayName(findUser(state, userId), userId),
      avatar: avatarPicture(findUser(state, userId)?.avatar_url, { motion: $motion, hovering: state.speaking[userId] === true }),
    });
    return overlayRoster({
      selfId: state.user?.id ?? null,
      channelId: state.voice.channelId,
      connected: state.voice.connected,
      voiceStates: state.voiceStates,
      speaking: state.speaking,
      whisperTargets: state.whisper.targets,
      whisperFrom: state.whisper.from,
      label,
    });
  });
  const sample = $derived(SAMPLE.map((row) => (row.id === "2" ? { ...row, speaking: pulse } : row)));
  const rows = $derived(live.length > 0 ? live : sample);
  const preview = $derived(visibleRows(rows, voice));
  const channelName = $derived(
    $app.voice.connected
      ? ($app.channels.find((entry) => entry.id === $app.voice.channelId)?.name ?? "Appel privé")
      : "Salon général",
  );
  const disabled = $derived(!DESKTOP || busy);

  function adopt(prefs: OverlayPrefs): void {
    enabled = prefs.enabled;
    locked = prefs.locked;
    shortcut = prefs.lock_shortcut ?? null;
    clickable = prefs.clickable_when_locked !== false;
    widgets = readWidgets(prefs.widgets);
    voice = readVoice(prefs.voice);
    notices = readNotifications(prefs.notifications);
    problem = prefs.shortcut_problem ?? null;
  }

  async function run(task: (bridge: typeof import("../../lib/desktopBridge")) => Promise<OverlayPrefs>): Promise<void> {
    if (!DESKTOP) {
      return;
    }
    busy = true;
    failure = null;
    try {
      adopt(await task(await import("../../lib/desktopBridge")));
    } catch (error) {
      failure = typeof error === "string" && error in ISSUES ? ISSUES[error as ShortcutIssue] : "Le réglage de l'overlay n'a pas pu être enregistré.";
    } finally {
      busy = false;
    }
  }

  function patch(change: OverlayPrefsPatch): void {
    void run((bridge) => bridge.setOverlayPrefs(change));
  }

  function setWidget(key: keyof OverlayWidgets, on: boolean): void {
    widgets = { ...widgets, [key]: on };
    patch({ widgets });
  }

  function setVoice(change: Partial<VoiceWidget>): void {
    voice = { ...voice, ...change };
    patch({ voice });
  }

  function setNotice(key: keyof OverlayNotifications, on: boolean): void {
    notices = { ...notices, [key]: on };
    patch({ notifications: notices });
  }

  function startRecording(): void {
    warning = null;
    recording = true;
    pendingModifier = null;
  }

  function record(event: KeyboardEvent): void {
    if (!recording) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      recording = false;
      return;
    }
    const modifier = MODIFIER_KEYS[event.key];
    if (modifier !== undefined) {
      pendingModifier = modifier;
      return;
    }
    pendingModifier = null;
    const combo = comboFromKey(event);
    const issue = lockShortcutIssue(combo);
    if (combo === null || issue !== null) {
      warning = ISSUES[issue ?? "invalid"];
      return;
    }
    recording = false;
    warning = null;
    shortcut = combo;
    patch({ lock_shortcut: combo });
  }

  function release(event: KeyboardEvent): void {
    if (!recording || pendingModifier === null || MODIFIER_KEYS[event.key] !== pendingModifier) {
      return;
    }
    event.preventDefault();
    warning = ISSUES[lockShortcutIssue(pendingModifier) ?? "modifier-only"];
    pendingModifier = null;
  }

  function clearShortcut(): void {
    recording = false;
    warning = null;
    shortcut = null;
    patch({ lock_shortcut: "" });
  }

  onMount(() => {
    timer = setInterval(() => (pulse = !pulse), PULSE_MS);
    if (DESKTOP) {
      void run((bridge) => bridge.overlaySettings());
    }
  });

  onDestroy(() => {
    if (timer !== null) {
      clearInterval(timer);
    }
  });
</script>

<div class="overlay-settings" data-testid="overlay-settings">
  {#if !DESKTOP}
    <p class="ui-hint" data-testid="overlay-desktop-only">
      L'overlay en jeu est une fenêtre de l'application de bureau Windows : installez rcord pour Windows pour
      l'afficher au-dessus de vos jeux. Rien n'est injecté dans le jeu. Les réglages ci-dessous ne s'appliquent
      que dans l'application de bureau.
    </p>
  {/if}
  <div class="tabs" role="tablist" aria-label="Sections de l'overlay en jeu">
    {#each SECTIONS as entry (entry.id)}
      <button
        type="button"
        role="tab"
        class="tab"
        class:active={section === entry.id}
        aria-selected={section === entry.id}
        data-testid={`overlay-tab-${entry.id}`}
        onclick={() => (section = entry.id)}
      >
        {entry.label}
      </button>
    {/each}
  </div>

  {#if section === "overview"}
    <fieldset class="ui-section" data-testid="overlay-panel-overview">
      <legend>Vue d'ensemble</legend>
      <RcordSwitch
        label="Activer l'overlay"
        hint="Une fenêtre toujours au premier plan, pendant les appels, sans rien injecter dans le jeu."
        checked={enabled}
        {disabled}
        testid="overlay-enabled"
        onchange={(wanted) => void run((bridge) => bridge.setOverlayEnabled(wanted))}
      />
      <RcordSwitch
        label="Verrouiller l'overlay"
        hint="Verrouillé, il laisse passer les clics vers le jeu ; déverrouillé, on peut le déplacer."
        checked={locked}
        disabled={disabled || !enabled}
        testid="overlay-locked"
        onchange={(wanted) => void run((bridge) => bridge.setOverlayLocked(wanted))}
      />
      <div class="shortcut">
        <span class="ui-form-label" id="overlay-shortcut-label">Verrouiller / Déverrouiller l'overlay</span>
        <div class="recorder">
          <button
            type="button"
            class="keys"
            class:recording
            id="overlay-shortcut-keys"
            aria-labelledby="overlay-shortcut-label overlay-shortcut-keys"
            aria-describedby="overlay-shortcut-help"
            data-testid="overlay-lock-shortcut"
            disabled={disabled && DESKTOP}
            onclick={startRecording}
            onkeydown={record}
            onkeyup={release}
            onblur={() => (recording = false)}
          >
            {recording ? "Appuyez sur la combinaison…" : shortcutLabel(shortcut)}
          </button>
          <button type="button" class="button-ghost ui-compact" disabled={disabled || shortcut === null} data-testid="overlay-lock-clear" onclick={clearShortcut}>
            Retirer
          </button>
        </div>
        <p class="ui-hint" id="overlay-shortcut-help">
          Un raccourci global : il marche aussi quand le jeu a le focus. Échap annule la saisie.
        </p>
        {#if warning !== null}
          <p class="ui-alert warning" role="alert" data-testid="overlay-shortcut-warning">{warning}</p>
        {/if}
        {#if problem !== null}
          <p class="ui-alert warning" role="status" data-testid="overlay-shortcut-problem">{problem}</p>
        {/if}
      </div>
      <RcordSwitch
        label="Activer les zones cliquables lorsque verrouillé"
        hint="Les boutons micro et sourdine restent cliquables ; le reste de l'overlay laisse passer les clics."
        checked={clickable}
        {disabled}
        testid="overlay-clickable"
        onchange={(wanted) => {
          clickable = wanted;
          patch({ clickable_when_locked: wanted });
        }}
      />
      <p class="ui-hint">
        Compatible avec les anticheats (Vanguard, Easy Anti-Cheat, BattlEye) puisque rien n'est injecté. Il ne passe
        pas au-dessus d'un jeu en plein écran exclusif : choisissez le mode « fenêtré sans bordure ».
      </p>
    </fieldset>
  {:else if section === "widgets"}
    <fieldset class="ui-section" data-testid="overlay-panel-widgets">
      <legend>Widgets</legend>
      {#each WIDGETS as entry (entry.key)}
        <RcordSwitch
          label={entry.label}
          hint={entry.hint}
          checked={widgets[entry.key]}
          {disabled}
          testid={`overlay-widget-${entry.key}`}
          onchange={(on) => setWidget(entry.key, on)}
        />
      {/each}
      <button
        type="button"
        class="button-secondary ui-compact reset"
        {disabled}
        data-testid="overlay-reset"
        onclick={() => void run((bridge) => bridge.resetOverlayLayout())}
      >
        <Icon name="refresh" size={14} />
        <span>Réinitialiser la disposition par défaut</span>
      </button>
    </fieldset>
  {:else if section === "voice"}
    <fieldset class="ui-section" data-testid="overlay-panel-voice">
      <legend>Widget vocal</legend>
      <div class="preview" data-testid="overlay-preview" data-size={voice.avatar_size} aria-label="Aperçu du widget vocal">
        <div class="pill channel">
          <Icon name="volume" size={14} />
          <span class="titles">
            <span class="kicker">Salon vocal</span>
            <span class="where">{channelName}</span>
          </span>
          <span class="pin"><Icon name="pin" size={12} /></span>
        </div>
        <ul class="rows" data-testid="overlay-preview-rows">
          {#each preview.shown as row (row.id)}
            <li class="pill row" class:speaking={row.speaking} class:nameless={!row.showName} data-testid="overlay-preview-row">
              <span class="avatar tone-{toneOf(row.id)}">
                {#if row.avatar !== null}
                  <img src={row.avatar} alt="" />
                {:else}
                  {initials(row.name)}
                {/if}
              </span>
              {#if row.showName}
                <span class="name">{row.name}</span>
              {/if}
              {#if row.muted}
                <span class="flag" title="Micro coupé"><Icon name="mic-off" size={12} /></span>
              {/if}
              {#if row.deafened}
                <span class="flag" title="Sourdine"><Icon name="headphones-off" size={12} /></span>
              {/if}
            </li>
          {/each}
          {#if preview.hidden > 0}
            <li class="pill more" data-testid="overlay-preview-more">+{preview.hidden}</li>
          {/if}
        </ul>
        {#if live.length === 0}
          <p class="ui-hint">Exemple : rejoignez un salon vocal pour voir vos vrais participants.</p>
        {/if}
      </div>
      <div class="grid">
        <label class="ui-form-label">
          Taille de l'avatar
          <RcordSelect value={voice.avatar_size} options={AVATAR_OPTIONS} testid="overlay-avatar-size" onchange={(value) => setVoice({ avatar_size: value })} />
        </label>
        <label class="ui-form-label">
          Noms d'affichage
          <RcordSelect value={voice.names} options={NAME_OPTIONS} testid="overlay-names" onchange={(value) => setVoice({ names: value })} />
        </label>
        <label class="ui-form-label">
          Afficher les utilisateurs
          <RcordSelect value={voice.users} options={USER_OPTIONS} testid="overlay-users" onchange={(value) => setVoice({ users: value })} />
        </label>
      </div>
      <RcordSlider
        label="Nombre max. d'utilisateurs affichés"
        min={0}
        max={OVERLAY_MAX_USERS}
        step={1}
        value={voice.max_users}
        testid="overlay-max-users"
        format={(value) => (value === 0 ? "Désactivé" : String(value))}
        onchange={(value) => setVoice({ max_users: value })}
        oninput={(value) => (voice = { ...voice, max_users: value })}
      />
    </fieldset>
  {:else}
    <fieldset class="ui-section" data-testid="overlay-panel-notifications">
      <legend>Notifications de l'overlay</legend>
      {#each NOTICES as entry (entry.key)}
        <RcordSwitch
          label={entry.label}
          hint={entry.hint}
          checked={notices[entry.key]}
          {disabled}
          testid={`overlay-notice-${entry.key}`}
          onchange={(on) => setNotice(entry.key, on)}
        />
      {/each}
      <p class="ui-hint">
        En mode streamer, l'overlay n'affiche aucune notification : il apparaît dans les captures.
      </p>
    </fieldset>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="overlay-failure">{failure}</p>
  {/if}
</div>

<style>
  .overlay-settings {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    border-bottom: 1px solid var(--rcord-border-muted);
  }
  .tab {
    min-height: 2.25rem;
    padding: 8px 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .tab:hover {
    color: var(--rcord-text-strong);
  }
  .tab.active {
    border-bottom-color: var(--rcord-accent);
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .tab:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .shortcut {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .recorder {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .keys {
    min-width: 12rem;
    min-height: 2.25rem;
    padding: 6px 12px;
    border: 1px solid var(--rcord-border-strong);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    text-align: left;
    cursor: pointer;
  }
  .keys.recording {
    border-color: var(--rcord-accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--rcord-accent) 35%, transparent);
  }
  .keys:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: default;
  }
  .reset {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: 6px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
    gap: 12px;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 4px;
    align-self: flex-start;
    width: 232px;
    max-width: 100%;
    padding: 10px;
    border-radius: var(--rcord-radius-md);
    background:
      linear-gradient(135deg, color-mix(in srgb, var(--rcord-accent) 30%, #0b0d12), #0b0d12 60%),
      #0b0d12;
    color: #e2e5ea;
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    min-width: 0;
    border: 1px solid #2b3140;
    border-radius: 999px;
    background: #14171f;
    box-shadow: inset 0 1px 0 #1c202b;
  }
  .channel {
    height: 34px;
    padding: 0 6px 0 10px;
    color: #a3aab8;
  }
  .titles {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .kicker {
    color: #10b981;
    font-size: 0.625rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .where,
  .name {
    overflow: hidden;
    color: #f3f4f6;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    flex: 1;
  }
  .pin {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: #1c202b;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    height: 32px;
    padding: 0 10px 0 4px;
  }
  .row.nameless {
    align-self: flex-start;
    padding-right: 4px;
  }
  [data-size="small"] .row {
    height: 26px;
    gap: 6px;
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    overflow: hidden;
    border-radius: 50%;
    color: #ffffff;
    font-size: 0.625rem;
    font-weight: 700;
    box-shadow:
      0 0 0 2px #14171f,
      0 0 0 2px transparent;
    transition: box-shadow 160ms ease-out;
  }
  [data-size="small"] .avatar {
    width: 18px;
    height: 18px;
    font-size: 0.5rem;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .row.speaking .avatar {
    box-shadow:
      0 0 0 2px #14171f,
      0 0 0 4px #10b981;
  }
  .flag {
    display: flex;
    color: #fb7185;
  }
  .more {
    align-self: flex-start;
    height: 24px;
    padding: 0 10px;
    color: #a3aab8;
    font-size: 0.6875rem;
  }
  .tone-0 {
    background: hsl(239 55% 45%);
  }
  .tone-1 {
    background: hsl(262 55% 45%);
  }
  .tone-2 {
    background: hsl(330 55% 42%);
  }
  .tone-3 {
    background: hsl(350 55% 45%);
  }
  .tone-4 {
    background: hsl(24 60% 40%);
  }
  .tone-5 {
    background: hsl(160 55% 32%);
  }
  .tone-6 {
    background: hsl(190 60% 35%);
  }
  .tone-7 {
    background: hsl(210 50% 40%);
  }
  @media (prefers-reduced-motion: reduce) {
    .avatar {
      transition: none;
    }
  }
</style>
