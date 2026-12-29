<script lang="ts">
  import { onMount, tick } from "svelte";
  import { ApiError } from "../../lib/api";
  import { EXTERNAL_NEEDED, isCode, placeBadge, placeReason } from "../../lib/automodAi";
  import type { AiPlace } from "../../lib/automodAi";
  import { acceptedService, changedElsewhere, draftOf, editsOf } from "../../lib/instanceAiDraft";
  import type { AiDraft } from "../../lib/instanceAiDraft";
  import { SUMMARY_TUNING_BOUNDS, tuningValid } from "../../lib/socialText";
  import { instanceAiSettings, updateInstanceAi } from "../../lib/systemApi";
  import type { InstanceAiSettings } from "../../lib/systemApi";
  import RcordSwitch from "../RcordSwitch.svelte";

  let settings = $state<InstanceAiSettings | null>(null);
  let enabled = $state(false);
  let endpoint = $state("");
  let model = $state("");
  let windowMinutes = $state(60);
  let burstMessages = $state(25);
  let retentionDays = $state(30);
  let automod = $state(false);
  let external = $state(false);
  let asking = $state(false);
  let refusal = $state<HTMLButtonElement | null>(null);
  let whereBox = $state<HTMLElement | null>(null);

  const WHERE: Readonly<Record<AiPlace, string>> = {
    machine: "L'adresse du moteur est sur la machine de rcord : rcord n'envoie rien ailleurs, mais ne sait pas ce que ce moteur fait ensuite des messages.",
    network: "L'adresse du moteur est sur une autre machine de votre réseau : rcord n'envoie rien ailleurs, mais ne sait pas ce que cette machine fait ensuite des messages.",
    external: "Ce moteur transmet les messages à un service extérieur : ils quittent votre réseau, et ce service les reçoit en clair.",
    unverified: "Le moteur ne répond pas : rcord ne peut pas vérifier où il fait son travail. Rien ne lui est envoyé en attendant. S'il transmet à un service extérieur, cochez la case ci-dessus, enregistrez, puis acceptez l'envoi.",
  };
  let busy = $state(false);
  let saved = $state<string | null>(null);
  let failure = $state<string | null>(null);

  const tuning = $derived({
    summary_window_minutes: windowMinutes,
    summary_burst_messages: burstMessages,
    summary_retention_days: retentionDays,
  });
  const tuningOk = $derived(tuningValid(tuning));
  const engine = $derived(settings?.engine);
  const moved = $derived(
    settings !== null &&
      ((settings.endpoint ?? "") !== endpoint.trim() || (settings.model ?? "") !== model.trim() || settings.external !== external),
  );
  const unconfirmed = $derived(engine?.place === "external" && settings !== null && !acceptedService(settings));
  const draft = $derived<AiDraft>({
    enabled,
    endpoint: endpoint.trim() === "" ? null : endpoint.trim(),
    model: model.trim() === "" ? null : model.trim(),
    automod,
    external,
    ...tuning,
  });

  function adopt(next: InstanceAiSettings, edits: Partial<AiDraft> = {}): void {
    const shown = { ...draftOf(next), ...edits };
    settings = next;
    enabled = shown.enabled;
    endpoint = shown.endpoint ?? "";
    model = shown.model ?? "";
    windowMinutes = shown.summary_window_minutes;
    burstMessages = shown.summary_burst_messages;
    retentionDays = shown.summary_retention_days;
    automod = shown.automod;
    external = shown.external;
    asking = false;
  }

  function explained(error: unknown): string {
    if (error instanceof ApiError && error.status === 400) {
      return /summar/i.test(error.message)
        ? "Réglages des résumés refusés : fenêtre de 10 à 1 440 minutes, rafale de 10 à 500 messages, conservation de 1 à 365 jours."
        : "Réglage refusé : l'adresse doit viser une machine de votre réseau privé et le modèle doit être renseigné.";
    }
    if (isCode(error, 40183)) {
      return "Ces réglages ont changé depuis que vous les avez ouverts : rechargez la page pour les relire, puis recommencez.";
    }
    if (error instanceof ApiError && error.status === 403) {
      return "Confirmation administrateur requise : reconnectez-vous au Panneau Admin puis réessayez.";
    }
    return "Enregistrement impossible : vérifiez la connexion au serveur.";
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    void save(false);
  }

  async function save(confirmed: boolean): Promise<void> {
    const base = settings;
    if (busy || base === null) {
      return;
    }
    if (!tuningOk) {
      failure = "Réglages des résumés hors bornes : fenêtre de 10 à 1 440 minutes, rafale de 10 à 500 messages, conservation de 1 à 365 jours.";
      return;
    }
    busy = true;
    saved = null;
    failure = null;
    try {
      const edits = editsOf(base, draft);
      const latest = await instanceAiSettings();
      if (changedElsewhere(base, latest)) {
        adopt(latest, edits);
        failure =
          "Ces réglages ont changé depuis que vous les avez ouverts. Ils sont relus ici, avec vos modifications : vérifiez-les, puis enregistrez de nouveau.";
        return;
      }
      if (confirmed || Object.keys(edits).length > 0) {
        adopt(await updateInstanceAi({ ...edits, ...(confirmed ? { confirm_external: true } : {}) }));
      }
      saved = !enabled
        ? "IA de l'instance désactivée."
        : automod
          ? "IA de l'instance activée : /ask, /recap, les résumés et l'AutoMod des serveurs qui les activent."
          : "IA de l'instance activée : /ask, /recap et les résumés des serveurs qui les activent. L'AutoMod par l'IA est éteint.";
      if (confirmed) {
        void tick().then(() => whereBox?.focus());
      }
    } catch (error) {
      if (isCode(error, EXTERNAL_NEEDED)) {
        asking = true;
        void tick().then(() => refusal?.focus());
      } else {
        failure = explained(error);
      }
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void instanceAiSettings()
      .then(adopt)
      .catch(() => {
        failure = "Réglage de l'IA locale indisponible.";
      });
  });
</script>

<form class="instance-ai" onsubmit={submit} data-testid="admin-instance-ai">
  <p class="ui-hint">
    Facultatif et désactivé par défaut. Pointez vers un moteur compatible OpenAI ou Ollama hébergé sur votre réseau privé
    (boucle locale, 10.x, 172.16-31.x, 192.168.x, .local, .lan) : il peut tourner sur une autre machine que le serveur
    rcord, par exemple un PC avec une carte graphique à côté d'un Raspberry Pi. Le bot officiel Nex s'en sert pour /ask
    (1 000 caractères au plus, 15 s d'attente) et /recap ; les serveurs qui activent les résumés de conversations lui
    envoient leurs rafales de messages, sans pièces jointes ni contenu spoiler.
  </p>
  <RcordSwitch bind:checked={enabled} label="Activer l'IA de l'instance (/ask, /recap et résumés)" />
  {#if settings?.ai_pause !== undefined}
    <p class="ui-alert warning" role="status" data-testid="instance-ai-pause" data-pause={settings.ai_pause}>
      {settings.ai_pause === "awaiting_admin"
        ? "IA en pause : ce moteur transmet à un service extérieur et attend votre accord, plus bas."
        : "IA en pause : ce moteur ne répond pas, rcord ne lui envoie rien."}
    </p>
  {/if}
  <label class="ui-form-label">
    Adresse du moteur
    <input class="ui-field" type="url" bind:value={endpoint} placeholder="http://192.168.1.20:11434" data-testid="instance-ai-endpoint" />
  </label>
  <label class="ui-form-label">
    Modèle
    <input class="ui-field" type="text" bind:value={model} placeholder="llama3.2:3b" data-testid="instance-ai-model" />
  </label>
  <label class="external">
    <input type="checkbox" bind:checked={external} data-testid="instance-ai-external" />
    <span>
      <span class="label">Ce moteur transmet à un service extérieur</span>
      <span class="ui-hint">
        Cochez si la machine indiquée relaie vers un service en ligne : rcord ne peut pas toujours le voir lui-même.
      </span>
    </span>
  </label>
  {#if engine !== undefined}
    <div
      class="ui-alert place"
      class:danger={engine.place === "external"}
      class:warning={engine.place === "unverified"}
      tabindex="-1"
      bind:this={whereBox}
      data-testid="instance-ai-place"
      data-place={engine.place}
    >
      <span class="ui-badge" class:danger={engine.place === "external"} class:warning={engine.place === "unverified"}>{placeBadge(engine.place)}</span>
      <p><strong>Où partent les messages :</strong> {WHERE[engine.place]} <span class="why">({placeReason(engine.place_reason)})</span></p>
      {#if engine.service !== undefined}
        <p data-testid="instance-ai-service">Service annoncé par le moteur : <strong>{engine.service}</strong></p>
      {/if}
      {#if moved}
        <p>Vous avez changé l'adresse, le modèle ou la case ci-dessus : enregistrez pour vérifier le nouveau moteur.</p>
      {/if}
      {#if unconfirmed && !moved}
        <p data-testid="instance-ai-paused">
          <strong>{settings?.external_confirmed ? "Ce moteur a changé de service extérieur depuis votre accord" : "Vous n'avez pas encore accepté cet envoi"} : {settings?.ai_pause === undefined ? "rien ne partira sans votre accord." : "tout est en pause."}</strong>
          {#if settings?.ai_pause !== undefined}
            Les réponses de /ask, les résumés par l'IA (/recap et sujets des salons) et l'AutoMod par l'IA attendent votre accord. Rien n'est
            envoyé et rien n'est effacé en attendant ; tout reprend dès que vous acceptez. L'AutoMod attend aussi l'accord de chaque équipe.
          {/if}
        </p>
        <button type="button" class="button-danger ui-compact" disabled={busy} data-testid="instance-ai-accept" onclick={() => void save(true)}>
          Accepter l'envoi vers ce service
        </button>
      {/if}
    </div>
  {/if}
  <RcordSwitch
    bind:checked={automod}
    label="Permettre l'AutoMod par l'IA dans les serveurs"
    hint="Éteint par défaut. Une fois permis, chaque équipe écrit et active ses propres règles : l'IA lit alors les nouveaux messages des salons choisis. Jamais les messages privés, de groupe ou secrets."
    testid="instance-ai-automod"
  />
  {#if automod && !enabled}
    <p class="ui-hint" role="status">L'AutoMod par l'IA attendra que l'IA de l'instance soit activée ci-dessus.</p>
  {/if}
  <fieldset class="tuning" data-testid="instance-ai-summaries">
    <legend>Résumés de conversations</legend>
    <p class="ui-hint">
      Une rafale est résumée quand plus de {burstMessages} messages arrivent en {windowMinutes} minutes dans un salon
      d'un serveur qui a activé les résumés. Les résumés plus anciens que la durée de conservation sont supprimés.
    </p>
    <div class="tuning-grid">
      <label class="ui-form-label">
        Fenêtre de détection (minutes)
        <input
          class="ui-field"
          type="number"
          inputmode="numeric"
          min={SUMMARY_TUNING_BOUNDS.summary_window_minutes[0]}
          max={SUMMARY_TUNING_BOUNDS.summary_window_minutes[1]}
          step="1"
          bind:value={windowMinutes}
          data-testid="instance-ai-window"
        />
      </label>
      <label class="ui-form-label">
        Messages pour une rafale
        <input
          class="ui-field"
          type="number"
          inputmode="numeric"
          min={SUMMARY_TUNING_BOUNDS.summary_burst_messages[0]}
          max={SUMMARY_TUNING_BOUNDS.summary_burst_messages[1]}
          step="1"
          bind:value={burstMessages}
          data-testid="instance-ai-burst"
        />
      </label>
      <label class="ui-form-label">
        Conservation des résumés (jours)
        <input
          class="ui-field"
          type="number"
          inputmode="numeric"
          min={SUMMARY_TUNING_BOUNDS.summary_retention_days[0]}
          max={SUMMARY_TUNING_BOUNDS.summary_retention_days[1]}
          step="1"
          bind:value={retentionDays}
          data-testid="instance-ai-retention"
        />
      </label>
    </div>
  </fieldset>
  {#if asking}
    <div class="ui-alert danger place" role="alertdialog" aria-label="Service extérieur" data-testid="instance-ai-confirm">
      <p>
        <strong>Ce moteur transmet à un service extérieur.</strong> Les questions posées à /ask, les conversations résumées et les messages
        lus par l'AutoMod quitteront votre réseau. Rien n'est encore enregistré.
      </p>
      <div class="ui-actions">
        <button type="button" class="button-secondary" bind:this={refusal} data-testid="instance-ai-confirm-cancel" onclick={() => (asking = false)}>
          Annuler
        </button>
        <button type="button" class="button-danger" disabled={busy} data-testid="instance-ai-confirm-accept" onclick={() => void save(true)}>
          Accepter et enregistrer
        </button>
      </div>
    </div>
  {/if}
  <div class="ui-actions">
    <button class="button-primary" type="submit" disabled={busy || settings === null} data-testid="instance-ai-save">
      {busy ? "Enregistrement…" : "Enregistrer"}
    </button>
    {#if saved}
      <span class="saved" role="status">{saved}</span>
    {/if}
  </div>
  {#if failure}
    <p class="ui-alert danger" role="alert">{failure}</p>
  {/if}
</form>

<style>
  .instance-ai {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .external {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    font-size: 0.875rem;
  }
  .external > span {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    color: var(--text-strong);
  }
  .place {
    flex-direction: column;
  }
  .place p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .why {
    color: var(--text-muted);
  }
  .tuning {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .tuning legend {
    padding: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
  }
  .tuning-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 10px;
  }
  .tuning-grid input {
    font-variant-numeric: tabular-nums;
  }
  .saved {
    color: var(--text-success);
  }
</style>
