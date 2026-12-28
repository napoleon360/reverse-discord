<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { Id } from "../../lib/api";
  import { channelGlyph } from "../../lib/channelView";
  import {
    KEEP_DAYS,
    atLeast,
    crowd,
    dayName,
    downloadInsights,
    figure,
    inviteNames,
    missingDays,
    people,
    perFinishedDay,
    plural,
    readInsights,
    saveInsights,
    signed,
    slotsOf,
    sumOf,
    voiceTime,
  } from "../../lib/insights";
  import type { GuildInsights, InsightsDay, InsightsRange } from "../../lib/insights";
  import { formatDate } from "../../lib/format";
  import type { IconName } from "../../lib/icons";
  import { onDispatch } from "../../lib/panels";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSelect from "../RcordSelect.svelte";
  import InsightsChart from "./InsightsChart.svelte";
  import InsightsWeek from "./InsightsWeek.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  const RANGES: readonly { value: InsightsRange; label: string; testid: string }[] = [
    { value: "7d", label: "7 jours", testid: "insights-7d" },
    { value: "30d", label: "30 jours", testid: "insights-30d" },
    { value: "90d", label: "90 jours", testid: "insights-90d" },
  ];
  const KEEPS = KEEP_DAYS.map((days) => ({ value: days, label: `${days} jours` }));
  const ROOMS_FIRST = 10;
  const NOTICE_MS = 8_000;

  let insights = $state.raw<GuildInsights | null>(null);
  let range = $state<InsightsRange>("30d");
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let loading = $state(false);
  let stopping = $state(false);
  let everything = $state(false);
  let keep = $state(180);
  let pane = $state<HTMLElement | null>(null);
  let turn = 0;

  const slots = $derived(insights === null ? [] : slotsOf(insights));
  const days = $derived(insights?.days ?? []);
  const missing = $derived(insights === null ? 0 : missingDays(insights));
  const busiest = $derived(Math.max(1, ...(insights?.channels ?? []).map((room) => room.messages), insights?.others.messages ?? 0));
  const listed = $derived(everything ? (insights?.channels ?? []) : (insights?.channels ?? []).slice(0, ROOMS_FIRST));
  const invited = $derived(inviteNames(insights?.invites ?? []));

  const shortened = $derived(insights !== null && keep < insights.settings.keep_days);

  $effect(() => {
    if (notice === null) {
      return;
    }
    const timer = window.setTimeout(() => (notice = null), NOTICE_MS);
    return () => window.clearTimeout(timer);
  });

  async function load(): Promise<void> {
    turn += 1;
    const mine = turn;
    loading = true;
    const read = await readInsights(guildId, range);
    if (mine !== turn) {
      return;
    }
    loading = false;
    if (read.ok) {
      insights = read.value;
      keep = read.value.settings.keep_days;
      failure = null;
    } else {
      failure = read.error;
      if (read.closed) {
        insights = null;
      } else if (insights !== null) {
        range = insights.range;
      }
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if (!busy && ((event === "GUILD_INSIGHTS_UPDATE" && payload.guild_id === guildId) || event === "READY" || event === "RESUMED")) {
        void load();
      }
    });
  });

  async function rest(testid?: string): Promise<void> {
    await tick();
    if (testid !== undefined) {
      pane?.querySelector<HTMLElement>(`[data-testid="${testid}"]`)?.focus();
    } else if (document.activeElement === null || document.activeElement === document.body) {
      pane?.focus({ preventScroll: true });
    }
  }

  function askToStop(asked: boolean): void {
    stopping = asked;
    void rest(asked ? "insights-stop-cancel" : "insights-stop");
  }

  function keepAsBefore(days: number): void {
    keep = days;
    void rest("insights-keep");
  }

  async function save(enabled: boolean, keepDays: number, done: string): Promise<void> {
    if (busy || insights === null) {
      return;
    }
    busy = true;
    notice = null;
    const saved = await saveInsights(insights.settings, enabled, keepDays);
    await load();
    busy = false;
    stopping = false;
    if (saved.ok) {
      notice = done;
    } else {
      failure = saved.error;
    }
    await rest();
  }

  async function download(): Promise<void> {
    if (busy || insights === null) {
      return;
    }
    busy = true;
    notice = null;
    const saved = await downloadInsights(guildId, range, insights.to);
    busy = false;
    failure = saved.ok ? null : saved.error;
    notice = saved.ok ? `Fichier enregistré : ${saved.value}` : null;
  }

  function hold(days: number): void {
    void save(true, days, `Les chiffres sont maintenant gardés ${days} jours.`);
  }

  function pickKeep(days: number): void {
    keep = days;
    if (insights !== null && days > insights.settings.keep_days) {
      hold(days);
    }
  }

  function choose(next: InsightsRange): void {
    range = next;
    void load();
  }

  function said(day: InsightsDay | null, words: (day: InsightsDay) => string): string {
    return day === null ? "aucune mesure ce jour-là" : `${words(day)}${day.day === insights?.to ? " (jour en cours)" : ""}`;
  }

  function percent(value: number | null): string {
    return value === null ? "Pas encore" : `${figure(value)} %`;
  }
</script>

{#snippet card(label: string, value: string, hint: string, testid: string)}
  <div class="card" data-testid={testid}>
    <dt>{label}</dt>
    <dd><strong>{value}</strong><span>{hint}</span></dd>
  </div>
{/snippet}

{#snippet room(glyph: IconName, name: string, messages: number, minutes: number)}
  <span class="name"><Icon name={glyph} size={16} /><span>{name}</span></span>
  <span class="amount">{plural(messages, "message", "messages")}{minutes > 0 ? `, ${voiceTime(minutes)} de vocal` : ""}</span>
  <span class="bar" aria-hidden="true"><span style:width={`${(messages / busiest) * 100}%`}></span></span>
{/snippet}

{#snippet table(testid: string, headings: string[], cells: (day: InsightsDay) => string[])}
  <details data-testid={testid}>
    <summary>Voir les chiffres jour par jour</summary>
    <table>
      <thead>
        <tr>
          <th scope="col">Jour (UTC)</th>
          {#each headings as heading (heading)}
            <th scope="col">{heading}</th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each [...slots].reverse() as { day, counted } (day)}
          <tr>
            <th scope="row">{dayName(day)}</th>
            {#if counted === null}
              <td colspan={headings.length}>Aucune mesure</td>
            {:else}
              {#each cells(counted) as cell, index (headings[index])}
                <td>{cell}</td>
              {/each}
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </details>
{/snippet}

<div class="pane" data-testid="guild-insights" tabindex="-1" bind:this={pane}>
  {#if insights !== null && (failure || notice)}
    <div class="said">
      {#if failure}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {:else}
        <p class="ui-alert success" role="status" data-testid="insights-notice">{notice}</p>
      {/if}
    </div>
  {/if}
  {#if insights === null}
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
      <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button></div>
    {:else}
      <p class="ui-hint" role="status">Chargement…</p>
    {/if}
  {:else if !insights.settings.enabled}
    {@const known = insights}
    <section class="ui-section first" data-testid="insights-off">
      <p class="ui-hint">
        Rien n'est compté sur ce serveur aujourd'hui. Les statistiques montrent la croissance, les heures d'activité et les salons
        les plus vivants, uniquement avec des nombres : personne n'y est nommé, et le nombre de personnes qui ont écrit ou rejoint
        un vocal s'affiche « moins de {known.smallest} », « {known.smallest} ou plus », « {known.smallest * 2} ou plus »…
      </p>
      {#if known.manages}
        <p class="ui-hint">
          Le comptage commence au moment où vous le demandez : ce qui s'est passé avant n'est pas repris. Chaque membre pourra
          lire dans « Paramètres du serveur », « Vue d'ensemble », que ce serveur compte son activité ; pensez aussi à prévenir
          vos membres.
        </p>
        <div class="ui-actions">
          <button
            type="button"
            class="button-primary"
            disabled={busy}
            data-testid="insights-start"
            onclick={() => void save(true, keep, "Le comptage commence maintenant. Les premiers chiffres arrivent dans quelques minutes.")}
          >
            Commencer à compter
          </button>
        </div>
      {:else}
        <p class="ui-hint" role="status">Une personne qui gère le serveur peut lancer le comptage depuis cet écran.</p>
      {/if}
    </section>
  {:else}
    {@const known = insights}
    <div class="bar-top">
      <RcordSegmented value={range} options={RANGES} label="Période affichée" compact onchange={choose} />
      <button type="button" class="button-secondary ui-compact" disabled={busy} data-testid="insights-export" onclick={() => void download()}>
        Exporter en CSV
      </button>
    </div>
    <p class="ui-hint" role="status" data-testid="insights-span">
      {#if loading}
        Chargement…
      {:else}
        Du {dayName(known.from, true)} au {dayName(known.to, true)}, en jours UTC. Chiffres relevés toutes les 5 minutes{known.counted_at === null
          ? ""
          : `, dernier relevé : ${formatDate(known.counted_at)}`}.
      {/if}
    </p>
    {#if days.length < 2}
      <p class="ui-alert" role="status" data-testid="insights-young">
        Le comptage a commencé {known.settings.started_at ? `le ${formatDate(known.settings.started_at)}` : "aujourd'hui"} : les courbes se dessinent au fil des jours.
      </p>
    {:else if missing > 0}
      <p class="ui-hint" data-testid="insights-missing">
        {plural(missing, "jour sans mesure", "jours sans mesure")} : l'instance était sans doute arrêtée. Un trou dans une courbe n'est pas un zéro.
      </p>
    {/if}

    <dl class="cards">
      {@render card("Membres", figure(known.members), "robots non comptés", "insights-members")}
      {@render card(
        "Croissance nette",
        signed(sumOf(days, "arrivals") - sumOf(days, "departures")),
        `${plural(sumOf(days, "arrivals"), "arrivée", "arrivées")}, ${plural(sumOf(days, "departures"), "départ", "départs")}`,
        "insights-growth",
      )}
      {@render card(
        "Encore là après 7 jours",
        percent(known.retention.week_percent),
        known.retention.week_percent === null
          ? `il faut au moins ${known.smallest} arrivées mesurées`
          : known.retention.first_day_percent === null
            ? "des nouveaux membres"
            : `après 1 jour : ${figure(known.retention.first_day_percent)} %`,
        "insights-kept",
      )}
      {@render card(
        "Messages",
        figure(sumOf(days, "messages")),
        perFinishedDay(known, "messages") === null ? "moyenne à partir de demain" : `${figure(perFinishedDay(known, "messages") ?? 0, 1)} par jour terminé`,
        "insights-messages",
      )}
      {@render card(
        "Temps en vocal",
        voiceTime(sumOf(days, "voice_minutes")),
        perFinishedDay(known, "voice_minutes") === null ? "moyenne à partir de demain" : `${voiceTime(Math.round(perFinishedDay(known, "voice_minutes") ?? 0))} par jour terminé`,
        "insights-voice",
      )}
    </dl>

    <section class="ui-section" aria-label="Croissance">
      <h3>Croissance</h3>
      <div class="charts">
        <InsightsChart
          title="Membres à la fin de chaque jour"
          kind="line"
          testid="insights-chart-members"
          points={slots.map(({ day, counted }) => ({
            day,
            up: counted?.members ?? null,
            said: said(counted, (at) => plural(at.members, "membre", "membres")),
          }))}
        />
        <div>
          <InsightsChart
            title="Arrivées et départs"
            kind="columns"
            testid="insights-chart-moves"
            points={slots.map(({ day, counted }) => ({
              day,
              up: counted?.arrivals ?? null,
              down: counted?.departures ?? 0,
              said: said(counted, (at) => `${plural(at.arrivals, "arrivée", "arrivées")}, ${plural(at.departures, "départ", "départs")}`),
            }))}
          />
          <p class="legend"><span class="key up"></span>Arrivées, vers le haut<span class="key down"></span>Départs, vers le bas</p>
        </div>
      </div>
      {@render table("insights-table-growth", ["Membres", "Arrivées", "Départs"], (at) => [
        figure(at.members),
        figure(at.arrivals),
        figure(at.departures),
      ])}
    </section>

    <section class="ui-section" aria-label="Activité">
      <h3>Activité</h3>
      <div class="charts">
        <InsightsChart
          title="Messages par jour"
          kind="columns"
          testid="insights-chart-messages"
          points={slots.map(({ day, counted }) => ({
            day,
            up: counted?.messages ?? null,
            said: said(counted, (at) => `${plural(at.messages, "message", "messages")}, ${crowd(at.active_authors, known.smallest, "auteur", "auteurs")}`),
          }))}
        />
        <InsightsChart
          title="Temps passé en vocal"
          kind="columns"
          testid="insights-chart-voice"
          format={voiceTime}
          unit={60}
          points={slots.map(({ day, counted }) => ({
            day,
            up: counted?.voice_minutes ?? null,
            said: said(counted, (at) => `${voiceTime(at.voice_minutes)}, ${crowd(at.voice_users, known.smallest, "personne", "personnes")}`),
          }))}
        />
      </div>
      {@render table("insights-table-activity", ["Messages", "Auteurs", "Vocal", "En vocal"], (at) => [
        figure(at.messages),
        atLeast(at.active_authors, known.smallest),
        voiceTime(at.voice_minutes),
        atLeast(at.voice_users, known.smallest),
      ])}
    </section>

    <section class="ui-section" aria-label="Heures d'activité">
      <h3>Heures d'activité</h3>
      <p class="ui-hint">Messages de la période, à votre heure. Chaque case est arrondie au multiple de {known.hour_step} inférieur.</p>
      <InsightsWeek hours={known.hours} step={known.hour_step} />
    </section>

    <section class="ui-section" aria-label="Salons les plus actifs">
      <h3>Salons les plus actifs</h3>
      <ul class="rows" data-testid="insights-channels">
        {#each listed as entry (entry.channel_id)}
          <li>{@render room(channelGlyph(entry), entry.name, entry.messages, entry.voice_minutes)}</li>
        {/each}
        <li data-testid="insights-others">
          {@render room("lock", "Autres salons", known.others.messages, known.others.voice_minutes)}
        </li>
      </ul>
      <p class="ui-hint">« Autres salons » réunit les salons supprimés, les salons vocaux temporaires et ceux que vous ne pouvez pas lire. Un fil compte dans son salon.</p>
      {#if known.channels.length > ROOMS_FIRST}
        <div class="ui-actions">
          <button type="button" class="button-quiet ui-compact" onclick={() => (everything = !everything)}>
            {everything ? "Réduire la liste" : `Voir les ${known.channels.length} salons`}
          </button>
        </div>
      {/if}
    </section>

    <section class="ui-section" aria-label="Invitations">
      <h3>Invitations</h3>
      {#if known.invites.length === 0}
        <p class="ui-hint">Aucune arrivée par une invitation sur cette période.</p>
      {:else}
        <ul class="rows" data-testid="insights-invites">
          {#each known.invites as invite, index (index)}
            <li>
              <span class="name">
                <Icon name={invite.vanity ? "link" : "user-plus"} size={16} />
                <span>{invited[index].name}{#if invited[index].code}{" "}<code data-rcord-sensitive="invite">{invited[index].code}</code>{/if}</span>
              </span>
              <span class="amount">
                {people(invite.arrivals, known.smallest, "arrivée", "arrivées")}{invite.kept_week_percent === null ? "" : `, ${figure(invite.kept_week_percent)} % encore là après 7 jours`}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
      <p class="ui-hint">
        {known.manages
          ? "Une candidature ne compte qu'une fois acceptée."
          : "Les codes ne sont montrés qu'aux personnes qui gèrent le serveur."}
      </p>
    </section>

    <section class="ui-section" aria-label="Ce qui est compté">
      <h3>Ce qui est compté</h3>
      <p class="ui-hint">
        Uniquement des nombres, jamais qui a fait quoi. Les messages des robots, des webhooks et des automatisations ne sont pas
        comptés ; les messages privés non plus. Un nombre de personnes inférieur à {known.smallest} reste caché ; celui des auteurs
        et des personnes en vocal vaut pour tout le serveur et s'arrondit au multiple de {known.smallest} inférieur. Le code
        d'invitation d'un nouveau membre est oublié à son départ, et au plus tard à la fin du septième jour.
      </p>
      {#if known.manages}
        <div class="keep">
          <span id="insights-keep-label" class="amount">Durée de conservation</span>
          <RcordSelect
            bind:value={() => keep, pickKeep}
            options={KEEPS}
            labelledby="insights-keep-label"
            disabled={busy}
            block={false}
            testid="insights-keep"
          />
        </div>
        {#if shortened}
          <p class="ui-alert danger" role="alert">Les jours plus anciens que {keep} jours seront effacés, sans retour possible.</p>
          <div class="ui-actions">
            <button type="button" class="button-danger" disabled={busy} data-testid="insights-keep-confirm" onclick={() => hold(keep)}>
              Garder {keep} jours et effacer le reste
            </button>
            <button type="button" class="button-quiet" onclick={() => keepAsBefore(known.settings.keep_days)}>Annuler</button>
          </div>
        {/if}
        <div class="ui-actions">
          {#if stopping}
            <button type="button" class="button-danger" disabled={busy} data-testid="insights-stop-confirm" onclick={() => void save(false, known.settings.keep_days, "Le comptage est arrêté et les chiffres sont effacés.")}>
              Arrêter et tout effacer
            </button>
            <button type="button" class="button-quiet" disabled={busy} data-testid="insights-stop-cancel" onclick={() => askToStop(false)}>Annuler</button>
          {:else}
            <button type="button" class="button-quiet" data-testid="insights-stop" onclick={() => askToStop(true)}>Arrêter le comptage</button>
          {/if}
        </div>
        {#if stopping}
          <p class="ui-alert danger" role="alert">Toutes les statistiques de ce serveur seront effacées, sans retour possible.</p>
        {/if}
      {:else}
        <p class="ui-hint">Les chiffres sont gardés {known.settings.keep_days} jours.</p>
      {/if}
    </section>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .pane:focus {
    outline: none;
  }
  .said {
    position: sticky;
    top: 8px;
    z-index: 2;
    border-radius: 6px;
    background-color: var(--rcord-bg-primary);
  }
  .said p {
    margin: 0;
  }
  h3 {
    margin: 0 0 8px;
    color: var(--rcord-text-strong);
    font-size: 0.9375rem;
  }
  .bar-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(136px, 1fr));
    gap: 8px;
    margin: 0;
  }
  .card {
    min-width: 0;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 8px;
  }
  dt {
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  dd {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 4px 0 0;
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  dd strong {
    color: var(--rcord-text-strong);
    font-size: 1.25rem;
    line-height: 1.3;
  }
  .charts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr));
    gap: 24px 20px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    margin: 4px 0 0 60px;
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
  }
  .key {
    width: 10px;
    height: 10px;
    border-radius: 2px;
  }
  .key.up {
    background-color: var(--rcord-text-accent);
  }
  .key.down {
    margin-left: 8px;
    background-color: var(--rcord-text-muted);
  }
  details {
    margin-top: 16px;
  }
  summary {
    color: var(--rcord-text-link);
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
  }
  table {
    width: 100%;
    margin-top: 8px;
    border-collapse: collapse;
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    text-align: right;
  }
  thead th {
    color: var(--rcord-text-muted);
  }
  th:first-child {
    text-align: left;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0 0 8px;
    padding: 0;
    list-style: none;
  }
  .rows li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 12px;
    font-size: 0.8125rem;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .name > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .amount {
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  .bar {
    flex: 1 1 100%;
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background-color: var(--rcord-bg-selected);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 3px;
    background-color: var(--rcord-text-accent);
  }
  .keep {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin: 12px 0;
  }
  @media (max-width: 767px) {
    .pane .ui-compact {
      min-height: 44px;
    }
  }
</style>
