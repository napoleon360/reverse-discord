<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { Id } from "../../lib/api";
  import {
    ACTIONS,
    CONFIDENCES,
    EXTERNAL_NEEDED,
    POLICY_MAX,
    POLICY_MODELS,
    RULE_CHANGED,
    TEST_MAX,
    aiDraftIssue,
    aiDraftOf,
    aiRuleBody,
    aiSummary,
    changeAiRule,
    createAiRule,
    gateLine,
    letters,
    newAiDraft,
    placeBadge,
    placeLine,
    readAi,
    removeAiRule,
    stateLine,
    testLine,
    tryAiRule,
  } from "../../lib/automodAi";
  import type { AiAction, AiDraft, AiRuleState, AutomodTest, GuildAutomodAi, Saved } from "../../lib/automodAi";
  import { RULE_TIMEOUTS } from "../../lib/automodRules";
  import type { AutomodRule } from "../../lib/automodRules";
  import { formatDate } from "../../lib/format";
  import { onDispatch } from "../../lib/panels";
  import { app } from "../../lib/store";
  import { UNSEEN_ROOM, unseenChoice } from "../../lib/unseenRoom";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";

  type Props = { guildId: Id };
  type Panel = { kind: "external" | "delete" | "test"; id: Id };

  let { guildId }: Props = $props();

  let rules = $state.raw<AutomodRule[] | null>(null);
  let ai = $state.raw<GuildAutomodAi | null>(null);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let panel = $state<Panel | null>(null);
  let draft = $state<AiDraft | null>(null);
  let editing = $state.raw<Pick<AutomodRule, "id" | "updated_at"> | null>(null);
  let sample = $state("");
  let trying = $state(false);
  let result = $state.raw<AutomodTest | null>(null);
  let pane = $state<HTMLElement | null>(null);
  let turn = 0;

  const open = $derived(ai?.gate === "open");
  const full = $derived(ai !== null && (rules?.length ?? 0) >= ai.rules_max);
  const textChannels = $derived($app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"));
  const exemptable = $derived($app.channels.filter((channel) => channel.guild_id === guildId));
  const roles = $derived($app.roles.filter((role) => role.guild_id === guildId && role.name !== "@everyone"));
  const written = $derived(draft === null ? 0 : letters(draft.policy));

  async function load(): Promise<void> {
    turn += 1;
    const mine = turn;
    const read = await readAi(guildId);
    if (mine !== turn) {
      return;
    }
    if (read.ok) {
      rules = read.value.rules;
      ai = read.value.ai;
      if (panel !== null && !read.value.rules.some((rule) => rule.id === panel?.id)) {
        panel = null;
      }
    } else {
      failure = read.error;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if ((event === "GUILD_AUTOMOD_UPDATE" && payload.guild_id === guildId) || event === "READY" || event === "RESUMED") {
        void load();
      }
    });
  });

  function stateOf(rule: AutomodRule): AiRuleState | null {
    return ai?.rules.find((state) => state.rule_id === rule.id) ?? null;
  }

  async function focusOn(testid: string): Promise<void> {
    await tick();
    pane?.querySelector<HTMLElement>(`[data-testid="${testid}"]`)?.focus();
  }

  function show(next: Panel | null, focus?: string): void {
    panel = next;
    result = null;
    sample = "";
    if (focus !== undefined) {
      void focusOn(focus);
    }
  }

  async function change(rule: Pick<AutomodRule, "id" | "updated_at">, patch: Record<string, unknown>, done: string): Promise<Saved> {
    busy = true;
    failure = null;
    notice = null;
    const saved = await changeAiRule(guildId, rule, patch);
    await load();
    busy = false;
    if (saved.ok) {
      notice = done;
    } else {
      failure = saved.error;
    }
    return saved;
  }

  async function start(rule: AutomodRule): Promise<void> {
    if (stateOf(rule)?.awaiting_team === true) {
      show({ kind: "external", id: rule.id }, "automod-ai-external-cancel");
      return;
    }
    const saved = await change(rule, { enabled: true }, `Règle « ${rule.name} » activée : les nouveaux messages sont lus par l'IA.`);
    if (!saved.ok && saved.code === EXTERNAL_NEEDED) {
      failure = null;
      show({ kind: "external", id: rule.id }, "automod-ai-external-cancel");
    }
  }

  async function accept(rule: AutomodRule): Promise<void> {
    const saved = await change(
      rule,
      { enabled: true, confirm_external: true },
      `Règle « ${rule.name} » activée : les nouveaux messages partent vers le service extérieur.`,
    );
    if (saved.ok) {
      show(null);
    }
    pane?.focus({ preventScroll: true });
  }

  async function halt(rule: AutomodRule): Promise<void> {
    show(null);
    await change(rule, { enabled: false }, `Règle « ${rule.name} » éteinte : plus aucun message n'est lu pour elle.`);
  }

  async function remove(rule: AutomodRule): Promise<void> {
    if (panel?.kind !== "delete" || panel.id !== rule.id) {
      show({ kind: "delete", id: rule.id });
      return;
    }
    busy = true;
    const gone = await removeAiRule(guildId, rule.id);
    await load();
    busy = false;
    show(null);
    failure = gone.ok ? null : gone.error;
    notice = gone.ok ? `Règle « ${rule.name} » supprimée.` : null;
    pane?.focus({ preventScroll: true });
  }

  function write(rule: AutomodRule | null): void {
    show(null, "automod-ai-name");
    draft = rule === null ? newAiDraft() : aiDraftOf(rule);
    editing = rule === null ? null : { id: rule.id, updated_at: rule.updated_at };
    failure = null;
    notice = null;
  }

  function close(): void {
    draft = null;
    editing = null;
    failure = null;
    pane?.focus({ preventScroll: true });
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (draft === null || busy) {
      return;
    }
    failure = aiDraftIssue(draft);
    if (failure !== null) {
      return;
    }
    if (editing === null) {
      busy = true;
      const created = await createAiRule(guildId, draft);
      await load();
      busy = false;
      if (!created.ok) {
        failure = created.error;
        return;
      }
      close();
      notice = `Règle « ${created.value.name} » créée, éteinte. Essayez-la, puis activez-la quand elle vous convient.`;
      return;
    }
    const known = editing;
    const saved = await change(known, aiRuleBody(draft), "Règle enregistrée.");
    if (saved.ok) {
      const said = notice;
      close();
      notice = said;
    } else if (saved.code === RULE_CHANGED) {
      const fresh = rules?.find((rule) => rule.id === known.id);
      editing = fresh === undefined ? known : { id: fresh.id, updated_at: fresh.updated_at };
    }
  }

  async function test(event: SubmitEvent, rule: AutomodRule): Promise<void> {
    event.preventDefault();
    if (trying || sample.trim() === "") {
      return;
    }
    trying = true;
    result = null;
    failure = null;
    const tried = await tryAiRule(guildId, rule.id, sample);
    trying = false;
    if (tried.ok) {
      result = tried.value;
    } else {
      failure = tried.error;
    }
  }

  function flip(list: Id[], id: Id): Id[] {
    return list.includes(id) ? list.filter((entry) => entry !== id) : [...list, id];
  }
</script>

{#snippet item(rule: AutomodRule)}
  {@const state = stateOf(rule)}
  {@const paused = rule.enabled && (state?.awaiting_team === true || !open)}
  <li class="rule" data-testid="automod-ai-rule" data-enabled={rule.enabled}>
    <div class="top">
      <span class="grow">
        <span class="title">
          <strong>{rule.name}</strong>
          <span class="ui-badge" class:success={rule.enabled && !paused} class:warning={paused} data-testid="automod-ai-badge">
            {paused ? "En pause" : rule.enabled ? "Active" : "Éteinte"}
          </span>
        </span>
        <span class="ui-hint">{aiSummary(rule)}</span>
      </span>
      <span class="buttons">
        {#if state?.awaiting_team === true && rule.enabled}
          <button type="button" class="button-secondary ui-compact" disabled={busy} data-testid="automod-ai-external" onclick={() => void start(rule)}>
            Voir et confirmer
          </button>
        {/if}
        {#if rule.enabled}
          <button type="button" class="button-secondary ui-compact" disabled={busy} data-testid="automod-ai-stop" onclick={() => void halt(rule)}>Éteindre</button>
        {:else}
          <button type="button" class="button-primary ui-compact" disabled={busy || !open} data-testid="automod-ai-start" onclick={() => void start(rule)}>Activer</button>
        {/if}
        <button
          type="button"
          class="button-quiet ui-compact"
          disabled={!open}
          aria-expanded={panel?.kind === "test" && panel.id === rule.id}
          data-testid="automod-ai-try"
          onclick={() =>
            panel?.kind === "test" && panel.id === rule.id ? show(null) : show({ kind: "test", id: rule.id }, "automod-ai-sample")}
        >
          Essayer
        </button>
        <button type="button" class="icon-button small" title="Modifier" aria-label={`Modifier ${rule.name}`} disabled={busy} onclick={() => write(rule)}>
          <Icon name="pencil" size={14} />
        </button>
        <button
          type="button"
          class={panel?.kind === "delete" && panel.id === rule.id ? "button-danger ui-compact" : "icon-button small"}
          title="Supprimer"
          aria-label={panel?.kind === "delete" && panel.id === rule.id ? `Confirmer la suppression de ${rule.name}` : `Supprimer ${rule.name}`}
          disabled={busy}
          onclick={() => void remove(rule)}
        >
          {#if panel?.kind === "delete" && panel.id === rule.id}Confirmer{:else}<Icon name="trash" size={14} />{/if}
        </button>
      </span>
    </div>
    {#if state !== null && (rule.enabled || state.read > 0 || state.false_positives > 0)}
      <p class="ui-hint figures" data-testid="automod-ai-state">{stateLine(state)}</p>
    {/if}
    {#if state?.awaiting_team === true && rule.enabled}
      <p class="ui-hint">Le moteur transmet maintenant à un service extérieur : cette règle ne lit plus rien tant que votre équipe ne l'a pas confirmé.</p>
    {/if}
    {#if panel?.kind === "external" && panel.id === rule.id}
      <div class="ui-alert danger stack" role="group" aria-label="Service extérieur" data-testid="automod-ai-external-confirm">
        <p>
          <strong>Les messages quitteront cette instance.</strong> Le moteur d'IA choisi par l'administrateur transmet à un service
          extérieur : les nouveaux messages des salons couverts par cette règle lui seront envoyés avec leur
          titre et leur sondage, sans le nom de leur auteur. Prévenez vos membres.
        </p>
        <div class="ui-actions">
          <button type="button" class="button-secondary" data-testid="automod-ai-external-cancel" onclick={() => show(null)}>Annuler</button>
          <button type="button" class="button-danger" disabled={busy} data-testid="automod-ai-external-accept" onclick={() => void accept(rule)}>
            Accepter et activer
          </button>
        </div>
      </div>
    {/if}
    {#if panel?.kind === "test" && panel.id === rule.id}
      <form class="try" onsubmit={(event) => void test(event, rule)}>
        <label class="ui-form-label">
          Texte à essayer
          <textarea class="ui-field" rows="2" maxlength={TEST_MAX} bind:value={sample} data-testid="automod-ai-sample"></textarea>
        </label>
        <p class="ui-hint">Rien n'est publié et personne n'est sanctionné.{ai?.place === "external" ? " Ce texte part vers le service extérieur." : ""}</p>
        <div class="ui-actions">
          <button type="submit" class="button-secondary" disabled={trying || sample.trim() === ""} data-testid="automod-ai-run">
            {trying ? "L'IA lit…" : "Demander son verdict"}
          </button>
        </div>
        {#if result !== null}
          <div class="ui-alert stack" class:warning={result.triggers || result.silence !== undefined} role="status" data-testid="automod-ai-result">
            <p>{testLine(result)}</p>
            {#if result.reason !== ""}
              <p>Raison donnée par l'IA : « {result.reason} »</p>
            {/if}
          </div>
        {/if}
      </form>
    {/if}
  </li>
{/snippet}

<div class="ai" data-testid="automod-ai" tabindex="-1" bind:this={pane}>
  <p class="ui-hint">
    Écrivez en français ce que l'IA de l'instance doit repérer dans ce serveur. Tout est éteint tant que vous n'activez pas une règle.
    L'IA ne lit jamais les messages privés, de groupe ou secrets, ni les fichiers, ni les images. Elle se trompe parfois : commencez par
    prévenir l'équipe, sans supprimer.
  </p>
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="automod-ai-failure">{failure}</p>
  {:else if notice !== null}
    <p class="ui-alert success" role="status" data-testid="automod-ai-notice">{notice}</p>
  {/if}
  {#if rules === null || ai === null}
    {#if failure === null}
      <p class="ui-hint" role="status">Chargement…</p>
    {:else}
      <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => ((failure = null), void load())}>Réessayer</button></div>
    {/if}
  {:else}
    {@const closed = gateLine(ai.gate)}
    {#if ai.place !== undefined}
      <div class="ui-alert stack" class:danger={ai.place === "external"} class:warning={ai.place === "unverified"} data-testid="automod-ai-place" data-place={ai.place}>
        <span class="ui-badge" class:danger={ai.place === "external"} class:warning={ai.place === "unverified"}>{placeBadge(ai.place)}</span>
        <p>{placeLine(ai.place)}</p>
      </div>
    {/if}
    {#if closed !== null}
      <p class="ui-alert warning" role="note" data-testid="automod-ai-closed">{closed}</p>
    {/if}
    {#if rules.length > 0}
      <ul class="rules">
        {#each rules as rule (rule.id)}
          {@render item(rule)}
        {/each}
      </ul>
      <p class="ui-hint">
        Nombres comptés depuis le démarrage du serveur, {formatDate(ai.since)}.
        <button type="button" class="button-quiet ui-compact" data-testid="automod-ai-refresh" onclick={() => void load()}>Actualiser</button>
      </p>
    {:else if closed === null}
      <p class="ui-empty">Aucune règle : l'IA ne lit aucun message de ce serveur pour l'AutoMod.</p>
    {/if}
    {#if draft === null && closed === null}
      <div class="ui-actions">
        <button type="button" class="button-secondary" disabled={full || busy} data-testid="automod-ai-new" onclick={() => write(null)}>
          <Icon name="plus" size={14} /> Nouvelle règle lue par l'IA
        </button>
        {#if full}
          <span class="ui-hint">{ai.rules_max} règles au plus par serveur : supprimez-en une pour en écrire une autre.</span>
        {/if}
      </div>
    {/if}
  {/if}

  {#if draft !== null}
    <form class="editor" onsubmit={save} data-testid="automod-ai-editor">
      <label class="ui-form-label">
        Nom de la règle
        <input class="ui-field" type="text" maxlength="100" bind:value={draft.name} data-testid="automod-ai-name" />
      </label>
      {#if editing === null && draft.policy === ""}
        <div class="models" role="group" aria-label="Partir d'un modèle">
          <span class="ui-hint">Partir d'un modèle :</span>
          {#each POLICY_MODELS as model (model.name)}
            <button
              type="button"
              class="button-quiet ui-compact"
              data-testid="automod-ai-model"
              onclick={() => {
                if (draft !== null) {
                  draft.name = draft.name.trim() === "" ? model.name : draft.name;
                  draft.policy = model.policy;
                  void focusOn("automod-ai-policy");
                }
              }}>{model.name}</button
            >
          {/each}
        </div>
      {/if}
      <label class="ui-form-label">
        Ce que l'IA doit repérer
        <textarea class="ui-field" rows="4" bind:value={draft.policy} aria-describedby="automod-ai-count" data-testid="automod-ai-policy"></textarea>
      </label>
      <p class="ui-hint" class:over={written > POLICY_MAX} id="automod-ai-count">
        {written} caractères sur {POLICY_MAX}. Dites aussi ce qui reste permis : l'IA se trompe moins.
      </p>
      <fieldset class="choices">
        <legend class="ui-form-label">Quand l'IA reconnaît un message</legend>
        {#each ACTIONS as entry (entry.value)}
          <label class="choice">
            <input type="radio" name="automod-ai-action" value={entry.value} bind:group={draft.action} data-testid={`automod-ai-action-${entry.value}`} />
            <span><span class="label">{entry.label}</span><span class="ui-hint">{entry.hint}</span></span>
          </label>
        {/each}
      </fieldset>
      {#if draft.action === "hold"}
        <label class="choice">
          <input type="checkbox" bind:checked={draft.holdWithoutAnswer} data-testid="automod-ai-fallback" />
          <span>
            <span class="label">Bloquer aussi quand l'IA ne répond pas</span>
            <span class="ui-hint">
              Décoché, le message est publié sans avoir été lu : une personne peut y arriver exprès, avec un très long texte ou beaucoup de
              messages à la suite. Coché, ces messages sont refusés, et plus personne n'écrit dans ces salons pendant une panne de l'IA.
            </span>
          </span>
        </label>
      {/if}
      <div class="selects">
        <div class="ui-form-label">
          <span id="automod-ai-alert-label">Salon où l'équipe est prévenue</span>
          <RcordSelect
            labelledby="automod-ai-alert-label"
            testid="automod-ai-alert"
            value={draft.alertChannel ?? ""}
            options={[
              { value: "", label: draft.action === "hold" ? "Aucune alerte" : "Choisissez un salon" },
              ...textChannels.map((channel) => ({ value: channel.id, label: `# ${channel.name}` })),
              ...unseenChoice(draft.alertChannel),
            ]}
            onchange={(value: string) => {
              if (draft !== null) {
                draft.alertChannel = value === "" ? null : value;
              }
            }}
          />
        </div>
        <div class="ui-form-label">
          <span id="automod-ai-confidence-label">Certitude demandée à l'IA</span>
          <RcordSelect
            labelledby="automod-ai-confidence-label"
            testid="automod-ai-confidence"
            value={draft.confidence}
            options={CONFIDENCES.some((entry) => entry.value === draft?.confidence)
              ? CONFIDENCES
              : [...CONFIDENCES, { value: draft.confidence, label: `${draft.confidence} %` }]}
            onchange={(value: number) => {
              if (draft !== null) {
                draft.confidence = value;
              }
            }}
          />
        </div>
        <div class="ui-form-label">
          <span id="automod-ai-timeout-label">Exclusion temporaire de l'auteur</span>
          <RcordSelect
            labelledby="automod-ai-timeout-label"
            testid="automod-ai-timeout"
            value={draft.timeout === null ? "" : String(draft.timeout)}
            options={[{ value: "", label: "Aucune" }, ...RULE_TIMEOUTS.map((entry) => ({ value: String(entry.value), label: entry.label }))]}
            onchange={(value: string) => {
              if (draft !== null) {
                draft.timeout = value === "" ? null : Number(value);
              }
            }}
          />
        </div>
      </div>
      <label class="choice">
        <input type="checkbox" bind:checked={draft.adultChannels} data-testid="automod-ai-adult" />
        <span><span class="label">Lire aussi les salons réservés aux adultes</span></span>
      </label>
      {#if roles.length > 0}
        <fieldset class="exempt">
          <legend class="ui-form-label">Rôles jamais lus</legend>
          {#each roles as role (role.id)}
            <label class="check">
              <input type="checkbox" checked={draft.exemptRoles.includes(role.id)} onchange={() => draft !== null && (draft.exemptRoles = flip(draft.exemptRoles, role.id))} />
              {role.name}
            </label>
          {/each}
        </fieldset>
      {/if}
      <fieldset class="exempt">
        <legend class="ui-form-label">Salons jamais lus</legend>
        {#if draft.exemptChannels.includes(UNSEEN_ROOM)}
          <p class="ui-hint" data-testid="automod-ai-unseen-exempt">Des salons hors de votre vue ne sont jamais lus non plus : cela ne change pas.</p>
        {/if}
        {#each exemptable as channel (channel.id)}
          <label class="check">
            <input type="checkbox" checked={draft.exemptChannels.includes(channel.id)} onchange={() => draft !== null && (draft.exemptChannels = flip(draft.exemptChannels, channel.id))} />
            {channel.kind === "category" ? channel.name.toUpperCase() : `# ${channel.name}`}
          </label>
        {/each}
      </fieldset>
      <p class="ui-hint">
        Ne sont jamais envoyés à l'IA : les messages des robots, des webhooks et des personnes qui gèrent le serveur, les messages
        transférés ou relayés d'un autre serveur, les noms de fil et les statuts de salon vocal.
      </p>
      <div class="ui-actions">
        <button type="button" class="button-quiet" disabled={busy} onclick={close}>Annuler</button>
        <button type="submit" class="button-primary" disabled={busy} data-testid="automod-ai-save">
          {editing === null ? "Créer la règle, éteinte" : "Enregistrer"}
        </button>
      </div>
    </form>
  {/if}
</div>

<style>
  .ai {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    outline: none;
  }
  .rules {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rule {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 12px;
    align-items: center;
  }
  .grow {
    display: flex;
    flex: 1 1 220px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    min-width: 0;
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .figures {
    font-variant-numeric: tabular-nums;
  }
  .stack {
    flex-direction: column;
  }
  .stack p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .try,
  .editor {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .editor {
    padding: 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
  }
  .models {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .over {
    color: var(--text-danger);
  }
  .choices,
  .exempt {
    display: flex;
    gap: 8px 14px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .choices {
    flex-direction: column;
  }
  .exempt {
    flex-wrap: wrap;
  }
  .exempt legend,
  .exempt .ui-hint {
    width: 100%;
  }
  .choice {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    min-width: 0;
    font-size: 0.875rem;
  }
  .choice > span {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    color: var(--text-strong);
  }
  .selects {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 10px;
  }
  .check {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: 0.875rem;
  }
</style>
